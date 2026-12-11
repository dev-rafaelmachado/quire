//! Export (EXP-01..EXP-04, TD-33): the frontend builds the HTML; the backend checks it for
//! local paths before writing, opens the save dialog itself and writes only to the path the
//! user chose there. The webview never picks nor receives a path to write to.

use std::path::{Path, PathBuf};

use quire_core::index::InstanceInfo;
use quire_core::scope::Exclusion;
use quire_core::write;
use serde::Serialize;
use tauri::{AppHandle, Runtime, State};

use crate::commands::{CmdError, err};
use crate::state::AppState;

/// What a found path is (EXP-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum LeakKind {
    Instance,
    Repository,
    Config,
    Home,
    User,
}

/// One occurrence of a local path or of the user name in the HTML, with some text around it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Leak {
    pub kind: LeakKind,
    pub context: String,
}

/// At most this many occurrences are listed; the dialog says when there are more.
const MAX_LEAKS: usize = 50;

/// `p` in the forms it can take in a text: as is, with `/` and with `\`.
fn forms(p: &Path) -> Vec<String> {
    let s = p.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s).to_owned();
    let mut out = vec![s.clone(), s.replace('\\', "/"), s.replace('/', "\\")];
    out.retain(|f| f.len() > 3);
    out.sort();
    out.dedup();
    out
}

