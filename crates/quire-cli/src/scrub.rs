//! Keeps what identifies the machine or is a secret out of the answers of `quire status` and
//! `quire mcp` (SKI-56): absolute paths, the home directory, URLs and git remotes, credentials
//! of a known shape, control characters and oversized text.
//!
//! Every string of the JSON, every line of the text output and every diagnostic of the two
//! commands goes through it, so an allowed field (a title, a branch name) cannot carry what the
//! report itself never includes. When in doubt it hides: any word that starts with `/` is taken
//! for a path. The relative paths the report builds stay as they are.
//!
//! What it cannot know: a secret without a known shape or name next to it, and a path with
//! spaces that is not under one of the folders it was given.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::lint::plain;

/// Longer text is cut: a spec file must not make an answer unbounded.
pub(crate) const MAX_TEXT: usize = 4000;

/// Characters that open a token (a path right after one of them is still a path).
const LEAD: &[char] = &['"', '\'', '(', '[', '<', '`'];
/// Characters that close a token: a sentence's period is not part of the path before it.
const TRAIL: &[char] = &['"', '\'', ')', ']', '>', '`', ',', ';', '.'];
/// Characters a path can follow inside a token, as in `--dir=/x`.
const JOIN: &[char] = &['=', ':', ',', ';', '|', '(', '[', '<', '"', '\'', '`'];

/// Names that announce a secret; a longer name ends with one of them (`DB_PASSWORD`).
const SECRET_NAMES: &[&str] = &[
    "token",
    "password",
    "passwd",
    "senha",
    "secret",
    "api_key",
    "api-key",
    "apikey",
    "access_key",
    "private_key",
    "authorization",
    "credential",
    "credentials",
];

/// Beginnings of credentials that say what they are.
const SECRET_PREFIXES: &[&str] = &[
    "ghp_",
    "gho_",
    "ghs_",
    "ghu_",
    "github_pat_",
    "glpat-",
    "sk-",
    "xoxb-",
    "xoxp-",
    "AKIA",
    "eyJ",
];

/// The filter of one run: the folders that become a relative path or a marker.
#[derive(Debug, Default, Clone)]
pub(crate) struct Scrub {
    /// Longest first, so a root inside the home directory is matched before it.
    prefixes: Vec<(String, String)>,
}

impl Scrub {
    /// `places` are absolute folders or files with what to print instead of each; the home
    /// directory of the user becomes `<home>`.
    pub(crate) fn new(places: &[(PathBuf, String)]) -> Self {
        Self::with_home(places, home().as_deref())
    }

    fn with_home(places: &[(PathBuf, String)], home: Option<&Path>) -> Self {
        let mut prefixes: Vec<(String, String)> = Vec::new();
        let mut push = |p: &Path, with: &str| {
            // As the system writes it and, on Windows, without the verbatim prefix and with `/`.
            let whole = p.to_string_lossy().into_owned();
            let short = plain(p).to_string_lossy().into_owned();
            let slashes = short.replace('\\', "/");
            for text in [whole, short, slashes] {
                let text = text.trim_end_matches(['/', '\\']).to_owned();
                if text.len() > 1 && !prefixes.iter().any(|(t, _)| t == &text) {
                    prefixes.push((text, with.to_owned()));
                }
            }
        };
        for (p, with) in places {
            push(p, with);
            if let Ok(real) = p.canonicalize() {
                push(&real, with);
            }
        }
        if let Some(home) = home {
            push(home, "<home>");
            if let Ok(real) = home.canonicalize() {
                push(&real, "<home>");
            }
        }
        prefixes.sort_by_key(|(t, _)| std::cmp::Reverse(t.len()));
        Self { prefixes }
    }

    /// One message, on one line: control characters removed, known folders replaced, then the
    /// tokens that are paths, URLs or credentials, and the text cut to [`MAX_TEXT`].
    pub(crate) fn text(&self, text: &str) -> String {
        let mut out = printable(text);
        for (prefix, with) in &self.prefixes {
            out = replace_prefix(&out, prefix, with);
        }
        shorten(filter_tokens(&out))
    }

