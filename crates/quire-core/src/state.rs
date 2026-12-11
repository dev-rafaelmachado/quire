//! State and attention (docs/spec-format.md, "Estado e atenção"; STA-11..17).
//!
//! Three free-text sources become typed values here, with one vocabulary per preset that
//! `config.toml` can extend:
//!
//! - the note of a task (`(a1b2c3d) (aguardando revisão)`) becomes a [`NoteCategory`];
//! - the `Bloqueios` field of `## Onde parou` in `summary.md` becomes [`Blockers`];
//! - the first segment of the `**Status:**` header becomes a [`StatusTone`].
//!
//! Text is compared after [`fold`]: lower case, accents removed, whitespace collapsed. A phrase
//! matches as words contained in the text: each part starts and ends at a word boundary (an
//! optional plural `s` is allowed at the end), so `ci` never matches inside `decisao`. `…`
//! (or `...`) inside a phrase is any text of the same segment, without crossing `;`.
//! Whatever does not match stays visible as text; nothing here guesses.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::config::Config;
use crate::lint::LintWarning;
use crate::parse::HeaderField;
use crate::preset::Preset;

/// Category of a task note, in precedence order (the first one wins).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum NoteCategory {
    /// Explicit block: the agent stopped.
    Blocked,
    /// Waits for a person.
    Review,
    /// Waits for a machine (CI, build, release).
    Ci,
    /// Anything else, shown as text only.
    Other,
}

impl NoteCategory {
    /// The categories a phrase can be added to (`other` is what is left).
    pub const PHRASED: [Self; 3] = [Self::Blocked, Self::Review, Self::Ci];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Blocked => "blocked",
            Self::Review => "review",
            Self::Ci => "ci",
            Self::Other => "other",
        }
    }
}

/// Tone of the `**Status:**` chip, in precedence order (the first one wins).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum StatusTone {
    /// Stopped: blocked, `agente-parou`.
    Stopped,
    /// Waits for a person.
    Review,
    /// Done, approved, published.
    Done,
    /// In progress or paused.
    Active,
    /// No phrase of the vocabulary matched: neutral, labelled "not recognized".
    Unrecognized,
}

impl StatusTone {
    pub const PHRASED: [Self; 4] = [Self::Stopped, Self::Review, Self::Done, Self::Active];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stopped => "stopped",
            Self::Review => "review",
            Self::Done => "done",
            Self::Active => "active",
            Self::Unrecognized => "unrecognized",
        }
    }
}

/// The `Bloqueios` field of a spec (STA-14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Blockers {
    /// `nenhum`, empty, `-`…; text after the word and a punctuation mark is a remark.
    Clear { remark: Option<String> },
    /// Any other text: the blocker, as written.
    Blocked { text: String },
    /// No field, no `## Onde parou` or no `summary.md`: never read as "no blocker".
    Unknown,
}

/// Lower case, accents removed, every whitespace run (CRLF included) as one space, trimmed.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.extend(word.chars().map(fold_char));
    }
    out
}

/// One character, lower case and without accent. Always one character, so offsets in a folded
/// text match the characters of the original after whitespace is collapsed.
fn fold_char(c: char) -> char {
    let c = c.to_lowercase().next().unwrap_or(c);
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        c => c,
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric()
}

/// End of a word-bounded match of `part` in `text` at byte `at`, if there is one: the part
/// starts after a non-word character and ends before one, with an optional plural `s`.
fn bounded_at(text: &str, at: usize, part: &str) -> Option<usize> {
    if !text[at..].starts_with(part) {
        return None;
    }
    let first = part.chars().next()?;
    if is_word(first) && text[..at].chars().next_back().is_some_and(is_word) {
        return None;
    }
    let end = at + part.len();
    let last = part.chars().next_back()?;
    if !is_word(last) {
        return Some(end);
    }
    let after = |i: usize| text[i..].chars().next();
    match after(end) {
        None => Some(end),
        Some(c) if !is_word(c) => Some(end),
        Some('s') if after(end + 1).is_none_or(|c| !is_word(c)) => Some(end + 1),
        Some(_) => None,
    }
}