/// The text of `html` around `start..end`, without tags, on one line.
fn context(html: &str, start: usize, end: usize) -> String {
    let from = html[..start]
        .char_indices()
        .rev()
        .nth(60)
        .map_or(0, |(i, _)| i);
    let to = html[end..]
        .char_indices()
        .nth(60)
        .map_or(html.len(), |(i, _)| end + i);
    let mut out = String::new();
    let mut in_tag = false;
    for c in html[from..to].chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(if c.is_whitespace() { ' ' } else { c }),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Elements that stay inside a line of text: no space is put where they open or close, so a
/// path with a formatted piece (`/srv/a & <strong>b</strong>`) reads as one.
const INLINE: &[&str] = &[
    "a", "abbr", "b", "bdi", "bdo", "cite", "code", "data", "del", "dfn", "em", "i", "ins", "kbd",
    "mark", "q", "s", "samp", "small", "span", "strong", "sub", "sup", "time", "tspan", "u", "var",
    "wbr",
];

/// Attributes whose value a reader can see or follow.
const SEEN_ATTRS: &[&str] = &["href", "src", "xlink:href", "title", "alt"];

/// `text` with its character references decoded: numeric ones and the few names an HTML
/// serializer or an SVG writes. An unknown name stays as written.
fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest
            .char_indices()
            .take(12)
            .find(|(_, c)| *c == ';')
            .map(|(j, _)| j);
        let decoded = end.and_then(|j| {
            let body = &rest[1..j];
            let c = if let Some(hex) = body.strip_prefix("#x").or_else(|| body.strip_prefix("#X")) {
                u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
            } else if let Some(dec) = body.strip_prefix('#') {
                dec.parse::<u32>().ok().and_then(char::from_u32)
            } else {
                match body {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "nbsp" => Some(' '),
                    _ => None,
                }
            };
            c.map(|c| (c, j))
        });
        match decoded {
            Some((c, j)) => {
                out.push(c);
                rest = &rest[j + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// `%XX` escapes of a URL decoded, so a path in a link reads as the reader would follow it.
fn percent_decode(url: &str) -> String {
    let bytes = url.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(b)) => {
                out.push(b);
                i += 3;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The attributes of a tag's inside (`a href="x" title='y'`), names in lower case.
fn attributes(tag: &str) -> Vec<(String, &str)> {
    let mut out = Vec::new();
    // Skip the element name.
    let mut rest = tag.trim_start_matches(|c: char| !c.is_whitespace() && c != '/');
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        if rest.is_empty() {
            return out;
        }
        let name_end = rest
            .find(|c: char| c.is_whitespace() || c == '=' || c == '/')
            .unwrap_or(rest.len());
        let name = rest[..name_end].to_ascii_lowercase();
        rest = rest[name_end..].trim_start();
        let Some(after) = rest.strip_prefix('=') else {
            continue;
        };
        let after = after.trim_start();
        let (value, next) = match after.chars().next() {
            Some(q @ ('"' | '\'')) => {
                let body = &after[1..];
                let close = body.find(q).unwrap_or(body.len());
                (&body[..close], body.get(close + 1..).unwrap_or(""))
            }
            _ => {
                let close = after.find(char::is_whitespace).unwrap_or(after.len());
                (&after[..close], &after[close..])
            }
        };
        out.push((name, value));
        rest = next;
    }
}

/// What a reader of the export sees, plus where its links and images lead (EXP-02): tags
/// dropped, character references decoded, and `href`, `src`, `title` and `alt` kept as text.
/// The serializer writes `&` as `&#x26;`, so a search on the HTML itself misses a path like
/// `/srv/Equipe & Produto` that the reader sees whole. Block boundaries become spaces; styles,
/// scripts, comments and `data:` URLs are left out.
pub(crate) fn audit_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        out.push_str(&decode(&rest[..i]));
        rest = &rest[i..];
        if let Some(body) = rest.strip_prefix("<!--") {
            rest = body.find("-->").map_or("", |j| &body[j + 3..]);
            continue;
        }
        // The end of the tag, outside quoted values.
        let mut quote = None;
        let end = rest.char_indices().skip(1).find(|&(_, c)| match quote {
            Some(q) if c == q => {
                quote = None;
                false
            }
            Some(_) => false,
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                false
            }
            None => c == '>',
        });
        let Some((end, _)) = end else {
            out.push_str(&decode(rest));
            return out;
        };
        let tag = &rest[1..end];
        rest = &rest[end + 1..];
        let closing = tag.starts_with('/');
        let name = tag
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !INLINE.contains(&name.as_str()) {
            out.push(' ');
        }
        if !closing && (name == "style" || name == "script") {
            let close = format!("</{name}");
            rest = rest
                .to_ascii_lowercase()
                .find(&close)
                .map_or("", |j| &rest[j..]);
            continue;
        }
        for (attr, value) in attributes(tag) {
            if SEEN_ATTRS.contains(&attr.as_str()) && !value.trim_start().starts_with("data:") {
                let value = decode(value);
                out.push(' ');
                out.push_str(&value);
                out.push(' ');
                if attr != "title" && attr != "alt" && value.contains('%') {
                    out.push_str(&percent_decode(&value));
                    out.push(' ');
                }
            }
        }
    }
    out.push_str(&decode(rest));
    out
}

/// Occurrences of the needles in `html`, the longest (most specific) first; a place already
/// claimed by a longer needle is not reported again. The user name only counts as a whole word.
pub(crate) fn find_leaks(html: &str, needles: &[(LeakKind, String)]) -> Vec<Leak> {
    let mut needles: Vec<&(LeakKind, String)> =
        needles.iter().filter(|(_, n)| !n.is_empty()).collect();
    needles.sort_by_key(|(_, n)| std::cmp::Reverse(n.len()));
    let mut taken: Vec<(usize, usize, LeakKind)> = Vec::new();
    for (kind, needle) in needles {
        for (start, _) in html.match_indices(needle.as_str()) {
            let end = start + needle.len();
            if *kind == LeakKind::User {
                let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
                if word(html[..start].chars().next_back()) || word(html[end..].chars().next()) {
                    continue;
                }
            }
            if taken.iter().any(|(s, e, _)| start < *e && *s < end) {
                continue;
            }
            taken.push((start, end, *kind));
        }
    }
    taken.sort_by_key(|(s, _, _)| *s);
    taken
        .into_iter()
        .take(MAX_LEAKS)
        .map(|(s, e, kind)| Leak {
            kind,
            context: context(html, s, e),
        })
        .collect()
}

/// The user name of the session, when it is long enough to mean something.
fn user_name(home: Option<&Path>) -> Option<String> {
    std::env::var("USER")
        .ok()
        .or_else(|| std::env::var("USERNAME").ok())
        .or_else(|| {
            home.and_then(Path::file_name)
                .map(|n| n.to_string_lossy().into_owned())
        })
        .filter(|u| u.chars().count() >= 3)
}

/// Paths of this machine that must not leave in an export: the spec folder, the repository,
/// the configuration, the home folder and the user name (EXP-02).
fn needles(state: &AppState, instance_id: u32) -> Result<Vec<(LeakKind, String)>, CmdError> {
    let info = crate::commands::instance(state, instance_id)?;
    let home = dirs::home_dir();
    let mut out = Vec::new();
    let mut add = |kind: LeakKind, p: &Path| {
        for f in forms(p) {
            out.push((kind, f));
        }
    };
    add(LeakKind::Instance, &info.path);
    add(LeakKind::Repository, &info.repo_root);
    if let Some(cfg) = &state.config_path {
        add(LeakKind::Config, cfg);
        if let Some(dir) = cfg.parent() {
            add(LeakKind::Config, dir);
        }
    }
    if let Some(h) = &home {
        add(LeakKind::Home, h);
    }
    if let Some(u) = user_name(home.as_deref()) {
        out.push((LeakKind::User, u));
    }
    Ok(out)
}

/// Local paths and the user name found in what a reader of the export sees or follows, before
/// it is written (EXP-02). The UI lists them with "Exportar mesmo assim" and "Cancelar"; nothing is changed.
#[tauri::command]
#[specta::specta]
pub async fn export_check(
    state: State<'_, AppState>,
    instance_id: u32,
    html: String,
) -> Result<Vec<Leak>, CmdError> {
    Ok(find_leaks(
        &audit_text(&html),
        &needles(&state, instance_id)?,
    ))
}

/// A file name for the dialog: no folders, no characters a file system refuses, `.html`.
pub(crate) fn export_name(suggested: &str) -> String {
    let base = suggested.rsplit(['/', '\\']).next().unwrap_or_default();
    let mut name: String = base
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"|?*"#.contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    name = name.trim_matches(['.', ' ']).to_owned();
    if name.is_empty() {
        name = "spec".into();
    }
    if !name.to_ascii_lowercase().ends_with(".html") {
        name.push_str(".html");
    }
    name
}

/// The path the dialog returned, with `.html` when the user typed another extension.
pub(crate) fn export_target(picked: PathBuf) -> PathBuf {
    let ext = picked
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    match ext.as_deref() {
        Some("html" | "htm") => picked,
        _ => {
            let mut s = picked.into_os_string();
            s.push(".html");
            PathBuf::from(s)
        }
    }
}

/// Opens the save dialog from the backend and writes the HTML only to the path chosen there,
/// atomically (EXP-04). Cancelling writes nothing and returns `None`; otherwise the file name
/// (never the folder) for the message.
#[tauri::command]
#[specta::specta]
pub async fn export_save<R: Runtime>(
    app: AppHandle<R>,
    html: String,
    suggested_name: String,
) -> Result<Option<String>, CmdError> {
    use tauri_plugin_dialog::DialogExt;
    let name = export_name(&suggested_name);
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_file_name(&name)
            .add_filter("HTML", &["html", "htm"])
            .blocking_save_file()
    })
    .await
    .map_err(|e| err("export_dialog", e))?;
    let Some(picked) = picked else {
        return Ok(None);
    };
    let path = picked
        .into_path()
        .map_err(|e| err("export_dialog", e))
        .map(export_target)?;
    let bytes = html.into_bytes();
    let target = path.clone();
    tauri::async_runtime::spawn_blocking(move || write::save_export(&target, &bytes))
        .await
        .map_err(|e| err("write_io", e))?
        .map_err(|e| err(e.code(), &e))?;
    Ok(path.file_name().map(|n| n.to_string_lossy().into_owned()))
}

