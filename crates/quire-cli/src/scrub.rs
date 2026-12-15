//! Removes from a message or a value everything that could identify a local machine or a
//! secret (SKI-56, "caminhos e dados pessoais"): absolute paths, the home directory, URLs and
//! git remotes, credentials, control characters and oversized text.
//!
//! Applied to the whole JSON of `quire status` and to every line the MCP server writes, so the
//! two surfaces carry the same data behind the same filter, and to the diagnostics of both.
//! Relative paths the report builds itself are left alone: they never start with a prefix.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// Longer text is cut: a spec file must not make an answer unbounded.
const MAX_TEXT: usize = 4000;

/// Characters that open a token (a path or a URL right after one of them is still a token).
const LEAD: &[char] = &['"', '\'', '(', '[', '<', '`'];
/// Characters that close a token: a sentence's period is not part of the path before it.
const TRAIL: &[char] = &['"', '\'', ')', ']', '>', '`', ',', ';', '.'];

/// The filter of one run: the absolute prefixes that become relative or a marker.
#[derive(Debug, Default, Clone)]
pub struct Scrub {
    /// The roots the operator gave, the working directory and the home directory, longest
    /// first, so a root inside the home directory is matched before it.
    prefixes: Vec<(String, String)>,
}

impl Scrub {
    /// `roots` as the operator gave them (already absolute), the working directory and the
    /// home directory of the user. A prefix matches only on a boundary, so a folder whose name
    /// merely starts like one of them is not touched.
    pub fn new(roots: &[PathBuf], cwd: &Path) -> Self {
        let mut prefixes = Vec::new();
        let mut push = |p: &Path, with: &str| {
            let text = p.to_string_lossy().into_owned();
            if text.len() > 1 && !prefixes.iter().any(|(t, _)| t == &text) {
                prefixes.push((text, with.to_owned()));
            }
        };
        for r in roots {
            match r.canonicalize() {
                Ok(c) => push(&c, "."),
                Err(_) => push(r, "."),
            }
        }
        push(&cwd.canonicalize().unwrap_or_else(|_| cwd.to_path_buf()), ".");
        if let Some(home) = home() {
            push(&home, "<home>");
        }
        // Longest first: a root inside another root or inside the home directory wins.
        prefixes.sort_by_key(|(t, _)| std::cmp::Reverse(t.len()));
        Self { prefixes }
    }

    /// One message: prefixes made relative, tokens that are paths, URLs or credentials
    /// replaced, control characters removed and the text cut to [`MAX_TEXT`].
    pub fn scrub(&self, text: &str) -> String {
        let mut out = text.to_owned();
        for (prefix, with) in &self.prefixes {
            out = replace_prefix(&out, prefix, with);
        }
        clean(&filter_tokens(&out))
    }

    /// Every string of `value`, in place.
    pub fn value(&self, v: &mut Value) {
        match v {
            Value::String(s) => *s = self.scrub(s),
            Value::Array(items) => items.iter_mut().for_each(|i| self.value(i)),
            Value::Object(map) => map.values_mut().for_each(|i| self.value(i)),
            _ => {}
        }
    }
}

/// The user's home directory, when it can be told.
fn home() -> Option<PathBuf> {
    let raw = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    let p = PathBuf::from(raw);
    Some(p.canonicalize().unwrap_or(p))
}