/// A phrase of the vocabulary, already folded, split on `…`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phrase(Vec<String>);

impl Phrase {
    /// `None` when nothing is left after folding.
    pub fn new(src: &str) -> Option<Self> {
        let folded = fold(&src.replace("...", "…"));
        let parts: Vec<String> = folded
            .split('…')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(str::to_owned)
            .collect();
        (!parts.is_empty()).then_some(Self(parts))
    }

    /// Whether every part appears, in order and word-bounded, in the folded `segment`.
    pub fn matches(&self, segment: &str) -> bool {
        let mut from = 0;
        for part in &self.0 {
            let found = segment[from..]
                .match_indices(part.as_str())
                .find_map(|(i, _)| bounded_at(segment, from + i, part));
            match found {
                Some(end) => from = end,
                None => return false,
            }
        }
        true
    }
}

/// Words after a "none" word that still read as "no blocker" (`nenhum para o código`).
const REMARK_WORDS: [&str; 7] = ["para", "no", "na", "nos", "nas", "for", "in"];

/// How the three sources are read for one project (STA-15, STA-16).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateVocabulary {
    note: Vec<(NoteCategory, Vec<Phrase>)>,
    status: Vec<(StatusTone, Vec<Phrase>)>,
    /// Folded words that mean "no blocker".
    none_words: Vec<String>,
}

fn phrases(list: &[&str]) -> Vec<Phrase> {
    list.iter().filter_map(|p| Phrase::new(p)).collect()
}

impl Default for StateVocabulary {
    fn default() -> Self {
        Self::standard()
    }
}

impl StateVocabulary {
    /// The convention approved in docs/spec-format.md (A1a), shared by the built-in presets.
    pub fn standard() -> Self {
        Self {
            note: vec![
                (
                    NoteCategory::Blocked,
                    phrases(&["bloqueado", "bloqueada", "impedido", "blocked"]),
                ),
                (
                    NoteCategory::Review,
                    phrases(&[
                        "aguardando … revisao",
                        "pendente … revisao",
                        "aguardando … aprovacao",
                        "aguardando … teste … manual",
                        "a mao",
                        "aguardando … autor",
                        "aguardando teste",
                        "awaiting … review",
                        "awaiting … approval",
                        "by hand",
                    ]),
                ),
                (
                    NoteCategory::Ci,
                    phrases(&[
                        "aguardando … ci",
                        "aguardando … pipeline",
                        "aguardando … build",
                        "aguardando … tag",
                        "aguardando … release",
                        "falta … ci",
                        "awaiting … ci",
                    ]),
                ),
            ],
            status: vec![
                (
                    StatusTone::Stopped,
                    phrases(&["bloqueado", "blocked", "agente-parou"]),
                ),
                (
                    StatusTone::Review,
                    phrases(&["revisao", "review", "aguardando teste", "agente-concluiu"]),
                ),
                (
                    StatusTone::Done,
                    phrases(&[
                        "concluido",
                        "concluida",
                        "aprovado",
                        "verificado",
                        "publicado",
                        "revisado pelo",
                        "done",
                        "verified",
                    ]),
                ),
                (
                    StatusTone::Active,
                    phrases(&[
                        "em andamento",
                        "em execucao",
                        "implementando",
                        "pausado",
                        "in progress",
                        "paused",
                    ]),
                ),
            ],
            none_words: [
                "nenhum",
                "nenhuma",
                "nada",
                "none",
                "sem bloqueio",
                "n/a",
                "-",
                "—",
            ]
            .map(str::to_owned)
            .to_vec(),
        }
    }

    /// Category of one segment of a note (no `;` inside).
    pub fn segment_category(&self, segment: &str) -> NoteCategory {
        let folded = fold(segment);
        self.note
            .iter()
            .find(|(_, list)| list.iter().any(|p| p.matches(&folded)))
            .map_or(NoteCategory::Other, |(c, _)| *c)
    }