/// Opens the system's print dialog for the page, whose print container holds the export
/// (EXP-05, TD-34). The PDF is written by that dialog ("Imprimir em arquivo", "Salvar como
/// PDF"), never by the app.
#[tauri::command]
#[specta::specta]
pub async fn export_print<R: Runtime>(window: tauri::WebviewWindow<R>) -> Result<(), CmdError> {
    window.print().map_err(|e| err("print_unavailable", e))
}

/// An image of the spec folder for the export (TD-33).
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ExportImage {
    /// The image as a `data:` URL.
    Embedded { url: String },
    /// A link out of the worktree, or a broken one: left out of the export without reading
    /// its target, with the reason (C4b, SCU-03, SCU-04). A choice made to read it in the app
    /// does not extend to the export.
    Omitted { reason: Exclusion },
    /// Not a known image of the folder, unreadable, or larger than 2 MB.
    Unavailable,
}

/// An image of the spec folder, for the export (TD-33).
#[tauri::command]
#[specta::specta]
pub async fn export_image(
    state: State<'_, AppState>,
    instance_id: u32,
    name: String,
) -> Result<ExportImage, CmdError> {
    let info = crate::commands::instance(&state, instance_id)?;
    Ok(image_of(&info, &name))
}

fn image_of(info: &InstanceInfo, name: &str) -> ExportImage {
    let mime = match name
        .rsplit('.')
        .next()
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        _ => return ExportImage::Unavailable,
    };
    if !info.files.iter().any(|f| f.0 == name) {
        // Only the link is looked at, never its target.
        let single = Path::new(name).components().count() == 1;
        let excluded = if single {
            quire_core::scan::list(&info.repo_root, &info.path).excluded
        } else {
            Vec::new()
        };
        return match excluded.into_iter().find(|(n, _)| n == name) {
            Some((_, reason)) => ExportImage::Omitted { reason },
            None => ExportImage::Unavailable,
        };
    }
    let Ok(Some(bytes)) = crate::commands::read_known(info, name) else {
        return ExportImage::Unavailable;
    };
    if bytes.len() > 2 * 1024 * 1024 {
        return ExportImage::Unavailable;
    }
    ExportImage::Embedded {
        url: format!("data:{mime};base64,{}", base64(&bytes)),
    }
}

