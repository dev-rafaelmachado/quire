//! Paths of this machine in a text that is about to leave the app: the check of the export
//! (EXP-02) and of "Copiar contexto" (CTX-03). It knows only the places it is given (the copy,
//! the repository, the configuration, the home folder, the user name); [`crate::redact`] adds
//! the absolute paths and secrets that a spec file may bring from anywhere else.

use std::collections::BTreeMap;
use std::ops::Range;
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

/// `p` in the forms it can take in a text: as people write it, with `/` and with `\`; [`find`]
/// takes care of the case and of mixed or repeated separators. The verbatim form of a drive has
/// the plain one inside it; the one of a network folder does not, so what follows its prefix is a
/// form too.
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

const BARS: [char; 2] = ['/', '\\'];

/// Two characters that Windows takes for the same one in a name: equal, or with the same full
/// lower or upper case.
fn same_letter(a: char, b: char) -> bool {
    a == b
        || if a.is_ascii() && b.is_ascii() {
            a.eq_ignore_ascii_case(&b)
        } else {
            a.to_lowercase().eq(b.to_lowercase()) || a.to_uppercase().eq(b.to_uppercase())
        }
}

/// What is looked for. It is compared with the original text, one character at a time, and never
/// with a copy in another case: `İ` and `ẞ` change size there, and the offsets with them.
#[derive(PartialEq)]
struct Pattern {
    /// In a place, each run of separators is one `/`.
    chars: Vec<char>,
    place: bool,
    /// A Windows place, by its shape and not by the system the app runs on.
    any_case: bool,
    /// How many separators it starts with, at least: two for a network folder.
    lead: usize,
}

impl Pattern {
    fn word(s: &str) -> Self {
        Self {
            chars: s.chars().collect(),
            place: false,
            any_case: false,
            lead: 0,
        }
    }

    /// `/` and `\` are the same, and so are one and several of them: `C:\\Users` in JSON.
    fn place(s: &str) -> Self {
        let mut chars: Vec<char> = Vec::with_capacity(s.len());
        for c in s.chars() {
            if !BARS.contains(&c) {
                chars.push(c);
            } else if chars.last() != Some(&'/') {
                chars.push('/');
            }
        }
        let lead = (s.len() - s.trim_start_matches(BARS).len()).min(2);
        let drive = matches!(chars[..], [d, ':', '/', ..] if d.is_ascii_alphabetic());
        // What `forms` gives for `\\?\UNC\nas\x`.
        let unc = matches!(chars[..], [u, n, c, '/', ..] if [u, n, c].iter().collect::<String>().eq_ignore_ascii_case("unc"));
        Self {
            chars,
            place: true,
            any_case: lead == 2 || drive || unc,
            lead,
        }
    }

    /// Where it ends when it is at the start of `rest`.
    fn end(&self, rest: &str) -> Option<usize> {
        let mut left = rest;
        for (i, want) in self.chars.iter().enumerate() {
            if self.place && *want == '/' {
                let after = left.trim_start_matches(BARS);
                if left.len() - after.len() < if i == 0 { self.lead } else { 1 } {
                    return None;
                }
                left = after;
            } else {
                let mut chars = left.chars();
                let got = chars.next()?;
                if got != *want && !(self.any_case && same_letter(got, *want)) {
                    return None;
                }
                left = chars.as_str();
            }
        }
        Some(rest.len() - left.len())
    }

    /// Its occurrences in `text`, one after the other.
    fn find(&self, text: &str) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        let mut at = 0;
        while let Some(c) = text[at..].chars().next() {
            let rest = &text[at..];
            match self.end(rest) {
                Some(n) if n > 0 => {
                    out.push(at..at + n);
                    at += n;
                }
                // A run of separators is one: its middle is not another start.
                _ if self.place && BARS.contains(&c) => {
                    at += rest.len() - rest.trim_start_matches(BARS).len();
                }
                _ => at += c.len_utf8(),
            }
        }
        out
    }
}

/// Occurrences of the needles in `text`, in order. The longest (most specific) needle claims a
/// place first, and a claimed place is not reported again. A folder is found in any equivalent
/// form: see [`Pattern::place`], and in any case when it is one of Windows. The user name only
/// counts as a whole word, as written.
pub fn find(text: &str, needles: &[(LeakKind, String)]) -> Vec<Found> {
    let mut needles: Vec<&(LeakKind, String)> =
        needles.iter().filter(|(_, n)| !n.is_empty()).collect();
    needles.sort_by_key(|(_, n)| std::cmp::Reverse(n.len()));
    let mut seen: Vec<Pattern> = Vec::new();
    // By where they start. They never overlap, so the last one before a place is the only one
    // that can reach it.
    let mut taken: BTreeMap<usize, Found> = BTreeMap::new();
    for (kind, needle) in needles {
        let user = *kind == LeakKind::User;
        let pattern = if user {
            Pattern::word(needle)
        } else {
            // The bar at the end of a folder says nothing, except in `/` and in `C:\`.
            match needle.trim_end_matches(BARS) {
                "" => Pattern::place(needle),
                folder if folder.ends_with(':') => Pattern::place(needle),
                folder => Pattern::place(folder),
            }
        };
        if seen.contains(&pattern) {
            continue;
        }
        for Range { start, end } in pattern.find(text) {
            if user {
                let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
                if word(text[..start].chars().next_back()) || word(text[end..].chars().next()) {
                    continue;
                }
            }
            let before = taken.range(..end).next_back();
            if before.is_none_or(|(_, f)| f.end <= start) {
                let kind = *kind;
                taken.insert(start, Found { start, end, kind });
            }
        }
        seen.push(pattern);
    }
    taken.into_values().collect()
}