    /// Category of a task from its notes: every `;` segment is classified and the one of
    /// highest precedence wins. `None` when the task has no note (STA-12).
    pub fn note_category(&self, notes: &[String]) -> Option<NoteCategory> {
        notes
            .iter()
            .flat_map(|n| n.split(';'))
            .filter(|s| !s.trim().is_empty())
            .map(|s| self.segment_category(s))
            .min()
    }

    /// Tone of a `**Status:**` value: only the segment before the first `·` counts (STA-16).
    pub fn status_tone(&self, status: &str) -> StatusTone {
        let first = fold(status.split('·').next().unwrap_or(""));
        self.status
            .iter()
            .find(|(_, list)| list.iter().any(|p| p.matches(&first)))
            .map_or(StatusTone::Unrecognized, |(t, _)| *t)
    }

    /// Tone of the first `Status` field of a header, `None` without one.
    pub fn status_of(&self, header: &[HeaderField]) -> Option<StatusTone> {
        header
            .iter()
            .find(|f| fold(&f.key) == "status")
            .map(|f| self.status_tone(&f.text))
    }

    /// `Bloqueios` of a `summary.md`; `None` (no file) is [`Blockers::Unknown`] (STA-14).
    pub fn blockers(&self, summary: Option<&str>) -> Blockers {
        match summary.and_then(blockers_field) {
            Some(value) => self.blockers_value(&value),
            None => Blockers::Unknown,
        }
    }

    /// Reading of the value of a `Bloqueios` field.
    pub fn blockers_value(&self, value: &str) -> Blockers {
        let original: Vec<char> = value
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .collect();
        let folded = fold(value);
        let bare = folded.trim_end_matches('.');
        if bare.is_empty() {
            return Blockers::Clear { remark: None };
        }
        for word in &self.none_words {
            let Some(end) = bounded_at(&folded, 0, word) else {
                continue;
            };
            let rest = &folded[end..];
            if rest.trim_end_matches('.').trim().is_empty() {
                return Blockers::Clear { remark: None };
            }
            let punct = rest.starts_with(['.', ';', ',', ':']);
            let next_word = rest
                .strip_prefix(' ')
                .map(|r| r.split(|c: char| !is_word(c)).next().unwrap_or(""));
            if punct || next_word.is_some_and(|w| REMARK_WORDS.contains(&w)) {
                let skip = folded[..end].chars().count();
                let remark: String = original[skip..].iter().collect();
                let remark = remark
                    .trim_start_matches(['.', ';', ',', ':', ' '])
                    .trim()
                    .to_owned();
                return Blockers::Clear {
                    remark: (!remark.is_empty()).then_some(remark),
                };
            }
        }
        Blockers::Blocked {
            text: value.trim().to_owned(),
        }
    }

