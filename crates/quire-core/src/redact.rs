//! Hides what must not leave with a copied text (SKI-44, requirement of Cipher): secrets that
//! can be recognized, absolute paths that came from the source and addresses of git remotes.
//!
//! It runs on the final text, so titles, free text and references go through the same filter.
//! [`crate::inspect`] knows the paths of this machine; a spec may also bring paths of another
//! machine, which only their shape gives away. The result says how many of each kind were
//! hidden, never their value.
//!
//! When in doubt it hides. Names of folders have spaces, so a path without quotes goes to the end
//! of the line, or to a character that cannot be in it (see [`path_end`]), and takes the words
//! after it along. A folder of this machine is found in any equivalent form ([`inspect::find`]).
//!
//! What it cannot know:
//! - a secret without a known shape or name next to it;
//! - the other names of a folder: a short one (`C:\PROGRA~1`) is hidden by its shape, but not
//!   recognized as the folder it stands for;
//! - that a line goes on with a path broken in the line before;
//! - a path of another machine that reads as something else: inside the address of a site, with
//!   each `/` escaped (`\/home\/x`), or `**/x/y`, a glob unless `x` is a usual top folder;
//! - a `'` that closes nothing: in `'C:\a\The Boss' Files`, never closed, ` Files` stays;
//! - a name of Linux with a tab, `<`, `>`, `|`, `"` or a backtick, which the system allows: what
//!   follows that character may stay.

use std::collections::BTreeSet;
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

/// Whether `name` is one of them. Windows, with its `\`, writes it in any case.
fn is_root(name: &str, windows: bool) -> bool {
    ROOTS
        .iter()
        .any(|r| *r == name || (windows && r.eq_ignore_ascii_case(name)))
}

/// Whether the text before and after a lone `/` says it is a route, not a file: an HTTP method
/// right before it, or the usual start of an API.
fn is_route(before: &str, path: &str) -> bool {
    // A route has no spaces: it is the word.
    let path = path
        .split(|c: char| c.is_whitespace() || "\"'`<>|".contains(c))
        .next()
        .unwrap_or("")
        .trim_end_matches(PUNCTUATION);
    let first = path.trim_start_matches('/').split('/').next().unwrap_or("");
    if is_root(first, false) {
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
        is_root(first, mark.starts_with('\\'))
    };
    // `\\nas\x`, not the `\\n\\n` of an escaped text.
    let share = || {
        mark.len() == 2
            && rest
                .trim_start_matches(['/', '\\'])
                .split_once(['/', '\\'])
                .is_some_and(|(host, _)| {
                    host == "?" || (host.len() > 1 && !host.contains(char::is_whitespace))
                })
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
                !"*_-)]".contains(prev) || rooted() || share()
            }
        }
        _ => !(prev.is_alphanumeric()),
    }
}

/// What may follow a path without being part of it.
const PUNCTUATION: [char; 11] = ['.', ',', ';', ':', ')', ']', '*', '_', '!', '?', '\''];

/// Where the path that starts at `start` ends, looking from `from` on. Hiding too much is the safe
/// mistake, so only these are an end:
/// - the closing quote, when it starts right after one;
/// - the end of the line, a tab, `<`, `>`, `|`, a `"` or a backtick, which names do not have.
///
/// A space, a comma or a parenthesis are: `C:\Program Files (x86)\a, b`. The punctuation and the
/// spaces before the end stay in the text.
fn path_end(line: &str, start: usize, from: usize) -> usize {
    let quote = line[..start].chars().next_back();
    if quote == Some('\'')
        && let Some(close) = closing_apostrophe(line, from)
    {
        return close;
    }
    let bar = |c: Option<char>| matches!(c, Some('/' | '\\'));
    let end = line[from..]
        .char_indices()
        .map(|(i, c)| (from + i, c))
        .find(|&(i, c)| {
            let before = || line[..i].chars().next_back();
            let after = || line[i + c.len_utf8()..].chars().next();
            match c {
                '\t' | '\r' | '\n' | '|' => true,
                // `C:\Users\<name>\x` goes on.
                '<' => !bar(before()),
                '>' => !bar(after()),
                // So does a quote in the middle of a word: `"C:\Program Files"\x`.
                '"' | '`' => {
                    before().is_none_or(char::is_whitespace)
                        || !after().is_some_and(|c| c.is_alphanumeric() || "_/\\".contains(c))
                }
                _ => false,
            }
        });
    if let Some((i, c)) = end
        && quote == Some(c)
        && matches!(c, '"' | '`')
    {
        return i;
    }
    let path = &line[start..end.map_or(line.len(), |(i, _)| i)];
    let kept = path.trim_end_matches(|c: char| c.is_whitespace() || PUNCTUATION.contains(&c));
    (start + kept.len()).max(from)
}

