//! State and attention by preset (STA-11..17): one synthetic folder per preset, three
//! independent outputs each, the same with CRLF, and the `state` tables of `config.toml`.

use std::fs;
use std::path::Path;

use quire_core::config::Config;
use quire_core::lint::Levels;
use quire_core::parse;
use quire_core::preset::{Preset, TasksGrammar};
use quire_core::state::{Blockers, NoteCategory, StateVocabulary, StatusTone};

/// What the app shows for one folder: the category of each task, `Bloqueios`, the status tone.
#[derive(Debug, PartialEq)]
struct Read {
    tasks: Vec<(String, Option<NoteCategory>)>,
    blockers: Blockers,
    status: Option<StatusTone>,
}

fn read(folder: &str, preset: &Preset, vocab: &StateVocabulary, crlf: bool) -> Read {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/state")
        .join(folder);
    let file = |name: &str| {
        fs::read_to_string(dir.join(name))
            .ok()
            .map(|t| if crlf { t.replace('\n', "\r\n") } else { t })
    };
    let tasks = match (preset.tasks, file("tasks.md")) {
        (TasksGrammar::Phases, Some(text)) => {
            let mut doc = parse::tasks(&text, preset.id_pattern.as_ref());
            doc.classify(vocab);
            doc.phases
                .into_iter()
                .flat_map(|p| p.tasks)
                .map(|t| (t.id, t.category))
                .collect()
        }
        _ => vec![],
    };
    let mut header = vec![];
    for name in &preset.header_files {
        if let Some(text) = file(name) {
            header.extend(parse::header(&text));
        }
    }
    Read {
        tasks,
        blockers: vocab.blockers(file("summary.md").as_deref()),
        status: vocab.status_of(&header),
    }
}

fn both(folder: &str, preset: &Preset) -> Read {
    let lf = read(folder, preset, &preset.state, false);
    let crlf = read(folder, preset, &preset.state, true);
    assert_eq!(lf, crlf, "{folder}: CRLF changes nothing (STA-17)");
    lf
}

#[test]
fn generic_folder_reads_blockers_only() {
    // `generic` has no task grammar and no header: notes and status stay unread, never guessed.
    let got = both("generic", &Preset::generic());
    assert_eq!(
        got,
        Read {
            tasks: vec![],
            blockers: Blockers::Clear {
                remark: Some("Falta revisar o glossário".into())
            },
            status: None,
        }
    );
}

#[test]
fn exban_folder_reads_notes_blockers_and_status() {
    use NoteCategory::*;
    let got = both("exban", &Preset::exban());
    let tasks: Vec<(&str, Option<NoteCategory>)> =
        got.tasks.iter().map(|(id, c)| (id.as_str(), *c)).collect();
    assert_eq!(
        tasks,
        [
            ("T1", Some(Review)),
            ("T2", Some(Ci)),
            ("T3", None),
            ("T4", Some(Other)),
            ("T5", Some(Blocked)),
            ("T6", Some(Review)),
            ("T7", Some(Ci)),
        ]
    );
    // The first field of the list counts; the original text is kept.
    assert_eq!(
        got.blockers,
        Blockers::Blocked {
            text: "Aguardando acesso ao ambiente de homologação".into()
        }
    );
    // `spec.md` comes first in the header files; only the segment before `·` counts.
    assert_eq!(got.status, Some(StatusTone::Review));
}

#[test]
fn notes_keep_the_original_text() {
    let text = "### Fase 1: X\n\n- [x] T1: Um (a1b2c3d) (Gate passou, aguardando REVISÃO visual)\n";
    let mut doc = parse::tasks(text, None);
    doc.classify(&StateVocabulary::standard());
    let task = &doc.phases[0].tasks[0];
    assert_eq!(task.notes, ["Gate passou, aguardando REVISÃO visual"]);
    assert_eq!(
        task.note.as_deref(),
        Some("Gate passou, aguardando REVISÃO visual")
    );
    assert_eq!(task.category, Some(NoteCategory::Review));
}

const CONFIG: &str = r#"
[projects.acme]
preset = "exban"

[projects.acme.state.note]
blocked = ["aguardando deploy"]

[projects.acme.state.status]
done = ["entregue"]

[projects.other]
preset = "exban"

[presets.exban.state.note]
review = ["aguardando homologação"]
ci = ["aguardando deploy", 3, " … "]
urgent = ["agora"]

[presets.exban.state.blockers]
none = ["nenhum bloqueio"]

[presets.exban.state.colour]
red = ["x"]
"#;

#[test]
fn config_extends_the_vocabulary_most_specific_first() {
    let config = Config::parse(CONFIG).expect("bad phrases never invalidate the file");
    let preset = config.preset_for("acme");
    let (acme, warnings) = StateVocabulary::resolve(&config, "acme", preset);
    let (other, _) = StateVocabulary::resolve(&config, "other", config.preset_for("other"));
    let note = |v: &StateVocabulary, n: &str| v.note_category(&[n.to_owned()]);

    // The project moves the phrase; the preset keeps it for everyone else (STA-15).
    assert_eq!(
        note(&acme, "Aguardando deploy"),
        Some(NoteCategory::Blocked)
    );
    assert_eq!(
        note(&other, "aguardando deploy em produção"),
        Some(NoteCategory::Ci)
    );
    // A new phrase keeps the precedence: review still beats ci.
    assert_eq!(
        note(&other, "aguardando deploy; aguardando homologação"),
        Some(NoteCategory::Review)
    );
    assert_eq!(acme.status_tone("Entregue"), StatusTone::Done);
    assert_eq!(other.status_tone("Entregue"), StatusTone::Unrecognized);
    assert_eq!(
        other.blockers_value("nenhum bloqueio"),
        Blockers::Clear { remark: None }
    );

    // Each bad entry is one warning of the config lint; the valid ones still apply.
    let mut codes: Vec<(String, String, String)> = warnings
        .iter()
        .map(|w| (w.scope.clone(), w.key.clone(), w.code.clone()))
        .collect();
    codes.sort();
    let want = [
        ("presets.exban.state", "colour", "unknown_state_key"),
        ("presets.exban.state.note", "ci", "invalid_phrase"),
        ("presets.exban.state.note", "ci", "invalid_phrase"),
        ("presets.exban.state.note", "urgent", "unknown_state_key"),
    ];
    assert_eq!(
        codes,
        want.map(|(a, b, c)| (a.to_owned(), b.to_owned(), c.to_owned()))
    );
    // The same warnings reach the lint of a spec and the Preferences.
    let (_, lint) = Levels::resolve(&config, "acme", "exban", "spec-01");
    assert_eq!(lint.len(), 4);
    assert_eq!(Levels::warnings(&config).len(), 4);
}

#[test]
fn a_state_table_of_the_wrong_shape_is_a_warning() {
    let config = Config::parse("[projects.acme]\nstate = \"review\"\n").expect("valid file");
    let warnings = Levels::warnings(&config);
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].code, "unknown_state_key");
}