    /// Adds the phrases of one `state` table of `config.toml`. A bad entry is a warning and
    /// leaves the others alone; a phrase moves to the category of the most specific table.
    fn extend(&mut self, scope: &str, table: &toml::Value, warnings: &mut Vec<LintWarning>) {
        let warn = |warnings: &mut Vec<LintWarning>,
                    scope: &str,
                    key: &str,
                    code: &str,
                    value: Option<String>| {
            warnings.push(LintWarning {
                scope: scope.to_owned(),
                key: key.to_owned(),
                code: code.to_owned(),
                value,
            });
        };
        let Some(table) = table.as_table() else {
            warn(warnings, scope, "state", "unknown_state_key", None);
            return;
        };
        for (section, value) in table {
            let inner = format!("{scope}.{section}");
            let known = ["note", "status", "blockers"].contains(&section.as_str());
            let (true, Some(entries)) = (known, value.as_table()) else {
                warn(warnings, scope, section, "unknown_state_key", None);
                continue;
            };
            for (key, list) in entries {
                let target = match section.as_str() {
                    "note" => NoteCategory::PHRASED
                        .into_iter()
                        .find(|c| c.as_str() == key)
                        .map(Target::Note),
                    "status" => StatusTone::PHRASED
                        .into_iter()
                        .find(|t| t.as_str() == key)
                        .map(Target::Status),
                    "blockers" if key == "none" => Some(Target::None),
                    _ => None,
                };
                let Some(target) = target else {
                    warn(warnings, &inner, key, "unknown_state_key", None);
                    continue;
                };
                let Some(items) = list.as_array() else {
                    warn(warnings, &inner, key, "invalid_phrase", None);
                    continue;
                };
                for item in items {
                    let text = item.as_str();
                    match (text.and_then(Phrase::new), text) {
                        (Some(phrase), Some(text)) => self.add(target, phrase, text),
                        _ => warn(
                            warnings,
                            &inner,
                            key,
                            "invalid_phrase",
                            text.map(str::to_owned),
                        ),
                    }
                }
            }
        }
    }

    fn add(&mut self, target: Target, phrase: Phrase, text: &str) {
        match target {
            Target::Note(category) => {
                for (c, list) in &mut self.note {
                    list.retain(|p| p != &phrase);
                    if *c == category {
                        list.push(phrase.clone());
                    }
                }
            }
            Target::Status(tone) => {
                for (t, list) in &mut self.status {
                    list.retain(|p| p != &phrase);
                    if *t == tone {
                        list.push(phrase.clone());
                    }
                }
            }
            Target::None => {
                let word = fold(text);
                if !self.none_words.contains(&word) {
                    self.none_words.push(word);
                }
            }
        }
    }

    /// The vocabulary of `project` read with `preset`: the preset's, then
    /// `[presets.<preset>.state]`, then `[projects.<project>.state]` (the most specific wins),
    /// and the entries that were ignored (STA-15).
    pub fn resolve(config: &Config, project: &str, preset: &Preset) -> (Self, Vec<LintWarning>) {
        let mut vocab = preset.state.clone();
        let mut warnings = Vec::new();
        if let Some(t) = config.state.presets.get(&preset.name) {
            vocab.extend(&format!("presets.{}.state", preset.name), t, &mut warnings);
        }
        if let Some(t) = config.state.projects.get(project) {
            vocab.extend(&format!("projects.{project}.state"), t, &mut warnings);
        }
        (vocab, warnings)
    }
}

#[derive(Debug, Clone, Copy)]
enum Target {
    Note(NoteCategory),
    Status(StatusTone),
    None,
}

/// Ignored `state` entries for one project read with preset `preset` (config lint).
pub fn warnings_for(config: &Config, project: &str, preset: &str) -> Vec<LintWarning> {
    let mut warnings = Vec::new();
    let mut scratch = StateVocabulary::standard();
    if let Some(t) = config.state.presets.get(preset) {
        scratch.extend(&format!("presets.{preset}.state"), t, &mut warnings);
    }
    if let Some(t) = config.state.projects.get(project) {
        scratch.extend(&format!("projects.{project}.state"), t, &mut warnings);
    }
    warnings
}

/// Every ignored `state` entry of the configuration, for the Preferences.
pub fn all_warnings(config: &Config) -> Vec<LintWarning> {
    let mut warnings = Vec::new();
    let mut scratch = StateVocabulary::standard();
    for (preset, t) in &config.state.presets {
        scratch.extend(&format!("presets.{preset}.state"), t, &mut warnings);
    }
    for (project, t) in &config.state.projects {
        scratch.extend(&format!("projects.{project}.state"), t, &mut warnings);
    }
    warnings
}

/// The `state` tables of `config.toml`, kept as written: a bad phrase is a warning of the
/// config lint, never an error of the file (STA-15).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StateSettings {
    /// `[presets.<name>.state]`, by preset name.
    pub presets: BTreeMap<String, toml::Value>,
    /// `[projects.<name>.state]`, by project name.
    pub projects: BTreeMap<String, toml::Value>,
}