/// The `'` that closes a path, or `None` when none can be trusted: a name may have one
/// (`O'Brien`, `The Boss' Files`, `Rock 'n' Roll`).
fn closing_apostrophe(line: &str, from: usize) -> Option<usize> {
    let around = |i: usize| (line[..i].chars().next_back(), line[i + 1..].chars().next());
    let is_word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let opens = |i: usize| {
        let (before, after) = around(i);
        before.is_none_or(|c| c.is_whitespace() || "([{<=:,;|\"`".contains(c))
            && after.is_some_and(|c| c.is_alphanumeric() || "/\\~$%@_-{[(<".contains(c))
    };
    // How many opened inside the name are still to close.
    let mut inner = 0;
    let mut quotes = line[from..]
        .match_indices('\'')
        .map(|(i, _)| from + i)
        .filter(|&i| !matches!(around(i), (a, b) if is_word(a) && is_word(b)))
        .peekable();
    while let Some(i) = quotes.next() {
        let rest = &line[i + 1..];
        let closes = match rest.chars().next() {
            None => return Some(i),
            Some('.') => !is_word(rest[1..].chars().next()),
            Some(c) => c.is_whitespace() || ",;:!?)]}>|*\"`".contains(c),
        };
        if !closes {
            inner += usize::from(opens(i));
            continue;
        }
        if inner > 0 {
            inner -= 1;
            continue;
        }
        // The next one has to open something else, or this one is inside the name.
        let next = quotes.peek().copied();
        // And a bar a few words later may be the rest of the path.
        let between = &line[i + 1..next.unwrap_or(line.len())];
        if next.is_none_or(opens) && !(between.starts_with(' ') && between.contains(['/', '\\'])) {
            return Some(i);
        }
    }
    None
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
        // Both in order and apart, so one search tells.
        let inside = |urls: &[Range<usize>], at: usize| {
            let next = urls.partition_point(|u| u.end <= at);
            urls.get(next).is_some_and(|u| u.contains(&at))
        };
        // Addresses: a remote goes whole; another one stays, and nothing in it is a path.
        let mut urls: Vec<Range<usize>> = Vec::new();
        for c in p.url.captures_iter(line) {
            let (Some(m), Some(scheme)) = (c.get(0), c.name("scheme")) else {
                continue;
            };
            let scheme = scheme.as_str().to_lowercase();
            // `C://Users` is a drive.
            if scheme.len() == 1 {
                continue;
            }
            if matches!(
                scheme.as_str(),
                "file" | "vscode" | "vscode-insiders" | "cursor" | "idea" | "zed" | "jetbrains"
            ) {
                let from = m.start() + scheme.len() + "://".len();
                add(
                    m.start()..path_end(line, m.start(), from),
                    HiddenKind::LocalPath,
                );
            } else if is_remote(&scheme, m.as_str()) {
                let kept = m.as_str().trim_end_matches([')', ']', '.', ',', ';', '*']);
                add(m.start()..m.start() + kept.len(), HiddenKind::RemoteUrl);
            }
            urls.push(m.range());
        }
        for m in p.scp.find_iter(line) {
            if !inside(&urls, m.start()) {
                add(m.range(), HiddenKind::RemoteUrl);
            }
        }
        let mut at = 0;
        while let Some(m) = p.path.find_at(line, at) {
            let lone = matches!(m.as_str(), "/" | "//" | "\\" | "\\\\");
            // `\\\\nas\\x`, as JSON writes it: a run of the same bar is one mark.
            let mark_end = if lone {
                let rest = &line[m.start()..];
                let bar = rest.chars().next().unwrap_or_default();
                line.len() - rest.trim_start_matches(bar).len()
            } else {
                m.end()
            };
            // Every mark starts with one ASCII byte: a refused one may hide another (`em:/x`),
            // but not in the middle of a run.
            at = if lone { mark_end } else { m.start() + 1 };
            if inside(&urls, m.start()) {
                continue;
            }
            let rest = &line[mark_end..];
            // A lone bar between words, or the end of one, names no file.
            let named = rest.starts_with(|c: char| c.is_alphanumeric() || "._-@$%{?".contains(c));
            // `\(`, `\*`, `\n`: an escape, unless it goes on as a path.
            let escape = mark_end == m.start() + 1
                && m.as_str() == "\\"
                && !rest
                    .split_once('\\')
                    .is_some_and(|(first, _)| is_root(first, true));
            if (lone && !named) || escape || !starts_path(line, m.start(), m.as_str()) {
                continue;
            }
            if m.as_str() == "/" && is_route(&line[..m.start()], &line[m.start()..]) {
                continue;
            }
            // `%TEMP%` and nothing glued to it is whole.
            let whole = m.as_str().ends_with('%')
                && !rest
                    .trim_start_matches('.')
                    .starts_with(|c: char| c.is_alphanumeric() || "_-%$".contains(c));
            let end = if whole {
                mark_end
            } else {
                path_end(line, m.start(), mark_end)
            };
            add(m.start()..end, HiddenKind::LocalPath);
            at = end.max(mark_end);
        }
        base += full.len();
    }
    let places = inspect::find(text, known.places)
        .into_iter()
        .filter(|f| f.kind != LeakKind::User)
        .map(|f| f.start..f.end)
        .collect();
    add_paths(text, places, &mut out);
    let external: BTreeSet<&String> = known.external.iter().filter(|k| !k.is_empty()).collect();
    let mut external: Vec<Range<usize>> = external
        .into_iter()
        .flat_map(|key| inspect::find_path(text, key))
        .collect();
    external.sort_by_key(|r| r.start);
    add_paths(text, external, &mut out);
    out
}

