//! Hides what must not leave with a copied text (SKI-44, requirement of Cipher): secrets that
//! can be recognized, absolute paths that came from the source and addresses of git remotes.
//!
//! It runs on the final text, so titles, free text and references go through the same filter.
//! [`crate::inspect`] knows the paths of this machine; a spec may also bring paths of another
//! machine, which only their shape gives away. The result says how many of each kind were
//! hidden, never their value.
//!
//! When in doubt it hides. What it cannot know: a secret without a known shape or name next to
//! it, and a path with spaces that is neither quoted nor under a folder of this machine.

use std::ops::Range;
use std::sync::OnceLock;

use regex::Regex;
use serde::Serialize;

use crate::inspect::{self, LeakKind};

/// Why a piece of text was hidden, in order of precedence when two reasons overlap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum HiddenKind {
    /// A password, token or key.
    Secret,
    /// An absolute path, one from the home folder, or a relative one that leaves the copy.
    LocalPath,
    /// The address of a git remote.
    RemoteUrl,
}

impl HiddenKind {
    pub const ALL: [Self; 3] = [Self::Secret, Self::LocalPath, Self::RemoteUrl];
}

/// How many pieces of one kind were hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Hidden {
    pub kind: HiddenKind,
    pub count: u32,
}

/// What the caller knows besides the text.
#[derive(Debug, Clone, Copy, Default)]
pub struct Known<'a> {
    /// Places of this machine, as given to [`inspect::find`]. The user name is not hidden: it is
    /// also a common word, and the preview warns about it (CTX-03).
    pub places: &'a [(LeakKind, String)],
    /// References that leave the copy, as written in the source.
    pub external: &'a [String],
}

struct Patterns {
    /// The whole match is the secret, or only the group `s`.
    secrets: Vec<Regex>,
    /// `name: value` where only a value that looks like a secret is one.
    named: Regex,
    /// Long runs of letters and digits.
    opaque: Regex,
    url: Regex,
    scp: Regex,
    path: Regex,
}