/// Replaces `prefix` when it ends on a boundary (the end of the text or a path separator),
/// so `/home/rafael` never rewrites `/home/rafael2`.
fn replace_prefix(text: &str, prefix: &str, with: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(prefix) {
        let before_ok = match rest[..i].chars().next_back() {
            None => true,
            Some(c) => c.is_whitespace() || matches!(c, '"' | '\'' | '(' | '[' | '=' | ':'),
        };
        let after = &rest[i + prefix.len()..];
        let after_ok = after
            .chars()
            .next()
            .is_none_or(|c| c == '/' || c == '\\');
        out.push_str(&rest[..i]);
        if before_ok && after_ok {
            out.push_str(with);
        } else {
            out.push_str(prefix);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Replaces each token that is a URL or remote, a credential or an absolute path.
fn filter_tokens(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut secret_next = false;
    for chunk in text.split_inclusive(char::is_whitespace) {
        let trimmed = chunk.trim_end_matches(char::is_whitespace);
        let tail = &chunk[trimmed.len()..];
        let lead = trimmed.len() - trimmed.trim_start_matches(LEAD).len();
        let core_raw = &trimmed[lead..];
        let core = core_raw.trim_end_matches(TRAIL);
        let trail = &core_raw[core.len()..];
        if secret_next {
            out.push_str("<secret>");
            out.push_str(tail);
            secret_next = false;
            continue;
        }
        let (core, carry) = classify(core);
        if carry {
            secret_next = true;
        }
        out.push_str(&trimmed[..lead]);
        out.push_str(&core);
        out.push_str(trail);
        out.push_str(tail);
    }
    out
}

/// What one token becomes: the replacement and whether the token after it is a secret.
fn classify(token: &str) -> (String, bool) {
    let lower = token.to_ascii_lowercase();
    if lower == "bearer" {
        return ("<secret>".to_owned(), true);
    }
    if token.contains("://") || token.starts_with("git@") {
        return ("<url>".to_owned(), false);
    }
    for sep in ['=', ':'] {
        if let Some((key, value)) = token.split_once(sep)
            && !value.is_empty()
            && is_secret_key(key)
        {
            return (format!("{key}{sep}<secret>"), false);
        }
    }
    if is_absolute(token) {
        return ("<path>".to_owned(), false);
    }
    (token.to_owned(), false)
}

fn is_secret_key(key: &str) -> bool {
    matches!(
        key.trim().trim_matches('"').trim_matches('\'').to_ascii_lowercase().as_str(),
        "token"
            | "password"
            | "passwd"
            | "secret"
            | "api_key"
            | "apikey"
            | "authorization"
            | "auth"
            | "credential"
    )
}

/// An absolute local path: unix, windows drive or UNC.
fn is_absolute(token: &str) -> bool {
    if token.starts_with('/') {
        return true;
    }
    if token.starts_with("\\\\") {
        return true;
    }
    let bytes = token.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'/' | b'\\')
}

/// Control characters (terminal and log formatting) out, then the length limit.
fn clean(text: &str) -> String {
    let mut out: String = text.chars().filter(|c| !c.is_control()).collect();
    if out.chars().count() > MAX_TEXT {
        let cut: String = out.chars().take(MAX_TEXT - 1).collect();
        out = format!("{cut}…");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scrub() -> Scrub {
        Scrub::new(
            &[PathBuf::from("/work/repo")],
            Path::new("/work/repo"),
        )
    }

    #[test]
    fn roots_become_relative_and_the_home_becomes_a_marker() {
        let s = scrub();
        assert_eq!(s.scrub("/work/repo/.specs/features/a.md"), "./.specs/features/a.md");
        assert_eq!(s.scrub("see /work/repo/other"), "see ./other");
        assert_eq!(s.scrub("/elsewhere/x"), "<path>");
        assert_eq!(s.scrub("/work/repository/x"), "<path>");
        let home = Scrub::new(&[], Path::new("/work/repo"));
        let home_prefix = home
            .prefixes
            .iter()
            .find(|(_, with)| with == "<home>")
            .map(|(p, _)| p.clone())
            .unwrap_or_else(|| "/home/someone".to_owned());
        assert_eq!(
            home.scrub(&format!("{home_prefix}/notes/x")),
            "<home>/notes/x"
        );
    }

    #[test]
    fn urls_remotes_and_credentials_never_pass() {
        let s = scrub();
        assert_eq!(s.scrub("curl https://example.test/a"), "curl <url>");
        assert_eq!(s.scrub("git@git.example.com:acme/x.git"), "<url>");
        assert_eq!(s.scrub("token=abc123"), "token=<secret>");
        assert_eq!(s.scrub("Authorization: Bearer abc"), "Authorization: <secret>");
        assert_eq!(s.scrub("Bearer abc"), "<secret> <secret>");
        // Relative paths of the report stay as they are.
        assert_eq!(s.scrub(".specs/features/a.md"), ".specs/features/a.md");
        assert_eq!(s.scrub("spec.md:12"), "spec.md:12");
    }

    #[test]
    fn control_characters_are_removed_and_long_text_is_cut() {
        let s = scrub();
        assert_eq!(s.scrub("a\u{1b}[31mb\u{7f}c"), "abc");
        assert_eq!(s.scrub("line\nbreak"), "linebreak");
        let long = "x".repeat(MAX_TEXT + 50);
        let out = s.scrub(&long);
        assert_eq!(out.chars().count(), MAX_TEXT);
        assert!(out.ends_with('…'));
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
