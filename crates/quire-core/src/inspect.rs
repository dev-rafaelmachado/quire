//! Paths of this machine in a text that is about to leave the app: the check of the export
//! (EXP-02) and of "Copiar contexto" (CTX-03). It knows only the places it is given (the copy,
//! the repository, the configuration, the home folder, the user name); [`crate::redact`] adds
//! the absolute paths and secrets that a spec file may bring from anywhere else.

use std::path::Path;

use serde::Serialize;

/// What a found path is (EXP-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum LeakKind {
    Instance,
    Repository,
    Config,
    Home,
    User,
}

/// Where one was found: byte offsets in the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub start: usize,
    pub end: usize,
    pub kind: LeakKind,
}

/// `p` as a person writes it: without the Windows verbatim prefix, which the canonical form of a
/// folder carries (`\\?\C:\x` is `C:\x`, `\\?\UNC\nas\x` is `\\nas\x`).
pub(crate) fn plain(p: &Path) -> String {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}"),
        None => s.strip_prefix(r"\\?\").unwrap_or(&s).to_owned(),
    }
}

/// `p` in the forms it can take in a text: as people write it, with `/` and with `\`. The
/// verbatim form of a drive has the plain one inside it; the one of a network folder does not, so
/// what follows its prefix is a form too.
pub fn forms(p: &Path) -> Vec<String> {
    let s = p.to_string_lossy();
    let mut out = Vec::new();
    for s in [plain(p), s.strip_prefix(r"\\?\").unwrap_or(&s).to_owned()] {
        out.extend([s.replace('\\', "/"), s.replace('/', "\\"), s]);
    }
    out.retain(|f| f.len() > 3);
    out.sort();
    out.dedup();
    out
}

/// Occurrences of the needles in `text`, in order. The longest (most specific) needle claims a
/// place first, and a claimed place is not reported again. The user name only counts as a whole
/// word.
pub fn find(text: &str, needles: &[(LeakKind, String)]) -> Vec<Found> {
    let mut needles: Vec<&(LeakKind, String)> =
        needles.iter().filter(|(_, n)| !n.is_empty()).collect();
    needles.sort_by_key(|(_, n)| std::cmp::Reverse(n.len()));
    let mut taken: Vec<Found> = Vec::new();
    for (kind, needle) in needles {
        for (start, _) in text.match_indices(needle.as_str()) {
            let end = start + needle.len();
            if *kind == LeakKind::User {
                let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
                if word(text[..start].chars().next_back()) || word(text[end..].chars().next()) {
                    continue;
                }
            }
            if taken.iter().any(|f| start < f.end && f.start < end) {
                continue;
            }
            taken.push(Found {
                start,
                end,
                kind: *kind,
            });
        }
    }
    taken.sort_by_key(|f| f.start);
    taken
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_is_a_path_that_opens() {
        for (path, want) in [
            (r"\\?\C:\acme\wt", r"C:\acme\wt"),
            (r"\\?\UNC\nas\acme\wt", r"\\nas\acme\wt"),
            (r"\\nas\acme\wt", r"\\nas\acme\wt"),
            ("/acme/wt", "/acme/wt"),
        ] {
            assert_eq!(plain(Path::new(path)), want);
        }
    }
}