    /// Every string of `value`, in place. The names of the fields are fixed in the code, so
    /// only values need it.
    pub(crate) fn value(&self, v: &mut Value) {
        match v {
            Value::String(s) => *s = self.text(s),
            Value::Array(items) => items.iter_mut().for_each(|i| self.value(i)),
            Value::Object(map) => map.values_mut().for_each(|i| self.value(i)),
            _ => {}
        }
    }
}

/// The user's home directory, when it can be told.
fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

/// Replaces `prefix` where it starts and ends on a boundary, so `/home/ana` never rewrites
/// `/home/anabel`.
fn replace_prefix(text: &str, prefix: &str, with: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(prefix) {
        let before = rest[..i].chars().next_back();
        let before_ok =
            before.is_none_or(|c| c.is_whitespace() || JOIN.contains(&c) || LEAD.contains(&c));
        let after = &rest[i + prefix.len()..];
        let after_ok = after
            .chars()
            .next()
            .is_none_or(|c| !(c.is_alphanumeric() || matches!(c, '-' | '_' | '.')));
        out.push_str(&rest[..i]);
        out.push_str(if before_ok && after_ok { with } else { prefix });
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Replaces each token that is a URL or remote, a credential or an absolute path.
fn filter_tokens(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    // The token before this one was the name of a secret.
    let mut announced = false;
    for chunk in text.split_inclusive(char::is_whitespace) {
        let trimmed = chunk.trim_end_matches(char::is_whitespace);
        let tail = &chunk[trimmed.len()..];
        if trimmed.is_empty() {
            out.push_str(tail);
            continue;
        }
        let opened = trimmed.trim_start_matches(LEAD);
        let lead = &trimmed[..trimmed.len() - opened.len()];
        let core = opened.trim_end_matches(TRAIL);
        let trail = &opened[core.len()..];
        out.push_str(lead);
        if announced && looks_secret(core) {
            out.push_str("<secret>");
            announced = false;
        } else {
            // "Authorization: Bearer x": the scheme is not the secret, what follows it is.
            let scheme = core.eq_ignore_ascii_case("bearer") || core.eq_ignore_ascii_case("basic");
            announced = scheme || core.strip_suffix([':', '=']).is_some_and(is_secret_name);
            out.push_str(&classify(core));
        }
        out.push_str(trail);
        out.push_str(tail);
    }
    out
}

/// What one token becomes.
fn classify(token: &str) -> String {
    if token.contains("://") || is_scp_remote(token) {
        return "<url>".to_owned();
    }
    if let Some(i) = token.find(['=', ':'])
        && i + 1 < token.len()
        && is_secret_name(&token[..i])
    {
        return format!("{}<secret>", &token[..=i]);
    }
    if SECRET_PREFIXES.iter().any(|p| token.starts_with(p)) && token.len() >= 16 {
        return "<secret>".to_owned();
    }
    if is_absolute(token) {
        return "<path>".to_owned();
    }
    // A path joined to what comes before it, as in `--dir=/x`.
    for (i, c) in token.char_indices() {
        let next = i + c.len_utf8();
        if JOIN.contains(&c) && is_absolute(&token[next..]) {
            return format!("{}<path>", &token[..next]);
        }
    }
    token.to_owned()
}

/// `user@host:path`, the short form of a git remote.
fn is_scp_remote(token: &str) -> bool {
    token
        .split_once('@')
        .is_some_and(|(user, rest)| !user.is_empty() && rest.contains(':'))
}

fn is_secret_name(name: &str) -> bool {
    let name = name.trim_matches(['"', '\'', '-']).to_ascii_lowercase();
    SECRET_NAMES.iter().any(|s| name.ends_with(s))
}

/// After a name such as `token:`, prose also follows ("Token: refresh flow"); a value with a
/// digit or long enough is taken for the secret.
fn looks_secret(token: &str) -> bool {
    token.len() >= 16 || (token.len() >= 6 && token.chars().any(|c| c.is_ascii_digit()))
}

/// An absolute local path: Unix, Windows drive or UNC.
fn is_absolute(token: &str) -> bool {
    let bytes = token.as_bytes();
    token.starts_with('/')
        || token.starts_with(r"\\")
        || (bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'/' | b'\\'))
}

/// `text` without terminal sequences, control characters and the invisible characters that
/// reorder or hide text; a line break becomes a space.
fn printable(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' if chars.peek() == Some(&'[') => {
                chars.next();
                // CSI: parameters, then one final byte between `@` and `~`.
                while chars.next_if(|c| matches!(c, ' '..='?')).is_some() {}
                chars.next_if(|c| matches!(c, '@'..='~'));
            }
            '\n' | '\r' | '\t' => out.push(' '),
            '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2060}' | '\u{feff}' => {}
            '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

fn shorten(text: String) -> String {
    match text.char_indices().nth(MAX_TEXT) {
        None => text,
        Some(_) => {
            let mut cut: String = text.chars().take(MAX_TEXT - 1).collect();
            cut.push('…');
            cut
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scrub() -> Scrub {
        Scrub::with_home(
            &[(PathBuf::from("/work/repo"), ".".to_owned())],
            Some(Path::new("/home/ana")),
        )
    }

    #[test]
    fn roots_become_relative_and_other_absolute_paths_a_marker() {
        let s = scrub();
        assert_eq!(s.text("/work/repo/.specs/a.md"), "./.specs/a.md");
        assert_eq!(s.text("see /work/repo: denied"), "see .: denied");
        assert_eq!(s.text("/elsewhere/x"), "<path>");
        assert_eq!(s.text("/work/repository/x"), "<path>");
        assert_eq!(s.text("/home/ana/my notes/x"), "<home>/my notes/x");
        assert_eq!(s.text("/home/anabel/x"), "<path>");
        assert_eq!(s.text(r"open C:\Users\ana\x."), "open <path>.");
        assert_eq!(s.text(r"\\server\share\x"), "<path>");
        assert_eq!(s.text("run --dir=/etc/x now"), "run --dir=<path> now");
        assert_eq!(s.text("(/etc/x)"), "(<path>)");
        // Relative paths of the report stay as they are.
        assert_eq!(s.text(".specs/features/a.md:12"), ".specs/features/a.md:12");
        assert_eq!(s.text("r2/.specs and/or b"), "r2/.specs and/or b");
    }

    #[test]
    fn urls_remotes_and_credentials_never_pass() {
        let s = scrub();
        assert_eq!(s.text("curl https://example.test/a"), "curl <url>");
        assert_eq!(s.text("git@git.example.test:acme/x.git"), "<url>");
        assert_eq!(s.text("token=abc"), "token=<secret>");
        assert_eq!(s.text("DB_PASSWORD=abc"), "DB_PASSWORD=<secret>");
        assert_eq!(
            s.text("Authorization: Bearer abc123def"),
            "Authorization: Bearer <secret>"
        );
        assert_eq!(s.text("password: hunter22"), "password: <secret>");
        assert_eq!(s.text("ghp_0123456789abcdef0123"), "<secret>");
        // Prose about the same words stays readable.
        assert_eq!(s.text("Token: refresh flow"), "Token: refresh flow");
        assert_eq!(s.text("Bearer authentication"), "Bearer authentication");
    }

    #[test]
    fn control_characters_are_removed_and_long_text_is_cut() {
        let s = scrub();
        assert_eq!(s.text("a\u{1b}[31mb\u{7f}c\u{202e}d"), "abcd");
        assert_eq!(s.text("line\nbreak"), "line break");
        // A control character does not split a secret or a path in two.
        assert_eq!(s.text("to\u{7}ken=abc"), "token=<secret>");
        let out = s.text(&"x".repeat(MAX_TEXT + 50));
        assert_eq!(out.chars().count(), MAX_TEXT);
        assert!(out.ends_with('…'));
        assert_eq!(s.text(&"x".repeat(MAX_TEXT)).len(), MAX_TEXT);
    }

    #[test]
    fn the_whole_value_is_filtered() {
        let s = scrub();
        let mut v = serde_json::json!({
            "path": ".specs/a",
            "cmd": "test --dir /work/repo/target",
            "nested": [{"detail": "see https://example.test"}]
        });
        s.value(&mut v);
        assert_eq!(v["path"], ".specs/a");
        assert_eq!(v["cmd"], "test --dir ./target");
        assert_eq!(v["nested"][0]["detail"], "see <url>");
    }
}