/// Adds the paths that start with what was `found`, in order. One inside a path of `out` is
/// already hidden, up to an end that knew where the whole path starts (`'\\?\C:\x'`).
fn add_paths(text: &str, found: Vec<Range<usize>>, out: &mut Vec<(Range<usize>, HiddenKind)>) {
    if found.is_empty() {
        return;
    }
    let mut paths: Vec<Range<usize>> = out
        .iter()
        .filter(|(_, kind)| *kind == HiddenKind::LocalPath)
        .map(|(r, _)| r.clone())
        .collect();
    paths.sort_by_key(|r| r.start);
    let mut paths = paths.into_iter().peekable();
    let (mut hidden_to, mut line) = (0, 0..0);
    for f in found {
        while let Some(r) = paths.next_if(|r| r.start <= f.start) {
            hidden_to = hidden_to.max(r.end);
        }
        if f.end <= hidden_to {
            continue;
        }
        if f.end > line.end || line.is_empty() {
            line.start = text[..f.start].rfind('\n').map_or(0, |n| n + 1);
            line.end = text[f.end..].find('\n').map_or(text.len(), |n| f.end + n);
        }
        let at = line.start;
        let end = at + path_end(&text[line.clone()], f.start - at, f.end - at);
        out.push((f.start..end, HiddenKind::LocalPath));
        hidden_to = end;
    }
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
            ("ver /home/bia/x/y.rs:12 ok", "ver [P]"),
            ("(/home/bia/x).", "([P])."),
            ("`/home/bia/Meus Docs/nota final.md` ok", "`[P]` ok"),
            ("\"/home/bia/Meus Docs/a b.md\"", "\"[P]\""),
            ("/home/bia/Meus Docs/a.md", "[P]"),
            ("**/home/bia/x**", "**[P]**"),
            ("X=/opt/acme/bin", "X=[P]"),
            ("em:/srv/acme", "em:[P]"),
            ("cc -I/usr/include x", "cc -I[P]"),
            ("~/acme/x", "[P]"),
            ("~bia/acme", "[P]"),
            ("$HOME/acme e ${HOME}/b", "[P]"),
            ("(`$HOME/acme` e `${HOME}/b c`)", "(`[P]` e `[P]`)"),
            (r"%USERPROFILE%\acme", "[P]"),
            (r"C:\Users\Bia Maria\Docs\x.md fim", "[P]"),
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
            "a /dados/Ana Lima/x/y.md b ana\nb ana\n[p](../../fora/plano.md) e x\n`..\\..\\fora\\plano.md` e ana",
            known,
            mark,
        );
        assert_eq!(out, "a [P]\nb ana\n[p]([P]\n`[P]` e ana");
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
                    assert_eq!(out, "ver [P]", "{path}{tail}");
                    let (out, _) = redact(&format!("ver `{path}{tail}` aqui"), known, mark);
                    assert_eq!(out, "ver `[P]` aqui", "{path}{tail}");
                }
            }
        }
    }

    /// Finding of Cipher (v0.4.2): a known folder written in another case, without quotes and
    /// with several spaces, left part of its name in the text.
    #[test]
    fn a_known_windows_folder_in_another_case_leaves_no_piece() {
        let places: Vec<_> = inspect::forms(std::path::Path::new(
            r"\\?\C:\Users\Ana Maria de Souza Lima\Cliente Novo Sul Alfa",
        ))
        .into_iter()
        .map(|f| (LeakKind::Repository, f))
        .collect();
        let known = Known {
            places: &places,
            external: &[],
        };
        for text in [
            r"ver c:\users\ana maria de souza lima\cliente novo sul alfa",
            r"ver C:/USERS/Ana Maria de Souza Lima\CLIENTE NOVO SUL ALFA\Plano Geral Dois.md",
            r"ver c:\\users\\ana maria de souza lima\\cliente novo sul alfa",
        ] {
            assert_eq!(redact(text, known, mark).0, "ver [P]", "{text}");
        }
    }

    /// Places as the app gives them, for a Windows folder, a network one, WSL and Linux.
    fn places_of(roots: &[&str]) -> Vec<(LeakKind, String)> {
        roots
            .iter()
            .flat_map(|r| inspect::forms(std::path::Path::new(r)))
            .map(|f| (LeakKind::Repository, f))
            .collect()
    }

    #[test]
    fn a_path_goes_to_an_end_that_is_certain() {
        let places = places_of(&[
            r"\\?\C:\Users\Ana Lima\Cliente Sul Alfa",
            r"\\?\UNC\nas\Dados Gerais\Cliente Sul",
            r"\\wsl.localhost\Ubuntu 24\home\ana\Cliente Sul",
            "/dados/Ana Lima/Cliente Sul",
            r"\\?\D:\Straße Ünï\İzmir Ação",
        ]);
        let external = vec!["../../../Ana".to_owned()];
        let known = Known {
            places: &places,
            external: &external,
        };
        for (text, want) in [
            // Case, separators, spaces in the middle and in the last name.
            (r"c:\users\ana lima\cliente sul alfa", "[P]"),
            (
                r"C:/Users\ANA LIMA/cliente sul alfa\Plano Geral Dois",
                "[P]",
            ),
            (r"ver C:\Users\Ana Lima\Cliente Sul Alfa ontem", "ver [P]"),
            (
                r"C:\Users\Outra Pessoa Aqui Mesmo\Nome De Pasta Longo",
                "[P]",
            ),
            (r"C:/Outra Pasta/Nome De Pasta Longo", "[P]"),
            ("C://Outra Pasta/Nome De Pasta Longo", "[P]"),
            ("/outra/Pasta De Nome Bem Longo Mesmo", "[P]"),
            ("/dados/Ana Lima/Cliente Sul/Plano Geral Dois", "[P]"),
            ("/dados//Ana Lima/Cliente Sul", "[P]"),
            (r"\/dados\/Ana Lima\/Cliente Sul\/x", "[P]"),
            // JSON.
            (
                r#"{"p":"c:\\Users\\ana lima\\Cliente Sul Alfa\\a b","q":1}"#,
                r#"{"p":"[P]","q":1}"#,
            ),
            (
                r#"{"p":"\\\\outro\\Pasta Geral\\a b","q":1}"#,
                r#"{"p":"[P]","q":1}"#,
            ),
            (
                r#"{"p":"\\\\NAS\\dados gerais\\cliente sul"}"#,
                r#"{"p":"[P]"}"#,
            ),
            // Network folders and WSL.
            (r"\\NAS\dados gerais\CLIENTE SUL\a b c", "[P]"),
            (r"//nas\Dados Gerais/Cliente Sul", "[P]"),
            (r"\\?\unc\NAS\Dados Gerais\Cliente Sul fim", "[P]"),
            (r"\\WSL.LOCALHOST\ubuntu 24\home\ana\cliente sul", "[P]"),
            (r"\\wsl.localhost\Outra Distro\home\x y\z w", "[P]"),
            (r"\\?\C:\Outra Pasta\Nome Bem Longo", "[P]"),
            (r"\users\Ana Lima\Cliente Sul", "[P]"),
            // Letters that change size in another case, before and inside.
            (r"İẞŉß d:\STRASSE x", "İẞŉß [P]"),
            (r"İẞŉß d:\STRAẞE ÜNÏ\İZMIR AÇÃO\ŉ ß", "İẞŉß [P]"),
            (r"ŉ `d:\straße ünï\İzmir ação` ŉİ", "ŉ `[P]` ŉİ"),
            // Quotes.
            (r"em 'c:\users\Ana Lima\x y' ok", "em '[P]' ok"),
            (r#"em "c:\users\Ana Lima\x y" ok"#, r#"em "[P]" ok"#),
            (r"em `c:\users\Ana Lima\x y` ok", "em `[P]` ok"),
            (r"r'C:\a b\c d', 'C:\e f', 'x'", "r'[P]', '[P]', 'x'"),
            (r"'\\?\C:\Users\Ana Lima\Cliente Sul Alfa' ok", "'[P]' ok"),
            (
                "'file:///C:/Users/Ana Lima/Cliente Sul Alfa' ok",
                "'[P]' ok",
            ),
            // Quotes that mislead.
            (r"'C:\Users\O'Brien Files\x'", "'[P]'"),
            (r"'C:\Users\O'Brien Files\x' ok", "'[P]' ok"),
            (r"'C:\Users\O'Brien Files\x", "'[P]"),
            (r"C:\Users\O'Brien Files\x y", "[P]"),
            (r"'C:\Users\The Boss' Files (x86)', ok", "'[P]', ok"),
            (r"'C:\Users\The Boss' Files\x' ok", "'[P]' ok"),
            (r"'C:\Users\The Boss' Files\x", "'[P]"),
            ("'/music/Rock 'n' Roll Geral/x y' ok", "'[P]' ok"),
            ("'/home/a b'/c d/e", "'[P]"),
            (r"`C:\Users\O`Brien Files\x` ok", "`[P]` ok"),
            (r"`C:\Users\Ana Lima\x y", "`[P]"),
            (r#""C:\Users\Ana Lima\x y"#, r#""[P]"#),
            (r#""C:\Program Files"\Nome Longo\x y"#, r#""[P]"#),
            ("água d'água /home/bia/Meus Docs", "água d'água [P]"),
            // Markdown, HTML and tables.
            (r"[x](C:\a b\c)", "[x]([P])"),
            (r"[x](C:\a b (x86)\c d) ok", "[x]([P]"),
            (r"[x](<C:\a b\c d>) ok", "[x](<[P]>) ok"),
            (r"| C:\a b\c d | ok |", "| [P] | ok |"),
            ("<p>/home/bia/Meus Docs</p> ok", "<p>[P]</p> ok"),
            (r"C:\Users\<nome>\Cliente Sul\x y", "[P]"),
            ("/home/<nome>/Cliente Sul", "[P]"),
            (r"**\\outro\Pasta Geral\a b** ok", "**[P]"),
            (r"**fim**\\n\\nsegue", r"**fim**\\n\\nsegue"),
            // Other marks.
            ("~/Meus Docs/Nome Bem Longo", "[P]"),
            (r"~\Meus Docs\Nome Bem Longo", "[P]"),
            (r"%UserProfile%\Meus Docs\Nome Bem Longo", "[P]"),
            (r"$env:USERPROFILE\Meus Docs\Nome Bem Longo", "[P]"),
            ("a pasta %TEMP% fica cheia", "a pasta [P] fica cheia"),
            ("file:///C:/Meus Docs/Nome Bem Longo", "[P]"),
            ("[x](vscode://file/c:/Meus Docs/Nome Longo)", "[x]([P])"),
            ("ver ../../../Ana Lima/Cliente Sul", "ver [P]"),
            (r"ver ..\..\../Ana Lima\Cliente Sul", "ver [P]"),
            // Where the end is certain, the rest stays.
            ("/home/bia/x y\tok", "[P]\tok"),
            ("/home/bia/x y.  \r\nok", "[P].  \r\nok"),
            ("/home/bia/x y\rok", "[P]\rok"),
            ("a\n/home/bia/x y\nb", "a\n[P]\nb"),
            (
                "GET /api/x e /v1/y e /home/bia/x",
                "GET /api/x e /v1/y e [P]",
            ),
            ("POST /v1/x, ver C:\\a b", "POST /v1/x, ver [P]"),
        ] {
            assert_eq!(redact(text, known, mark).0, want, "{text}");
        }
    }

    /// Every mix of root, names, separator, case and what is around: no name may stay. The names
    /// are in none of the words around, and a name with a quote is not put inside the same one
    /// when nothing tells it from the closing quote.
    #[test]
    fn no_name_of_a_path_stays_in_any_mix() {
        let names = [
            "Zeta Um",
            "O'Brix",
            "Boss' Kappa",
            "Rock 'n' Wolf",
            "Ação Ünix",
            "İxmir",
            "ẞtrax",
            "Corp (x86)",
            "Vila, Nova; Sete",
            "a.b-c_Delta",
            "Quux",
            "Tres Nomes Juntos Kilo",
        ];
        let pieces = |name: &str| -> Vec<String> {
            name.to_lowercase()
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| w.chars().count() > 2)
                .map(str::to_owned)
                .collect()
        };
        let roots = [
            (r"C:\", true),
            (r"\\?\C:\", true),
            (r"\\nas\", true),
            (r"\\?\UNC\nas\", true),
            (r"\\wsl.localhost\Ubuntu\", true),
            ("/dados/", false),
            ("/home/", false),
        ];
        let around = [
            ("", ""),
            ("ver ", ""),
            ("ver ", " e segue"),
            ("ver ", ", e segue."),
            ("(", ")"),
            ("[x](", ")"),
            ("[x](", ") e segue"),
            ("'", "'"),
            ("'", "' e segue"),
            ("em '", "', 'outro' e segue"),
            ("\"", "\""),
            ("\"", "\" e segue"),
            ("`", "` e segue"),
            ("{\"p\":\"", "\",\"q\":1}"),
            ("| ", " | outro |"),
            ("<b>", "</b> e segue"),
            ("**", "** e segue"),
            ("d'água e \"aspas\" ", ""),
            ("İẞŉ ", ""),
            ("'", ""),
            ("`", ""),
        ];
        let (mut next, mut tried) = (7_u32, 0);
        let mut pick = |n: usize| {
            next = next.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (next >> 16) as usize % n
        };
        for _ in 0..4_000 {
            let (root, windows) = roots[pick(roots.len())];
            let path: Vec<&str> = (0..=pick(3)).map(|_| names[pick(names.len())]).collect();
            let whole = format!("{root}{}", path.join(if windows { "\\" } else { "/" }));
            // The path as the text writes it.
            let (case, bars) = (pick(4), pick(5));
            let mut written = String::new();
            for c in whole.chars() {
                match c {
                    '\\' | '/' if bars == 1 && windows => written.push('/'),
                    '\\' | '/' if bars == 2 => written.extend([c, c]),
                    '\\' if bars == 3 && written.contains(char::is_alphabetic) => {
                        written.push(['/', '\\'][pick(2)]);
                    }
                    _ if !windows => written.push(c),
                    _ if case == 1 => written.extend(c.to_lowercase().take(1)),
                    _ if case == 2 && c.to_uppercase().count() == 1 => {
                        written.extend(c.to_uppercase());
                    }
                    _ if case == 3 && pick(2) == 0 => {
                        written.push(c.to_ascii_uppercase());
                    }
                    _ => written.push(c),
                }
            }
            let (before, mut after) = around[pick(around.len())];
            // The limit at the top of this file: that `'` reads as the closing one.
            if (before, after) == ("'", "") && path.last() == Some(&"Boss' Kappa") {
                after = "'";
            }
            let text = format!("{before}{written}{after}");
            // Known whole, up to one of its folders, or only by its shape.
            // (`**/dados` by its shape is a glob, so there it is always known.)
            let places = match pick(3) {
                0 if (before, root) != ("**", "/dados/") => vec![],
                1 => places_of(&[&whole]),
                _ => places_of(&[&format!("{root}{}", path[0])]),
            };
            let known = Known {
                places: &places,
                external: &[],
            };
            let (out, hidden) = redact(&text, known, mark);
            let low = out.to_lowercase();
            for piece in path.iter().flat_map(|n| pieces(n)) {
                assert!(!low.contains(&piece), "{piece}: {text} -> {out}");
            }
            assert_eq!(hidden.len(), 1, "{text} -> {out}");
            assert!(out.starts_with(before), "{text} -> {out}");
            tried += 1;
        }
        assert_eq!(tried, 4_000);
    }

    #[test]
    fn text_without_a_path_is_the_same_byte_by_byte() {
        let places = places_of(&[r"\\?\C:\Users\Ana Lima", "/dados/Ana Lima", r"\\nas\x y"]);
        let external = vec!["../../../../fora/x.md".to_owned()];
        let known = Known {
            places: &places,
            external: &external,
        };
        for text in [
            "QUANDO a Ana Lima abre c: ou C : ENTÃO segue\r\n\r\n  - d'água 'x' \"y\" `z`\t|\n",
            "src/Ana Lima/x.md, ../irmao/b c.md:12 e dados/Ana Lima",
            "GET /tokens/{id} e /api/x y, https://nas.example/x?p=/a/b c",
            "/DADOS e/ou Ana, 1/2, <b>İẞŉß</b> <br/> // fim \\ fim \\\\",
        ] {
            // `/DADOS` has the shape of a path, though not the case of the folder.
            let want = text.replace("/DADOS e/ou Ana, 1/2", "[P]");
            assert_eq!(redact(text, known, mark).0, want);
        }
        let (out, hidden) = redact("nada\r\naqui\r\n", known, mark);
        assert_eq!((out.as_str(), hidden.len()), ("nada\r\naqui\r\n", 0));
    }

    /// A quadratic step would not end on these.
    #[test]
    fn a_huge_line_ends() {
        let places = places_of(&[r"\\?\C:\Users\Ana Lima", "/dados/Ana Lima", r"\\nas\x y"]);
        let known = Known {
            places: &places,
            external: &[],
        };
        for piece in [
            "/",
            "\\",
            "\\/",
            "'",
            "\"",
            "C:",
            "c:\\",
            "a'b ",
            "'C:\\a' ",
            "`c:\\users\\ana lima` ",
            "https://a.example/b ",
            "/api/x ",
            "İ",
            " ' ",
            "%a% ",
        ] {
            let text = piece.repeat(200_000 / piece.len());
            let (out, _) = redact(&text, known, mark);
            assert!(!out.contains("lima"));
        }
    }
}