/// Occurrences of one path as a text writes it, with the separators of a folder.
pub(crate) fn find_path(text: &str, path: &str) -> Vec<Range<usize>> {
    Pattern::place(path).find(text)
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

    /// The pieces of `text` that are `place`, as the text writes them.
    fn found<'a>(text: &'a str, place: &str) -> Vec<&'a str> {
        let needles: Vec<_> = forms(Path::new(place))
            .into_iter()
            .map(|f| (LeakKind::Home, f))
            .collect();
        find(text, &needles)
            .iter()
            .map(|f| &text[f.start..f.end])
            .collect()
    }

    #[test]
    fn a_folder_is_found_in_every_equivalent_form() {
        let drive = r"\\?\C:\Users\Ana Lima";
        let share = r"\\?\UNC\nas\Ana Lima";
        let wsl = r"\\wsl.localhost\Ubuntu\home\ana";
        for (place, text, want) in [
            (drive, r"a C:\Users\Ana Lima\x", r"C:\Users\Ana Lima"),
            (drive, r"a c:\USERS\ana lima b", r"c:\USERS\ana lima"),
            (drive, r"C:/Users\Ana Lima", r"C:/Users\Ana Lima"),
            (drive, r#""C:\\Users\\Ana Lima\\x""#, r"C:\\Users\\Ana Lima"),
            (drive, r"\\?\c:\users\ana lima", r"c:\users\ana lima"),
            (
                r"C:\Users\Ana Lima\",
                r"c:\users\ana lima",
                r"c:\users\ana lima",
            ),
            (share, r"em \\NAS\ana lima\x", r"\\NAS\ana lima"),
            (share, "//nas/Ana Lima", "//nas/Ana Lima"),
            (share, r"\\\\nas\\Ana Lima", r"\\\\nas\\Ana Lima"),
            (share, r"\\?\unc\NAS\Ana Lima", r"unc\NAS\Ana Lima"),
            (
                wsl,
                r"\\WSL.localhost\ubuntu/HOME\ana",
                r"\\WSL.localhost\ubuntu/HOME\ana",
            ),
            ("/home/ana", "cd /home/ana/x", "/home/ana"),
            ("/home/ana", "cd /home//ana/x", "/home//ana"),
            // Offsets are of the original: these change size in another case.
            (r"C:\İx\ẞ", r"İẞŉ c:\İX\ß ŉ", r"c:\İX\ß"),
            (r"C:\Ação\ŉ", r"ŉ C:\AÇÃO\ŉ ŉ", r"C:\AÇÃO\ŉ"),
            (r"C:\Kelvin", "İ c:\\\u{212a}elvin", "c:\\\u{212a}elvin"),
        ] {
            assert_eq!(found(text, place), [want], "{place} in {text}");
        }
    }

    #[test]
    fn what_is_another_folder_is_not_found() {
        for (place, text) in [
            // Linux tells the case apart.
            ("/home/ana", "/home/Ana e /HOME/ana"),
            (
                r"\\?\C:\Users\Ana",
                r"C:\Users\Bia, C:Users\Ana, D:\Users\Ana",
            ),
            // One bar is not a network folder.
            (r"\\nas\dados", r"/nas/dados e x\nas\dados"),
            (r"C:\Users\İx", r"C:\Users\ix"),
        ] {
            assert!(found(text, place).is_empty(), "{place} in {text}");
        }
    }

    #[test]
    fn the_longest_claims_first_and_the_user_is_a_word_as_written() {
        let needles = [
            (LeakKind::User, "ana".to_owned()),
            (LeakKind::Home, r"C:\Users\ana".to_owned()),
            (LeakKind::Repository, r"C:\Users\ana\acme".to_owned()),
        ];
        let text = r"c:/users/ANA/acme, ana, Ana, banana, C:\\users\\ana";
        let got: Vec<_> = find(text, &needles)
            .iter()
            .map(|f| (f.kind, &text[f.start..f.end]))
            .collect();
        assert_eq!(
            got,
            [
                (LeakKind::Repository, "c:/users/ANA/acme"),
                (LeakKind::User, "ana"),
                (LeakKind::Home, r"C:\\users\\ana"),
            ]
        );
    }
}
