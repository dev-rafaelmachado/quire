//! The text of each acceptance criterion of a `spec.md`, for "Copiar contexto" (SKI-44) and for
//! the difference summary by requirement (SKI-55).
//!
//! Which ids exist and on which line comes from [`refs::extract`] and [`refs::definitions`], the
//! one definition rule of the app (A2): a `<!-- ID -->` comment outside code. This module only
//! says which lines belong to that id:
//!
//! - a heading or a table row with an id is a criterion by itself;
//! - otherwise it is the whole list item or paragraph around the id, with its continuation lines
//!   and the nested items that have no id of their own;
//! - inside one item or paragraph, a later line with another id starts another criterion.
//!
//! Every other non-blank line is outside the criteria, so nothing of the file goes unseen.

use std::collections::BTreeMap;
use std::ops::Range;

use crate::parse::Fence;
use crate::preset::Preset;
use crate::refs::{self, FileRole, RefKind};

/// A criterion: the lines around one definition (or several on the same line).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Criterion {
    /// Line of the definition, 1-based: where the app jumps to.
    pub line: usize,
    /// Every line of the criterion, 1-based, in order.
    pub lines: Vec<usize>,
    /// The text to show: one line, without the list marker and the comments.
    pub text: String,
    /// The text to compare: one line, without the list marker and the ids it defines.
    pub normalized: String,
}

/// `spec.md` split into criteria and the rest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Criteria {
    /// Each id with its criteria, one per definition line: more than one is a repeated id.
    pub by_id: BTreeMap<String, Vec<Criterion>>,
    /// Ids in the order of the file, without repeats.
    pub order: Vec<String>,
    /// The non-blank lines that belong to no criterion, one space between words.
    pub outside: Vec<String>,
}

/// `s` with every run of white space as one space: what the comparison ignores (DIF-02).
pub(crate) fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Columns of white space at the start of `line`; a tab goes to the next multiple of four.
fn indent(line: &str) -> usize {
    let mut n = 0;
    for c in line.chars() {
        match c {
            ' ' => n += 1,
            '\t' => n = (n / 4 + 1) * 4,
            _ => break,
        }
    }
    n
}

/// Bytes of the list marker at the start of `t` (already trimmed), with its spaces.
fn marker(t: &str) -> Option<usize> {
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    let rest = match digits {
        0 => t.strip_prefix(['-', '*', '+']),
        1..=9 => t[digits..].strip_prefix(['.', ')']),
        _ => None,
    }?;
    (rest.is_empty() || rest.starts_with([' ', '\t'])).then(|| t.len() - rest.trim_start().len())
}

fn is_heading(t: &str) -> bool {
    let n = t.bytes().take_while(|b| *b == b'#').count();
    (1..=6).contains(&n) && (t.len() == n || t[n..].starts_with([' ', '\t']))
}

fn is_rule(t: &str) -> bool {
    let mut marks = t.chars().filter(|c| !c.is_whitespace());
    let Some(first) = marks.next().filter(|c| matches!(c, '-' | '*' | '_')) else {
        return false;
    };
    let mut n = 1;
    for c in marks {
        if c != first {
            return false;
        }
        n += 1;
    }
    n >= 3
}

/// A run of lines that go together: an item, a paragraph, a heading, a table row.
#[derive(Default)]
struct Unit {
    parent: Option<usize>,
    lines: Vec<usize>,
    /// The line of this unit that defines ids, when there is one.
    defined_at: Option<usize>,
}

/// Groups the lines of a file into [`Unit`]s.
#[derive(Default)]
struct Grouping {
    units: Vec<Unit>,
    /// Open list items, outermost first: indentation and unit.
    items: Vec<(usize, usize)>,
    /// The unit a line right after the previous one continues.
    current: Option<usize>,
}

impl Grouping {
    fn open(&mut self, line: usize, parent: Option<usize>, defines: bool) -> usize {
        self.units.push(Unit {
            parent,
            lines: vec![line],
            defined_at: defines.then_some(line),
        });
        self.units.len() - 1
    }

    /// The innermost open item that contains a block at `indent`.
    fn item_at(&mut self, indent: usize) -> Option<usize> {
        self.items.retain(|(i, _)| *i < indent);
        self.items.last().map(|(_, u)| *u)
    }

    /// Adds `line` to `unit`, or to a new one next to it when both define ids.
    fn append(&mut self, unit: usize, line: usize, defines: bool) -> usize {
        if defines && self.units[unit].defined_at.is_some() {
            let parent = self.units[unit].parent;
            let new = self.open(line, parent, true);
            for (_, u) in &mut self.items {
                if *u == unit {
                    *u = new;
                }
            }
            return new;
        }
        let u = &mut self.units[unit];
        u.lines.push(line);
        if defines {
            u.defined_at = Some(line);
        }
        unit
    }