/// Value of the first `Bloqueios` item of the `## Onde parou` list, as written.
fn blockers_field(summary: &str) -> Option<String> {
    blockers_item(summary).map(|(_, value)| value)
}

/// 1-based line of the `Bloqueios` item that [`StateVocabulary::blockers`] reads, if any: the
/// origin a `blocked` reason of the triage opens (R4).
pub fn blockers_line(summary: &str) -> Option<usize> {
    blockers_item(summary).map(|(line, _)| line)
}

/// Line and value of the first `Bloqueios` item of the `## Onde parou` list.
fn blockers_item(summary: &str) -> Option<(usize, String)> {
    let mut inside = false;
    let mut fence = false;
    for (i, line) in summary.lines().enumerate() {
        let t = line.trim();
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        if let Some(title) = t.strip_prefix("## ") {
            inside = fold(title).trim_end_matches(':') == "onde parou";
            continue;
        }
        if t.starts_with("# ") {
            inside = false;
            continue;
        }
        if !inside {
            continue;
        }
        if let Some(value) = field_value(t) {
            return Some((i + 1, value.to_owned()));
        }
    }
    None
}

/// `- **Bloqueios:** v`, `**Bloqueios**: v` or `- Bloqueios: v` → `v`.
fn field_value(line: &str) -> Option<&str> {
    let item = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))
        .map(str::trim_start);
    let body = item.unwrap_or(line);
    let (key, value) = if let Some(rest) = body.strip_prefix("**") {
        let (key, after) = rest.split_once("**")?;
        let key = key.trim_end_matches(':');
        (key, after.strip_prefix(':').unwrap_or(after))
    } else {
        item?; // plain `Bloqueios:` only as a list item
        body.split_once(':')?
    };
    matches!(fold(key).as_str(), "bloqueios" | "blockers").then(|| value.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v() -> StateVocabulary {
        StateVocabulary::standard()
    }

    #[test]
    fn folds_case_accents_and_whitespace() {
        assert_eq!(
            fold("  Aguardando\r\n  REVISÃO\tvisual "),
            "aguardando revisao visual"
        );
        assert_eq!(fold("Execução à MÃO"), "execucao a mao");
    }

    #[test]
    fn phrases_match_whole_words_in_order() {
        let p = Phrase::new("aguardando … ci").unwrap();
        assert!(p.matches("aguardando o ci verde"));
        assert!(p.matches("aguardando cis"));
        assert!(!p.matches("aguardando decisao"));
        assert!(!p.matches("ci aguardando"));
        assert!(
            Phrase::new("bloqueado")
                .unwrap()
                .matches("bloqueados por x")
        );
        assert!(!Phrase::new("a mao").unwrap().matches("para mao"));
        assert!(Phrase::new(" … ").is_none());
        assert!(
            Phrase::new("aguardando ... deploy")
                .unwrap()
                .matches("aguardando o deploy")
        );
    }

    #[test]
    fn note_table() {
        let cases: [(&str, Option<NoteCategory>); 12] = [
            (
                "gate passou, aguardando revisão visual",
                Some(NoteCategory::Review),
            ),
            ("aguardando CI", Some(NoteCategory::Ci)),
            ("AGUARDANDO Aprovação do autor", Some(NoteCategory::Review)),
            ("teste feito à mão", Some(NoteCategory::Review)),
            ("bloqueado: falta acesso", Some(NoteCategory::Blocked)),
            ("medido", Some(NoteCategory::Other)),
            ("testes não rodados", Some(NoteCategory::Other)),
            ("fechamento pendente", Some(NoteCategory::Other)),
            ("aguardando decisão", Some(NoteCategory::Other)),
            (
                "medido; orçamento aguardando aprovação do autor",
                Some(NoteCategory::Review),
            ),
            ("aguardando CI; bloqueado", Some(NoteCategory::Blocked)),
            ("  ;  ", None),
        ];
        for (note, want) in cases {
            assert_eq!(v().note_category(&[note.to_owned()]), want, "{note}");
        }
        assert_eq!(v().note_category(&[]), None);
        // Several notes: the highest precedence wins, whatever the order.
        let notes = ["aguardando CI".to_owned(), "aguardando revisão".to_owned()];
        assert_eq!(v().note_category(&notes), Some(NoteCategory::Review));
        let long = format!("{} aguardando CI", "contexto ".repeat(400));
        assert_eq!(v().note_category(&[long]), Some(NoteCategory::Ci));
    }

    #[test]
    fn status_table() {
        let cases = [
            ("Em andamento", StatusTone::Active),
            ("pausado · agente-concluiu", StatusTone::Active),
            ("agente-concluiu · pausado", StatusTone::Review),
            ("Concluídas", StatusTone::Done),
            ("Revisado pelo autor", StatusTone::Done),
            ("Aguardando revisão", StatusTone::Review),
            ("agente-parou", StatusTone::Stopped),
            ("bloqueado, aguardando revisão", StatusTone::Stopped),
            ("**Design:** aprovado · fase 2", StatusTone::Done),
            ("rascunho", StatusTone::Unrecognized),
            ("", StatusTone::Unrecognized),
        ];
        for (status, want) in cases {
            assert_eq!(v().status_tone(status), want, "{status}");
        }
    }

    fn clear(remark: Option<&str>) -> Blockers {
        Blockers::Clear {
            remark: remark.map(str::to_owned),
        }
    }

    #[test]
    fn blockers_table() {
        let cases = [
            ("", clear(None)),
            ("nenhum", clear(None)),
            ("Nenhum.", clear(None)),
            ("—", clear(None)),
            ("n/a", clear(None)),
            ("sem bloqueios", clear(None)),
            ("nenhum. Falta revisar X", clear(Some("Falta revisar X"))),
            ("Nenhum para o código", clear(Some("para o código"))),
            ("nenhuma: só a revisão", clear(Some("só a revisão"))),
            (
                "nenhum bloqueio real",
                Blockers::Blocked {
                    text: "nenhum bloqueio real".into(),
                },
            ),
            (
                "aguardando acesso ao ambiente",
                Blockers::Blocked {
                    text: "aguardando acesso ao ambiente".into(),
                },
            ),
            (
                "nenhumx",
                Blockers::Blocked {
                    text: "nenhumx".into(),
                },
            ),
        ];
        for (value, want) in cases {
            assert_eq!(v().blockers_value(value), want, "{value}");
        }
    }

    #[test]
    fn blockers_come_from_the_where_it_stopped_list() {
        let summary = "# S\r\n\r\n- **Bloqueios:** fora da seção\r\n\r\n## Onde parou\r\n\r\n- **Fase / tarefa:** 2\r\n- **Bloqueios:** nenhum. Só revisar\r\n- **Bloqueios:** segundo\r\n\r\n## Journal\r\n";
        assert_eq!(v().blockers(Some(summary)), clear(Some("Só revisar")));
        let plain = "## Onde parou\n\n- Bloqueios: sem acesso ao banco\n";
        assert_eq!(
            v().blockers(Some(plain)),
            Blockers::Blocked {
                text: "sem acesso ao banco".into()
            }
        );
        assert_eq!(
            v().blockers(Some("## Onde parou\n\n- **Próximo passo:** T2\n")),
            Blockers::Unknown
        );
        assert_eq!(
            v().blockers(Some("# S\n\n- **Bloqueios:** nenhum\n")),
            Blockers::Unknown
        );
        assert_eq!(v().blockers(None), Blockers::Unknown);
        let fenced = "## Onde parou\n\n```\n- **Bloqueios:** exemplo\n```\n";
        assert_eq!(v().blockers(Some(fenced)), Blockers::Unknown);
    }
}
