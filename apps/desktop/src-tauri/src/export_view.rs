//! Export (EXP-01..EXP-04, TD-33): the frontend builds the HTML; the backend checks it for
//! local paths before writing, opens the save dialog itself and writes only to the path the
//! user chose there. The webview never picks nor receives a path to write to.

use std::path::{Path, PathBuf};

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

/// Local paths and the user name found in the HTML of an export, before it is written
/// (EXP-02). The UI lists them with "Exportar mesmo assim" and "Cancelar"; nothing is changed.
#[tauri::command]
#[specta::specta]
pub async fn export_check(
    state: State<'_, AppState>,
    instance_id: u32,
    html: String,
) -> Result<Vec<Leak>, CmdError> {
    Ok(find_leaks(&html, &needles(&state, instance_id)?))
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

/// An image of the spec folder as a `data:` URL, for the export (TD-33); `None` for anything
/// that is not a known image of the folder or is larger than 2 MB.
#[tauri::command]
#[specta::specta]
pub async fn export_image(
    state: State<'_, AppState>,
    instance_id: u32,
    name: String,
) -> Result<Option<String>, CmdError> {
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
        _ => return Ok(None),
    };
    let info = crate::commands::instance(&state, instance_id)?;
    let Ok(Some(bytes)) = crate::commands::read_known(&info, &name) else {
        return Ok(None);
    };
    if bytes.len() > 2 * 1024 * 1024 {
        return Ok(None);
    }
    Ok(Some(format!("data:{mime};base64,{}", base64(&bytes))))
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
}