    /// The unit with ids that `unit` is part of: itself or the closest item around it.
    fn owner(&self, unit: usize) -> Option<usize> {
        let mut at = Some(unit);
        while let Some(u) = at {
            if self.units[u].defined_at.is_some() {
                return Some(u);
            }
            at = self.units[u].parent;
        }
        None
    }
}

/// Reads the criteria of `text` (a `spec.md`) with the ids of `preset`. `None` when the preset
/// has no requirement ids: there is nothing to look for, which is not the same as finding none.
pub fn read(text: &str, preset: &Preset) -> Option<Criteria> {
    let grammar = preset.references();
    grammar.requirement?;
    let occurrences = refs::extract(text, FileRole::Spec, &grammar);
    let definitions = refs::definitions(&occurrences, RefKind::Requirement);
    let mut ids_at: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    for o in &occurrences {
        if o.kind == RefKind::Requirement && o.role == refs::Role::Definition {
            ids_at.entry(o.line).or_default().push(&o.key);
            if !order.contains(&o.key) {
                order.push(o.key.clone());
            }
        }
    }

    let lines: Vec<&str> = text.lines().collect();
    // Comments of each line, read in the same order as `refs::extract`.
    let mut comments: Vec<Vec<Range<usize>>> = vec![Vec::new(); lines.len()];
    let mut g = Grouping::default();
    let mut fence = Fence::default();
    let mut in_comment = false;
    for (i, line) in lines.iter().enumerate() {
        let n = i + 1;
        let t = line.trim();
        let column = indent(line);
        if !in_comment && fence.step(line) {
            g.current = None;
            // Inside a fence the indentation belongs to the code, not to the list.
            let parent = g.items.last().filter(|(i, _)| *i < column).map(|x| x.1);
            g.open(n, parent, false);
            continue;
        }
        let inside_comment = in_comment;
        comments[i] = refs::comments_and_code(line, &mut in_comment)
            .0
            .into_iter()
            .map(|(a, b)| a..b)
            .collect();
        if t.is_empty() {
            g.current = None;
            continue;
        }
        let defines = ids_at.contains_key(&n);
        if inside_comment && let Some(u) = g.current {
            g.current = Some(g.append(u, n, defines));
        } else if is_heading(t) {
            g.items.clear();
            g.current = None;
            g.open(n, None, defines);
        } else if t.starts_with('|') || is_rule(t) {
            g.current = None;
            let parent = g.item_at(column);
            g.open(n, parent, defines);
        } else if marker(t).is_some() {
            let parent = g.item_at(column);
            let u = g.open(n, parent, defines);
            g.items.push((column, u));
            g.current = Some(u);
        } else if let Some(u) = g.current {
            g.current = Some(g.append(u, n, defines));
        } else {
            let u = match g.item_at(column) {
                Some(u) => g.append(u, n, defines),
                None => g.open(n, None, defines),
            };
            g.current = Some(u);
        }
    }

    let mut owned: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut outside: Vec<usize> = Vec::new();
    for (u, unit) in g.units.iter().enumerate() {
        match g.owner(u) {
            Some(o) => owned.entry(o).or_default().extend(&unit.lines),
            None => outside.extend(&unit.lines),
        }
    }
    outside.sort_unstable();

    let mut by_line: BTreeMap<usize, Criterion> = BTreeMap::new();
    for (u, mut own) in owned {
        let Some(at) = g.units[u].defined_at else {
            continue;
        };
        own.sort_unstable();
        let ids = ids_at.get(&at).map(Vec::as_slice).unwrap_or_default();
        let part = |keep: &dyn Fn(&str) -> String| {
            let mut out = String::new();
            for (k, n) in own.iter().enumerate() {
                let line = lines[n - 1];
                let mut from = line.len() - line.trim_start().len();
                if k == 0 {
                    from += marker(&line[from..]).unwrap_or(0);
                }
                for c in &comments[n - 1] {
                    if c.end <= from {
                        continue;
                    }
                    out.push_str(&line[from..c.start.max(from)]);
                    out.push_str(&keep(&line[c.start.max(from)..c.end]));
                    from = c.end;
                }
                out.push_str(&line[from..]);
                out.push(' ');
            }
            squeeze(&out)
        };
        by_line.insert(
            at,
            Criterion {
                line: at,
                text: part(&|_| " ".to_owned()),
                normalized: part(&|comment| without_ids(comment, ids)),
                lines: own,
            },
        );
    }
    let by_id = definitions
        .into_iter()
        .map(|(id, at)| {
            let found = at.iter().filter_map(|l| by_line.get(l).cloned()).collect();
            (id, found)
        })
        .collect();
    Some(Criteria {
        by_id,
        order,
        outside: outside
            .into_iter()
            .map(|n| squeeze(lines[n - 1]))
            .filter(|l| !l.is_empty())
            .collect(),
    })
}