/// Standard base64 with padding (RFC 4648), for the few bytes of an image.
fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(A[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_rfc_vectors() {
        for (input, want) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(input.as_bytes()), want);
        }
    }

    #[test]
    fn names_and_targets_stay_plain_html_files() {
        assert_eq!(export_name("ACME-142-tokens.html"), "ACME-142-tokens.html");
        assert_eq!(export_name("../../etc/passwd"), "passwd.html");
        assert_eq!(export_name(r"C:\x\a:b?.html"), "a-b-.html");
        assert_eq!(export_name(""), "spec.html");
        let dir = std::env::temp_dir();
        assert_eq!(export_target(dir.join("a.HTML")), dir.join("a.HTML"));
        assert_eq!(export_target(dir.join("a")), dir.join("a.html"));
        assert_eq!(export_target(dir.join("a.md")), dir.join("a.md.html"));
    }

    #[test]
    fn leaks_are_found_most_specific_first_and_the_user_as_a_word() {
        let root = std::env::temp_dir().join("quire-leak").join("acme_gateway");
        let spec = root.join(".specs").join("features").join("acme-142");
        let home = std::env::temp_dir().join("quire-leak");
        let mut needles = vec![(LeakKind::User, "fixturebot".to_owned())];
        for (k, p) in [
            (LeakKind::Instance, &spec),
            (LeakKind::Repository, &root),
            (LeakKind::Home, &home),
        ] {
            for f in forms(p) {
                needles.push((k, f));
            }
        }
        let html = format!(
            "<p>ok</p><pre><code>cd {}\nls {}/src</code></pre><p>by fixturebot, not fixturebots</p>",
            spec.display(),
            root.display()
        );
        let kinds: Vec<LeakKind> = find_leaks(&html, &needles).iter().map(|l| l.kind).collect();
        assert_eq!(
            kinds,
            [LeakKind::Instance, LeakKind::Repository, LeakKind::User]
        );
        assert!(find_leaks("<p>nothing local</p>", &needles).is_empty());
        // The Windows form of the same path is found too.
        let win = spec.to_string_lossy().replace('/', "\\");
        let leaks = find_leaks(&format!("<code>{win}</code>"), &needles);
        assert_eq!(leaks.len(), 1);
        assert_eq!(leaks[0].kind, LeakKind::Instance);
    }

    #[test]
    fn the_audit_text_is_what_the_reader_sees_and_follows() {
        let html = r#"<!doctype html><html><head><style>p{x:url(/srv/s)}</style></head><body><!-- /srv/c --><p>a &#x26; <strong>b</strong>&amp;c&#38;d&nbsp;e &bogus; &</p><p>next</p><a href="https://x.example/?p=%2Fsrv%2Fq%20r" title='t &lt;1&gt;'>l</a><img src="data:image/png;base64,AAAA" alt="pic"></body></html>"#;
        let text = audit_text(html);
        let words: Vec<&str> = text.split_whitespace().collect();
        assert_eq!(
            words,
            [
                "a",
                "&",
                "b&c&d",
                "e",
                "&bogus;",
                "&",
                "next",
                "https://x.example/?p=%2Fsrv%2Fq%20r",
                "https://x.example/?p=/srv/q",
                "r",
                "t",
                "<1>",
                "l",
                "pic"
            ]
        );
    }

    /// The root of the synthetic export kept by `build.test.ts` (T30): written by the real
    /// exporter as `/srv/Equipe &#x26; Produto`, in text, in a formatted line, in a link and in
    /// a code block.
    #[test]
    fn an_escaped_root_in_a_real_export_is_found_with_its_context() {
        let html = include_str!("../../src/features/export/leak-export.snapshot.html");
        let root = Path::new("/srv/Equipe & Produto");
        let needles: Vec<(LeakKind, String)> = forms(root)
            .into_iter()
            .map(|f| (LeakKind::Repository, f))
            .collect();
        // The serialized HTML alone hides it: that was the bug.
        assert!(find_leaks(html, &needles).is_empty());
        let leaks = find_leaks(&audit_text(html), &needles);
        assert_eq!(leaks.len(), 4, "{leaks:?}");
        assert!(leaks.iter().all(|l| l.kind == LeakKind::Repository));
        assert!(
            leaks[0]
                .context
                .contains("Raiz do repositório: /srv/Equipe & Produto/.specs")
        );
        assert!(
            leaks[1]
                .context
                .contains("formatação: /srv/Equipe & Produto/docs")
        );
        assert!(
            leaks
                .iter()
                .any(|l| l.context.contains("raiz=/srv/Equipe & Produto"))
        );
        assert!(
            leaks
                .iter()
                .any(|l| l.context.contains("cd \"/srv/Equipe & Produto\""))
        );
        // An export without local data has nothing to warn about.
        let clean = html.replace("Equipe", "Outra");
        assert!(find_leaks(&audit_text(&clean), &needles).is_empty());
    }
}