/// Names that announce a secret.
const PASSWORD: &str = r"senha|password|passwd|passphrase|pwd";
const KEY: &str = r"secret|segredo|token|api[ _.-]?key|access[ _.-]?key|account[ _.-]?key|private[ _.-]?key|auth[ _.-]?key|signing[ _.-]?key|encryption[ _.-]?key|client[ _.-]?secret|credential|credencial|credenciais|chave de api|connection[ _.-]?string";
/// A value: up to the closing quote, or the next word.
const VALUE: &str =
    r#"(?:"(?P<a>[^"\n]+)"?|'(?P<b>[^'\n]+)'?|`(?P<c>[^`\n]+)`?|(?P<s>[^\s"'`]\S*))"#;

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| {
        // Constant patterns, all compiled by every test of this module: failing here is a bug in
        // the source, not a runtime condition.
        #[allow(clippy::expect_used)]
        let re = |s: &str| Regex::new(s).expect("static redaction pattern");
        // What may stand between a name and its value: the end of an identifier, quotes, emphasis.
        let tail = r#"(?:s|\d+)?(?:[_.-][\w.-]*)?["'`*_]{0,3}\s*"#;
        let secrets = vec![
            re(r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----(?:[^\n]*?-----END [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----|[^\n]*)"),
            re(r"\b(?:AKIA|ASIA|ABIA|ACCA)[0-9A-Z]{16}\b"),
            re(r"\bgh[opusr]_[A-Za-z0-9]{16,}"),
            re(r"\bgithub_pat_[A-Za-z0-9_]{16,}"),
            re(r"\bgl(?:pat|dt|rt|cbt|ptt|soat|oas)-[A-Za-z0-9_.-]{16,}"),
            re(r"\bxox[a-z]-[A-Za-z0-9-]{8,}"),
            re(r"\bxapp-[A-Za-z0-9-]{8,}"),
            re(r"https://hooks\.slack\.com/\S+"),
            re(r"https://(?:\w+\.)?discord(?:app)?\.com/api/webhooks/\S+"),
            re(r"\b(?:sk|rk|pk)_(?:live|test)_[A-Za-z0-9]{8,}"),
            re(r"\bwhsec_[A-Za-z0-9+/=]{8,}"),
            re(r"\bsk-[A-Za-z0-9_-]{16,}"),
            re(r"\bAIza[A-Za-z0-9_-]{30,}"),
            re(r"\bya29\.[A-Za-z0-9_-]{16,}"),
            re(r"\bGOCSPX-[A-Za-z0-9_-]{16,}"),
            re(r"\bnpm_[A-Za-z0-9]{20,}"),
            re(r"\bpypi-[A-Za-z0-9_-]{16,}"),
            re(r"\bhf_[A-Za-z0-9]{20,}"),
            re(r"\bSG\.[A-Za-z0-9_-]{16,}\.[A-Za-z0-9_-]{16,}"),
            re(r"\bdo[opr]_v1_[a-f0-9]{32,}"),
            re(r"\blin_(?:api|oauth)_[A-Za-z0-9]{16,}"),
            re(r"\bsb[ps]_[A-Za-z0-9_]{20,}"),
            re(r"\bhvs\.[A-Za-z0-9_-]{16,}"),
            re(r"\beyJ[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]{5,}(?:\.[A-Za-z0-9_-]*)?"),
            // Authorization headers.
            re(r#"(?i)\b(?:bearer|basic)\s+(?P<s>[A-Za-z0-9._~+/=-]*[0-9+/=_][A-Za-z0-9._~+/=-]*|[A-Za-z0-9._~+/=-]{16,})"#),
            re(r#"(?i)\b(?:authorization|cookie)["'`*]{0,3}\s*[:=]\s*(?P<s>[^\n"'`]+)"#),
            // Credentials in an address, and in its query.
            re(r"[A-Za-z][A-Za-z0-9+.-]*://(?P<s>[^\s/@:]*:[^\s@]+)@"),
            re(r"[A-Za-z][A-Za-z0-9+.-]*://(?P<s>[^\s/@:]{16,})@"),
            re(r"(?i)[?&#](?:key|sig|signature|code|auth|session|sid|jwt)=(?P<s>[^&\s\)\]]+)"),
            // `name=value`, and passwords also with `:`.
            re(&format!(r"(?i)(?:{PASSWORD}|{KEY}){tail}(?:=>|:=|=)[*_]{{0,3}}\s*{VALUE}")),
            re(&format!(r"(?i)(?:{PASSWORD}){tail}:[*_]{{0,3}}\s*{VALUE}")),
            // Command line: `--password x`, `-u user:pass`.
            re(&format!(r"(?i)--?(?:[\w-]*-)?(?:{PASSWORD}|pass|{KEY})\s+{VALUE}")),
            re(r"(?:^|\s)(?:-u|--user)\s+[^\s:]+:(?P<s>\S+)"),
        ];
        Patterns {
            secrets,
            named: re(&format!(r"(?i)(?:{KEY}){tail}:[*_]{{0,3}}\s*{VALUE}")),
            opaque: re(r"[A-Za-z0-9+/=_-]{32,}"),
            url: re(r#"(?P<scheme>[A-Za-z][A-Za-z0-9+.-]*)://[^\s"'`<>|]+"#),
            scp: re(r#"\b[\w.-]+@[\w.-]+:[\w~./-]+"#),
            path: re(
                r"(?:~[\w.-]*[/\\]|\$(?:\{(?:HOME|USERPROFILE)\}|HOME|env:\w+)[/\\]|%\w+%[/\\]?|[A-Za-z]:[/\\]|\\\\|//|/|\\)",
            ),
        }
    })
}

/// A run that only a generator writes: upper and lower case letters and digits mixed in one
/// piece. Names, paths and commit hashes are not like that.
fn looks_random(s: &str) -> bool {
    let digits = s.bytes().filter(u8::is_ascii_digit).count();
    digits >= 2
        && s.split(['/', '_', '-']).any(|p| {
            p.len() >= 12
                && p.bytes().any(|b| b.is_ascii_uppercase())
                && p.bytes().any(|b| b.is_ascii_lowercase())
                && p.bytes().any(|b| b.is_ascii_digit())
        })
}

/// The value after `token:` in prose is usually a word; a secret mixes letters and digits or is
/// very long. A `path:line` is neither.
fn looks_secret(s: &str) -> bool {
    let s = s.trim_end_matches(['.', ',', ';', ')', ']']);
    let file = s.contains('.')
        && s.chars()
            .all(|c| c.is_alphanumeric() || "/._-:".contains(c))
        && s.rsplit('/').next().is_some_and(|name| {
            name.split(':')
                .next()
                .and_then(|n| n.rsplit_once('.'))
                .is_some_and(|(_, ext)| {
                    (1..=5).contains(&ext.len()) && ext.starts_with(|c: char| c.is_alphabetic())
                })
        });
    if file || s.contains("://") {
        return false;
    }
    let digit = s.chars().any(|c| c.is_ascii_digit());
    let letter = s.chars().any(char::is_alphabetic);
    let sign = s.chars().any(|c| !c.is_alphanumeric() && !"-.".contains(c));
    s.chars().count() >= 20 || (s.chars().count() >= 8 && letter && (digit || sign))
}

/// Top folders of a file system. Anything else after a `/` may also be a route of an API.
const ROOTS: [&str; 26] = [
    "home",
    "Users",
    "root",
    "etc",
    "var",
    "tmp",
    "opt",
    "usr",
    "mnt",
    "media",
    "srv",
    "private",
    "proc",
    "sys",
    "dev",
    "run",
    "bin",
    "sbin",
    "lib",
    "lib64",
    "boot",
    "snap",
    "nix",
    "Volumes",
    "Applications",
    "Library",
];

/// Whether the text before and after a lone `/` says it is a route, not a file: an HTTP method
/// right before it, or the usual start of an API.
fn is_route(before: &str, path: &str) -> bool {
    let first = path.trim_start_matches('/').split('/').next().unwrap_or("");
    if ROOTS.contains(&first) {
        return false;
    }
    let word = before
        .trim_end_matches(|c: char| c.is_whitespace() || "`\"'*".contains(c))
        .rsplit(|c: char| !c.is_ascii_alphabetic())
        .next()
        .unwrap_or("");
    let version = first
        .strip_prefix('v')
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    version
        || first == "api"
        || ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"].contains(&word)
}

/// Whether the character before `start` allows an absolute path to start there.
fn starts_path(line: &str, start: usize, mark: &str) -> bool {
    let before = &line[..start];
    let rest = &line[start..];
    let Some(prev) = before.chars().next_back() else {
        return true;
    };
    let rooted = || {
        let first = rest
            .trim_start_matches(['/', '\\'])
            .split(['/', '\\'])
            .next()
            .unwrap_or("");
        ROOTS.contains(&first)
    };
    match mark {
        // `</b>` closes an HTML tag.
        "/" if prev == '<' && rest[1..].starts_with(|c: char| c.is_ascii_alphabetic()) => !rest
            [1..]
            .trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '-')
            .starts_with('>'),
        // `-I/usr/include`
        "/" if prev.is_ascii_alphabetic() => {
            let opt = &before[..before.len() - 1];
            rooted()
                && opt.ends_with('-')
                && !opt[..opt.len() - 1].ends_with(|c: char| !c.is_whitespace())
        }
        "/" | "//" | "\\" | "\\\\" => {
            if prev.is_alphanumeric() || "./~@}\\".contains(prev) {
                false
            } else {
                // `**/glob` is not a path, `**/home/x**` is one in bold.
                !"*_-)]".contains(prev) || rooted()
            }
        }
        _ => !(prev.is_alphanumeric()),
    }
}

/// Where the path that starts at `start` ends. Between quotes it goes to the closing one;
/// otherwise to the end of the word, and over the next words while they go on with the path.
fn path_end(line: &str, start: usize, from: usize) -> usize {
    let before = &line[..start];
    if let Some(q) = before.chars().next_back().filter(|c| "\"'`".contains(*c))
        && before.matches(q).count() % 2 == 1
        && let Some(close) = line[from..].find(q)
    {
        return from + close;
    }
    let stop = |c: char| c.is_whitespace() || "\"'`<>|".contains(c);
    let word = |at: usize| line[at..].find(stop).map_or(line.len(), |n| at + n);
    let mut end = word(from);
    loop {
        // `C:\Program Files (x86)\x`: a Windows path may go on a few words later.
        let windows = line[start..end].contains('\\');
        let mut at = end;
        let mut next = None;
        for _ in 0..if windows { 3 } else { 1 } {
            if !line[at..].starts_with(' ') || line[at..].starts_with("  ") {
                break;
            }
            let w = at + 1..word(at + 1);
            let text = &line[w.clone()];
            let goes_on = if windows {
                text.contains('\\')
            } else {
                text.contains('/') && text.starts_with(char::is_alphanumeric)
            };
            if text.is_empty() || text.contains("://") {
                break;
            }
            at = w.end;
            if goes_on {
                next = Some(w.end);
                break;
            }
        }
        match next {
            Some(e) => end = e,
            None => break,
        }
    }
    let kept =
        line[start..end].trim_end_matches(['.', ',', ';', ':', ')', ']', '*', '_', '!', '?']);
    (start + kept.len()).max(from)
}

/// Hosts of git forges, where an address names a repository.
fn is_remote(scheme: &str, url: &str) -> bool {
    if !matches!(scheme, "http" | "https" | "ws" | "wss" | "mailto") {
        return true;
    }
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("").to_lowercase();
    let host = host.split(':').next().unwrap_or("");
    let path = rest[authority.len()..]
        .split(['?', '#'])
        .next()
        .unwrap_or("");
    let path = path.trim_end_matches([')', ']', '.', ',', ';', '/', '*']);
    path.ends_with(".git")
        || path.contains(".git/")
        || host.split('.').any(|label| {
            [
                "git",
                "github",
                "gitlab",
                "gitea",
                "forgejo",
                "bitbucket",
                "codeberg",
                "gogs",
            ]
            .contains(&label)
        })
        || ["dev.azure.com", "ssh.dev.azure.com", "git.sr.ht"].contains(&host)
        || host.ends_with(".visualstudio.com")
        || host.ends_with("githubusercontent.com")
}

/// Every piece to hide in `text`, unordered and possibly overlapping.
fn spans(text: &str, known: Known<'_>) -> Vec<(Range<usize>, HiddenKind)> {
    let p = patterns();
    let mut out: Vec<(Range<usize>, HiddenKind)> = Vec::new();
    for f in inspect::find(text, known.places) {
        if f.kind != LeakKind::User {
            let line_end = text[f.end..].find('\n').map_or(text.len(), |n| f.end + n);
            let line_start = text[..f.start].rfind('\n').map_or(0, |n| n + 1);
            let end = path_end(
                &text[line_start..line_end],
                f.start - line_start,
                f.end - line_start,
            );
            out.push((f.start..line_start + end, HiddenKind::LocalPath));
        }
    }
    for key in known.external.iter().filter(|k| !k.is_empty()) {
        for form in [key.clone(), key.replace('/', "\\")] {
            for (s, m) in text.match_indices(form.as_str()) {
                out.push((s..s + m.len(), HiddenKind::LocalPath));
            }
        }
    }
    let mut base = 0;
    for full in text.split_inclusive('\n') {
        let line = full.trim_end_matches('\n');
        let mut add = |r: Range<usize>, k| out.push((base + r.start..base + r.end, k));
        let value = |c: &regex::Captures<'_>| {
            ["s", "a", "b", "c"]
                .iter()
                .find_map(|n| c.name(n))
                .or_else(|| c.get(0))
                .map(|m| m.range())
        };
        for re in &p.secrets {
            for c in re.captures_iter(line) {
                if let Some(r) = value(&c) {
                    add(r, HiddenKind::Secret);
                }
            }
        }
        for c in p.named.captures_iter(line) {
            if let Some(r) = value(&c).filter(|r| looks_secret(&line[r.clone()])) {
                add(r, HiddenKind::Secret);
            }
        }
        for m in p.opaque.find_iter(line) {
            if looks_random(m.as_str()) {
                add(m.range(), HiddenKind::Secret);
            }
        }
        // Addresses: a remote goes whole; another one stays, and nothing in it is a path.
        let mut urls: Vec<Range<usize>> = Vec::new();
        for c in p.url.captures_iter(line) {
            let (Some(m), Some(scheme)) = (c.get(0), c.name("scheme")) else {
                continue;
            };
            let scheme = scheme.as_str().to_lowercase();
            if matches!(
                scheme.as_str(),
                "file" | "vscode" | "vscode-insiders" | "cursor" | "idea" | "zed" | "jetbrains"
            ) {
                add(
                    m.start()..path_end(line, m.start(), m.end()),
                    HiddenKind::LocalPath,
                );
            } else if is_remote(&scheme, m.as_str()) {
                let kept = m.as_str().trim_end_matches([')', ']', '.', ',', ';', '*']);
                add(m.start()..m.start() + kept.len(), HiddenKind::RemoteUrl);
            }
            urls.push(m.range());
        }
        for m in p.scp.find_iter(line) {
            if !urls.iter().any(|u| u.contains(&m.start())) {
                add(m.range(), HiddenKind::RemoteUrl);
            }
        }
        let mut at = 0;
        while let Some(m) = p.path.find_at(line, at) {
            // Every mark starts with one ASCII byte: a refused one may hide another (`em:/x`).
            at = m.start() + 1;
            if urls.iter().any(|u| u.contains(&m.start())) {
                continue;
            }
            // A lone bar between words, or the end of one, names no file.
            let named = line[m.end()..]
                .starts_with(|c: char| c.is_alphanumeric() || "._-@$%{?".contains(c));
            let lone = matches!(m.as_str(), "/" | "//" | "\\" | "\\\\");
            // `\(`, `\*`, `\n`: an escape, unless it goes on as a path.
            let escape = m.as_str() == "\\"
                && !ROOTS.iter().any(|r| {
                    line[m.end()..].starts_with(r) && line[m.end() + r.len()..].starts_with('\\')
                });
            if (lone && !named) || escape || !starts_path(line, m.start(), m.as_str()) {
                continue;
            }
            let end = path_end(line, m.start(), m.end());
            if m.as_str() == "/" && is_route(&line[..m.start()], &line[m.start()..end]) {
                continue;
            }
            add(m.start()..end, HiddenKind::LocalPath);
            at = end.max(m.end());
        }
        base += full.len();
    }
    out
}

/// `text` with every recognized piece replaced by `mark(kind)`, and how many of each kind.
pub fn redact(
    text: &str,
    known: Known<'_>,
    mark: impl Fn(HiddenKind) -> &'static str,
) -> (String, Vec<Hidden>) {
    let mut found = spans(text, known);
    found.retain(|(r, _)| !r.is_empty());
    found.sort_by_key(|(r, _)| r.start);
    let mut merged: Vec<(Range<usize>, HiddenKind)> = Vec::new();
    for (r, kind) in found {
        match merged.last_mut() {
            Some((last, k)) if r.start < last.end => {
                last.end = last.end.max(r.end);
                *k = kind.min(*k);
            }
            _ => merged.push((r, kind)),
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (r, kind) in &merged {
        out.push_str(&text[at..r.start]);
        out.push_str(mark(*kind));
        at = r.end;
    }
    out.push_str(&text[at..]);
    let hidden = HiddenKind::ALL
        .iter()
        .map(|kind| Hidden {
            kind: *kind,
            count: u32::try_from(merged.iter().filter(|(_, k)| k == kind).count())
                .unwrap_or(u32::MAX),
        })
        .filter(|h| h.count > 0)
        .collect();
    (out, hidden)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(kind: HiddenKind) -> &'static str {
        match kind {
            HiddenKind::Secret => "[S]",
            HiddenKind::LocalPath => "[P]",
            HiddenKind::RemoteUrl => "[U]",
        }
    }

    fn run(text: &str) -> String {
        redact(text, Known::default(), mark).0
    }

    /// Synthetic values, put together here so that no file of the repository holds one whole.
    fn fake(prefix: &str) -> String {
        format!("{prefix}{}", "a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6")
    }

    #[test]
    fn secrets_by_shape() {
        for prefix in [
            "ghp_",
            "gho_",
            "github_pat_",
            "glpat-",
            "xoxb-",
            "xapp-",
            "sk_live_",
            "rk_test_",
            "whsec_",
            "sk-",
            "sk-ant-",
            "AIza",
            "ya29.",
            "npm_",
            "pypi-",
            "hf_",
            "lin_api_",
            "sbp_",
            "hvs.",
            "eyJhbGci.eyJzdWIi.",
            "GOCSPX-",
            "",
        ] {
            let value = fake(prefix);
            for text in [
                format!("usar {value} no teste"),
                format!("(`{value}`)"),
                format!("**{value}**"),
                format!("x={value}."),
            ] {
                let out = run(&text);
                assert!(out.contains("[S]"), "{text} -> {out}");
                assert!(!out.contains("a1B2c3D4"), "{text} -> {out}");
            }
        }
        let aws = format!("AKIA{}", "A1B2C3D4E5F6G7H8");
        assert_eq!(run(&format!("chave {aws}, fim")), "chave [S], fim");
        let dash = "-----";
        let key =
            format!("{dash}BEGIN RSA PRIVATE KEY{dash} MIIabc def {dash}END RSA PRIVATE KEY{dash}");
        assert_eq!(run(&format!("a {key} b")), "a [S] b");
        assert_eq!(
            run(&format!("a {dash}BEGIN PRIVATE KEY{dash} MIIabc def\nb")),
            "a [S]\nb"
        );
    }

    #[test]
    fn secrets_by_name() {
        for (text, want) in [
            ("senha: hunter2", "senha: [S]"),
            ("Senha = hunter2 e fim", "Senha = [S] e fim"),
            ("**Senha:** hunter2", "**Senha:** [S]"),
            ("**Password**: hunter2", "**Password**: [S]"),
            (r#""password": "duas palavras""#, r#""password": "[S]""#),
            ("DB_PASSWORD=hunter2", "DB_PASSWORD=[S]"),
            ("PGPASSWORD='a b' psql", "PGPASSWORD='[S]' psql"),
            ("API_KEY=abc", "API_KEY=[S]"),
            ("API_TOKEN_V2=abc", "API_TOKEN_V2=[S]"),
            ("token: abcd1234efgh", "token: [S]"),
            ("client secret: abcd_efgh", "client secret: [S]"),
            ("--password hunter2", "--password [S]"),
            ("--token=abc", "--token=[S]"),
            ("curl -u ana:hunter2 x", "curl -u ana:[S] x"),
            ("Authorization: Bearer abc.def1", "Authorization: [S]"),
            ("header Bearer abc.def1 ok", "header Bearer [S] ok"),
            (
                "https://app.example/x?sig=abc&b=1",
                "https://app.example/x?sig=[S]&b=1",
            ),
            (
                "https://ana:p4ss@app.example/x",
                "https://[S]@app.example/x",
            ),
        ] {
            assert_eq!(run(text), want, "{text}");
        }
    }

    #[test]
    fn prose_about_secrets_stays() {
        for text in [
            "QUANDO o token expira ENTÃO o sistema nega",
            "token: expira em 15 minutos",
            "Token: obrigatório",
            "API key: opcional",
            "o secret é girado a cada 30 dias",
            "commit 36f6562a1b2c3d4e5f60718293a4b5c6d7e8f901",
            "token: src/auth/token_v2.rs:120",
            ".specs/features/acme-142-service-tokens/tasks.md:12",
            "basic auth e bearer token",
        ] {
            assert_eq!(run(text), text);
        }
    }

    #[test]
    fn absolute_paths_by_shape() {
        for (text, want) in [
            ("ver /home/bia/x/y.rs:12 ok", "ver [P] ok"),
            ("(/home/bia/x).", "([P])."),
            ("`/home/bia/Meus Docs/nota final.md` ok", "`[P]` ok"),
            ("\"/home/bia/Meus Docs/a b.md\"", "\"[P]\""),
            ("/home/bia/Meus Docs/a.md", "[P]"),
            ("**/home/bia/x**", "**[P]**"),
            ("X=/opt/acme/bin", "X=[P]"),
            ("em:/srv/acme", "em:[P]"),
            ("cc -I/usr/include x", "cc -I[P] x"),
            ("~/acme/x", "[P]"),
            ("~bia/acme", "[P]"),
            ("$HOME/acme e ${HOME}/b", "[P] e [P]"),
            (r"%USERPROFILE%\acme", "[P]"),
            (r"C:\Users\Bia Maria\Docs\x.md fim", "[P] fim"),
            (r"C:\Program Files (x86)\Acme\x.exe", "[P]"),
            ("d:/acme/x", "[P]"),
            (r"\\servidor\pasta\x", "[P]"),
            (r"\\?\C:\acme\x", "[P]"),
            (r"\Users\bia\x", "[P]"),
            ("//servidor/pasta", "[P]"),
            ("file:///home/bia/x.md", "[P]"),
            ("vscode://file/home/bia/x.md:3", "[P]"),
            ("[nota](/home/bia/nota.md)", "[nota]([P])"),
            ("GET /etc/passwd", "GET [P]"),
            ("/dados/acme/x", "[P]"),
        ] {
            assert_eq!(run(text), want, "{text}");
        }
    }

    #[test]
    fn what_is_not_an_absolute_path_stays() {
        for text in [
            "src/a.rs:12 e ../irmao/b.md",
            "e/ou, 1/2, a / b",
            "**/*.rs e src/**/x.ts",
            "<b>negrito</b>",
            "GET /tokens e `POST /tokens/{id}`",
            "/api/tokens e /v1/tokens",
            "https://app.example/home/x",
            "@/components/ui",
            r"escapado \*assim\* e \n",
            "12/10/2026",
        ] {
            assert_eq!(run(text), text);
        }
    }

    #[test]
    fn remotes_go_and_other_addresses_stay() {
        for (text, want) in [
            ("git@github.com:acme/x.git", "[U]"),
            ("ssh://git@host.example/acme/x", "[U]"),
            ("(https://github.com/acme/x/pull/1)", "([U])"),
            ("https://git.acme.example/x", "[U]"),
            ("https://code.acme.example/x.git", "[U]"),
            ("postgres://db.acme.example/x", "[U]"),
            (
                "https://docs.acme.example/guia",
                "https://docs.acme.example/guia",
            ),
            ("https://user:pw@gitlab.com/acme/x", "[S]"),
        ] {
            assert_eq!(run(text), want, "{text}");
        }
    }

    #[test]
    fn known_places_and_external_references() {
        let places = vec![
            (LeakKind::Home, "/dados/Ana Lima".to_owned()),
            (LeakKind::User, "ana".to_owned()),
        ];
        let external = vec!["../../fora/plano.md".to_owned()];
        let known = Known {
            places: &places,
            external: &external,
        };
        let (out, hidden) = redact(
            "a /dados/Ana Lima/x/y.md b ana\n[p](../../fora/plano.md) e ..\\..\\fora\\plano.md",
            known,
            mark,
        );
        assert_eq!(out, "a [P] b ana\n[p]([P]) e [P]");
        assert_eq!(
            hidden,
            [Hidden {
                kind: HiddenKind::LocalPath,
                count: 3
            }]
        );
    }

    /// The index keeps a Windows folder in the verbatim form; a spec brings it as people write
    /// it. The names have spaces, so the shape of the path alone does not tell where it ends.
    #[test]
    fn a_known_windows_folder_is_hidden_in_every_form() {
        for (root, written) in [
            (
                r"\\?\C:\Users\Ana Maria Lima\wt\a b c",
                [
                    r"\\?\C:\Users\Ana Maria Lima\wt\a b c",
                    r"C:\Users\Ana Maria Lima\wt\a b c",
                    "C:/Users/Ana Maria Lima/wt/a b c",
                ],
            ),
            (
                r"\\?\UNC\nas\Ana Maria Lima\a b c",
                [
                    r"\\?\UNC\nas\Ana Maria Lima\a b c",
                    r"\\nas\Ana Maria Lima\a b c",
                    "//nas/Ana Maria Lima/a b c",
                ],
            ),
        ] {
            let places: Vec<_> = inspect::forms(std::path::Path::new(root))
                .into_iter()
                .map(|f| (LeakKind::Repository, f))
                .collect();
            let known = Known {
                places: &places,
                external: &[],
            };
            for path in written {
                for tail in ["", "/x.md", r"\x.md"] {
                    let (out, _) = redact(&format!("ver {path}{tail} aqui"), known, mark);
                    assert_eq!(out, "ver [P] aqui", "{path}{tail}");
                }
            }
        }
    }
}