/// A comment without the ids it defines; nothing when only ids were in it.
fn without_ids(comment: &str, ids: &[&str]) -> String {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '-' || c == '_');
    let mut rest = String::new();
    let mut at = 0;
    while let Some(c) = comment[at..].chars().next() {
        // Whole ids only: `TOK-01` is not the start of `TOK-010`.
        let id = ids.iter().find(|id| {
            comment[at..].starts_with(**id)
                && !word(rest.chars().next_back())
                && !word(comment[at + id.len()..].chars().next())
        });
        if let Some(id) = id {
            at += id.len();
        } else {
            rest.push(c);
            at += c.len_utf8();
        }
    }
    let bare = rest.trim_start_matches("<!--").trim_end_matches("-->");
    if bare.chars().all(|c| c.is_whitespace() || ",;".contains(c)) {
        String::new()
    } else {
        rest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crit(text: &str) -> Criteria {
        read(text, &Preset::sdd()).unwrap()
    }

    fn text<'a>(c: &'a Criteria, id: &str) -> &'a str {
        &c.by_id[id][0].text
    }

    #[test]
    fn each_shape_of_a_criterion() {
        let md = "\
# Título

1. QUANDO a ENTÃO b. <!-- TOK-01 -->
2. QUANDO um texto longo
   que segue aqui <!-- TOK-02 -->
   e termina aqui.
   - subitem sem id
   - subitem com id <!-- TOK-03 -->

   Parágrafo do item 2.
3. sem id

| AUT-01 | coluna <!-- AUT-01 --> |
| AUT-02 | outra <!-- AUT-02 --> |

### Regra de título <!-- TIT-01 -->
Corpo do título.

Parágrafo com id <!-- PAR-01 -->
outra linha com id <!-- PAR-02 -->
";
        for md in [md.to_owned(), md.replace('\n', "\r\n")] {
            let c = crit(&md);
            assert_eq!(text(&c, "TOK-01"), "QUANDO a ENTÃO b.");
            assert_eq!(
                text(&c, "TOK-02"),
                "QUANDO um texto longo que segue aqui e termina aqui. - subitem sem id Parágrafo do item 2."
            );
            assert_eq!(c.by_id["TOK-02"][0].line, 5);
            assert_eq!(text(&c, "TOK-03"), "subitem com id");
            assert_eq!(text(&c, "AUT-01"), "| AUT-01 | coluna |");
            assert_eq!(text(&c, "AUT-02"), "| AUT-02 | outra |");
            assert_eq!(text(&c, "TIT-01"), "### Regra de título");
            assert_eq!(text(&c, "PAR-01"), "Parágrafo com id");
            assert_eq!(text(&c, "PAR-02"), "outra linha com id");
            assert_eq!(c.outside, ["# Título", "3. sem id", "Corpo do título."]);
            assert_eq!(c.order[0], "TOK-01");
        }
    }

    #[test]
    fn code_defines_nothing_and_is_not_lost() {
        let c = crit("```\n1. a <!-- TOK-01 -->\n```\n\n`<!-- TOK-02 -->`\n");
        assert!(c.by_id.is_empty());
        assert_eq!(c.outside.len(), 4);
        // A fence inside an item is part of the item.
        let c = crit("1. a <!-- TOK-01 -->\n   ```\n   x = 1\n   ```\n2. b\n");
        assert_eq!(text(&c, "TOK-01"), "a ``` x = 1 ```");
        assert_eq!(c.outside, ["2. b"]);
    }

    #[test]
    fn comments_and_ids_in_the_compared_text() {
        let one = |md: &str, id: &str| crit(md).by_id[id][0].normalized.clone();
        // Another id on the same line does not change this criterion.
        assert_eq!(
            one("1. a <!-- TOK-01 --> <!-- TOK-02 -->", "TOK-01"),
            one("7. a   <!-- TOK-01, TOK-02 -->", "TOK-01"),
        );
        assert_eq!(
            one("1. a <!-- TOK-01 TOK-010 -->", "TOK-01"),
            "a <!-- TOK-010 -->"
        );
        // A note in the comment does.
        assert_ne!(
            one("1. a <!-- TOK-01 nota -->", "TOK-01"),
            one("1. a <!-- TOK-01 -->", "TOK-01"),
        );
        // A comment over several lines.
        let c = crit("1. a\n<!--\nTOK-01\n-->\n\n2. b\n");
        assert_eq!(text(&c, "TOK-01"), "a");
        assert_eq!(c.outside, ["2. b"]);
    }

    #[test]
    fn repeated_and_absent_ids() {
        let c = crit("1. a <!-- TOK-01 -->\n2. b <!-- TOK-01 -->\n");
        let lines: Vec<usize> = c.by_id["TOK-01"].iter().map(|c| c.line).collect();
        assert_eq!(lines, [1, 2]);
        assert_eq!(c.order, ["TOK-01"]);
        assert!(crit("sem ids").by_id.is_empty());
        assert!(read("1. a <!-- TOK-01 -->", &Preset::generic()).is_none());
    }
}
