//! Signals on hand-built inputs: one case per signal (TRG-01), missing inputs (TRG-02), gates
//! (TRG-03, TRG-04), the queue (TRG-05, TRG-06) and R4 (TRG-07). Synthetic data only.

use super::*;
use crate::lint::{Problem, Rule, Severity};
use crate::preset::Preset;
use crate::state::StateVocabulary;

const PROJECT: &str = "/w/acme/.git";
const SPEC: &str = "demo-01-ledger";

fn id(project: &str, spec: &str, copy: &str) -> CopyIdentity {
    CopyIdentity {
        project: project.to_owned(),
        spec: spec.to_owned(),
        copy: copy.to_owned(),
    }
}

fn main_id() -> CopyIdentity {
    id(PROJECT, SPEC, "/w/acme/.specs/features/demo-01-ledger")
}

fn tasks(md: &str) -> Input<TasksDoc> {
    let mut doc = crate::parse::tasks(md, Preset::sdd().id_pattern.as_ref());
    doc.classify(&StateVocabulary::standard());
    Input::Read(doc)
}

fn summary(text: &str) -> Input<SummaryInput> {
    Input::Read(SummaryInput {
        blockers: StateVocabulary::standard().blockers(Some(text)),
        line: crate::state::blockers_line(text),
    })
}

fn gates(text: &str) -> Input<GatesInput> {
    Input::Read(GatesInput::parse(text))
}

const CLEAR: &str = "# Resumo\n\n## Onde parou\n\n- **Bloqueios:** nenhum\n";

/// A copy where every input was read and nothing needs the author.
fn quiet() -> CopyInput {
    let mut c = CopyInput::empty(main_id());
    c.content_hash = "h1".into();
    c.tasks = tasks("### Fase 1: Base\n- [ ] T1: a\n");
    c.summary = summary(CLEAR);
    c.gates = gates("");
    c.changed = Some(ChangedInput::default());
    c
}

fn problem(severity: Severity, line: usize) -> Problem {
    Problem {
        rule: Rule::UnknownId,
        severity,
        file: "spec.md".into(),
        line,
        params: [("id".to_owned(), "ACME-99".to_owned())].into(),
    }
}

fn kinds(c: &CopyInput) -> Vec<SignalKind> {
    signals(c).into_iter().map(|s| s.kind).collect()
}

fn unknown(c: &CopyInput) -> Vec<(SignalKind, UnknownCause)> {
    evaluate(c)
        .unknown
        .into_iter()
        .map(|u| (u.kind, u.cause))
        .collect()
}

fn gate_line(ts: &str, level: &str, status: &str, head: &str) -> String {
    format!(
        "{{\"ts\":\"{ts}\",\"level\":\"{level}\",\"cmd\":\"make check\",\"status\":\"{status}\",\"head\":\"{head}\"}}\n"
    )
}

#[test]
fn weights_follow_the_table() {
    let w: Vec<(&str, u8)> = SignalKind::ALL
        .iter()
        .map(|k| (k.as_str(), k.weight()))
        .collect();
    assert_eq!(
        w,
        [
            ("gate-failed", 1),
            ("unreadable", 1),
            ("lint-error", 2),
            ("blocked", 3),
            ("awaiting-review", 4),
            ("diverged", 5),
            ("done-without-gate", 6),
            ("changed", 7)
        ]
    );
}

#[test]
fn only_changed_is_cleared_by_seeing() {
    let seeable: Vec<&str> = SignalKind::ALL
        .iter()
        .filter(|k| k.cleared_by_seen())
        .map(|k| k.as_str())
        .collect();
    assert_eq!(seeable, ["changed"]);
}

#[test]
fn quiet_copy_has_no_reason_and_nothing_unknown() {
    let c = quiet();
    assert!(signals(&c).is_empty());
    assert!(unknown(&c).is_empty());
}

/// TRG-01: one case per signal; each one fires on its own inputs only.
#[test]
fn one_case_per_signal() {
    type Case = (&'static str, fn(&mut CopyInput), Vec<SignalKind>);
    let cases: Vec<Case> = vec![
        (
            "gate-failed",
            |c| {
                c.gates = gates(&format!(
                    "{}{}",
                    gate_line("2026-03-01T10:00:00Z", "fase", "fail", "a1b2c3d4"),
                    gate_line("2026-03-01T09:00:00Z", "final", "pass", "a1b2c3d4"),
                ))
            },
            vec![SignalKind::GateFailed],
        ),
        (
            "unreadable",
            |c| {
                c.unreadable.push(UnreadableFile {
                    file: "design.md".into(),
                    reason: "permission denied".into(),
                })
            },
            vec![SignalKind::Unreadable],
        ),
        (
            "lint-error",
            |c| c.lint = vec![problem(Severity::Error, 3), problem(Severity::Warning, 4)],
            vec![SignalKind::LintError],
        ),
        (
            "blocked",
            |c| {
                c.summary =
                    summary("# Resumo\n\n## Onde parou\n\n- **Bloqueios:** falta acesso ao banco\n")
            },
            vec![SignalKind::Blocked],
        ),
        (
            "awaiting-review",
            |c| c.tasks = tasks("### Fase 1: Base\n- [ ] T1 (aguardando revisão): a\n"),
            vec![SignalKind::AwaitingReview],
        ),
        (
            "diverged",
            |c| {
                c.siblings.push(Sibling {
                    identity: id(PROJECT, SPEC, "/w/acme-wt/.specs/features/demo-01-ledger"),
                    content_hash: "h2".into(),
                })
            },
            vec![SignalKind::Diverged],
        ),
        (
            "done-without-gate",
            |c| c.tasks = tasks("### Fase 1: Base\n- [x] T1: a (a1b2c3d)\n"),
            vec![SignalKind::DoneWithoutGate],
        ),
        (
            "changed",
            |c| {
                c.changed = Some(ChangedInput {
                    files: vec!["spec.md".into()],
                })
            },
            vec![SignalKind::Changed],
        ),
    ];
    assert_eq!(cases.len(), SignalKind::ALL.len());
    for (name, set, expected) in cases {
        let mut c = quiet();
        set(&mut c);
        assert_eq!(kinds(&c), expected, "{name}");
        assert!(unknown(&c).is_empty(), "{name}: {:?}", unknown(&c));
        let s = &signals(&c)[0];
        assert_eq!(s.kind.as_str(), name);
        assert_eq!(s.copy, main_id(), "{name}: same copy");
    }
}

/// "Aguardando você" covers code review and manual tests alike: each signal carries its task's
/// note as written, so the queue can tell them apart.
#[test]
fn awaiting_review_carries_the_note() {
    let mut c = quiet();
    c.tasks = tasks(
        "### Fase 1: Base\n- [ ] T1 (aguardando revisão de código): a\n- [ ] T2 (aguardando teste manual): b\n",
    );
    let s = signals(&c);
    let notes: Vec<_> = s
        .iter()
        .filter(|s| s.kind == SignalKind::AwaitingReview)
        .map(|s| s.detail.as_deref())
        .collect();
    assert_eq!(
        notes,
        [
            Some("aguardando revisão de código"),
            Some("aguardando teste manual")
        ]
    );
}

#[test]
fn origins_carry_what_r4_needs() {
    let mut c = quiet();
    c.mtimes.insert("summary.md".into(), 1_000);
    c.summary = summary("# R\n\n## Onde parou\n\n- **Fase:** 2\n- **Bloqueios:** falta acesso\n");
    c.gates = gates(&format!(
        "\n{}",
        gate_line("2026-03-01T10:00:00Z", "fase", "fail", "a1b2c3d")
    ));
    c.lint = vec![problem(Severity::Error, 7)];
    let s = signals(&c);
    assert_eq!(
        s[0].origin,
        Origin::Gate {
            line: 2,
            ts: Some("2026-03-01T10:00:00Z".into()),
            level: Some("fase".into()),
            cmd: Some("make check".into()),
            head: Some("a1b2c3d".into()),
        }
    );
    // The gate's own date, in ms.
    assert_eq!(s[0].at, Some(1_772_359_200_000));
    assert!(
        matches!(&s[1].origin, Origin::Lint { line: 7, rule: Rule::UnknownId, params, .. } if params["id"] == "ACME-99")
    );
    assert_eq!(
        s[2].origin,
        Origin::Blockers {
            line: 6,
            text: "falta acesso".into()
        }
    );
    assert_eq!(s[2].at, Some(1_000));
}

#[test]
fn ci_note_waits_for_something_else() {
    let mut c = quiet();
    c.tasks = tasks(
        "### Fase 1: Base\n- [ ] T1 (aguardando pipeline de CI): a\n- [ ] T2 (bloqueado pela T1): b\n- [ ] T3 (lembrar de renomear): c\n",
    );
    let r = evaluate(&c);
    assert_eq!(kinds(&c), [SignalKind::Blocked]);
    assert!(matches!(&r.signals[0].origin, Origin::Task { id, line: 3, .. } if id == "T2"));
    assert_eq!(r.waiting.len(), 1);
    assert_eq!(r.waiting[0].task, "T1");
    assert_eq!(build([&r]).waiting.len(), 1);
}

/// TRG-02: a missing input leaves only the results that depend on it unknown; a confirmed lint
/// stays visible.
#[test]
fn missing_inputs_leave_only_their_results_unknown() {
    // No gates.jsonl.
    let mut c = quiet();
    c.gates = Input::Missing;
    c.tasks = tasks("### Fase 1: Base\n- [x] T1: a (a1b2c3d)\n");
    c.lint = vec![problem(Severity::Error, 1)];
    assert_eq!(kinds(&c), [SignalKind::LintError]);
    assert_eq!(
        unknown(&c),
        [
            (SignalKind::GateFailed, UnknownCause::NoGates),
            (SignalKind::DoneWithoutGate, UnknownCause::NoGates)
        ]
    );

    // Preset without a task grammar (generic).
    let mut c = quiet();
    c.tasks = Input::NotApplicable;
    c.lint = vec![problem(Severity::Error, 1)];
    assert_eq!(kinds(&c), [SignalKind::LintError]);
    assert_eq!(
        unknown(&c),
        [
            (SignalKind::AwaitingReview, UnknownCause::NoTaskGrammar),
            (SignalKind::DoneWithoutGate, UnknownCause::NoTaskGrammar)
        ]
    );

    // No git: the commits cannot be checked; the failed gate still is a reason.
    let mut c = quiet();
    c.git = false;
    c.tasks = tasks("### Fase 1: Base\n- [x] T1: a (a1b2c3d)\n");
    c.gates = gates(&gate_line(
        "2026-03-01T10:00:00Z",
        "fase",
        "fail",
        "ffff000",
    ));
    assert_eq!(kinds(&c), [SignalKind::GateFailed]);
    assert_eq!(
        unknown(&c),
        [(SignalKind::DoneWithoutGate, UnknownCause::NoGit)]
    );

    // Change detection not fed (A3c): unknown, never a reason.
    let mut c = quiet();
    c.changed = None;
    assert!(signals(&c).is_empty());
    assert_eq!(
        unknown(&c),
        [(SignalKind::Changed, UnknownCause::NotTracked)]
    );
    assert!(build([&evaluate(&c)]).groups.is_empty());
}

#[test]
fn summary_without_file_is_unknown_never_clear() {
    let mut c = quiet();
    c.summary = Input::Missing;
    assert!(signals(&c).is_empty());
    assert_eq!(
        unknown(&c),
        [(SignalKind::Blocked, UnknownCause::NoSummary)]
    );
    c.summary = summary("# Resumo\n\nSem seção.\n");
    assert_eq!(
        unknown(&c),
        [(SignalKind::Blocked, UnknownCause::NoBlockersField)]
    );
}

#[test]
fn blockers_none_with_a_remark_is_not_a_blocker() {
    let mut c = quiet();
    c.summary = summary(
        "# Resumo\n\n## Onde parou\n\n- **Bloqueios:** nenhum. Só revisar o texto com o time\n",
    );
    assert!(signals(&c).is_empty());
    assert!(unknown(&c).is_empty());
}

/// TRG-03: unreadable gates emit `unreadable` once and drop every gate conclusion; verifiable
/// reasons stay.
#[test]
fn unreadable_gates_drop_gate_conclusions() {
    let mut c = quiet();
    c.gates = Input::Unreadable {
        reason: "permission denied".into(),
    };
    c.tasks = tasks("### Fase 1: Base\n- [x] T1: a (a1b2c3d)\n");
    c.lint = vec![problem(Severity::Error, 1)];
    c.summary = summary("# R\n\n## Onde parou\n\n- **Bloqueios:** falta acesso\n");
    let s = signals(&c);
    let k: Vec<SignalKind> = s.iter().map(|s| s.kind).collect();
    assert_eq!(
        k,
        [
            SignalKind::Unreadable,
            SignalKind::LintError,
            SignalKind::Blocked
        ]
    );
    assert_eq!(
        s[0].origin,
        Origin::File {
            file: "gates.jsonl".into(),
            reason: "permission denied".into()
        }
    );
    assert_eq!(
        unknown(&c),
        [
            (SignalKind::GateFailed, UnknownCause::GatesUnreadable),
            (SignalKind::DoneWithoutGate, UnknownCause::GatesUnreadable)
        ]
    );
}

#[test]
fn truncated_gates_line_follows_c2() {
    let mut c = quiet();
    // The agent is still writing the last line.
    c.gates = gates(&format!(
        "{}{{\"ts\":\"2026-03-01T11:00",
        gate_line("2026-03-01T10:00:00Z", "fase", "fail", "a1b2c3d")
    ));
    assert_eq!(kinds(&c), [SignalKind::GateFailed]);
    let Input::Read(g) = &c.gates else {
        unreachable!()
    };
    assert_eq!(g.skipped_lines, [2]);
    // Completed as a pass: the fase level is no longer failed.
    c.gates = gates(&format!(
        "{}{}",
        gate_line("2026-03-01T10:00:00Z", "fase", "fail", "a1b2c3d"),
        gate_line("2026-03-01T11:00:00Z", "fase", "pass", "a1b2c3d")
    ));
    assert!(signals(&c).is_empty());
}

#[test]
fn gate_failed_is_per_level_by_r2() {
    let mut c = quiet();
    c.gates = gates(&format!(
        "{}{}{}",
        // Written first but newer: the pass is the last fase gate.
        gate_line("2026-03-02T00:00:00Z", "fase", "pass", "a"),
        gate_line("2026-03-01T00:00:00Z", "fase", "fail", "a"),
        gate_line("2026-03-01T00:00:00Z", "final", "fail", "a"),
    ));
    let s = signals(&c);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].detail.as_deref(), Some("final"));
}

/// TRG-04 (a), (b) and E1.
#[test]
fn done_without_gate_cases() {
    let md = "### Fase 1: Base\n\
              - [x] T1: um (a1b2c3d)\n\
              - [x] T2: dois (b2c3d4e)\n\
              - [x] T3: sem commit\n\
              - [ ] T4: aberta (c3d4e5f)\n\
              \n## Detalhes\n\n### T1: um\n**Requirement:** ACME-01\n\n### T2: dois\n**Requirement:** ACME-01\n";
    let mut c = quiet();
    c.tasks = tasks(md);
    // (a) no gate at all: both done tasks with a commit fire.
    let s = signals(&c);
    let origins: Vec<&Origin> = s.iter().map(|s| &s.origin).collect();
    assert!(
        matches!(origins[..], [Origin::Task { id: a, requirements: ra, .. }, Origin::Task { id: b, .. }] if a == "T1" && b == "T2" && ra == &["ACME-01"])
    );
    // (b) same criterion, distinct commits, only T1 approved (head is the full hash).
    c.gates = gates(&gate_line(
        "2026-03-01T10:00:00Z",
        "fase",
        "pass",
        "A1B2C3D00000000000000000000000000000000f",
    ));
    let s = signals(&c);
    assert_eq!(s.len(), 1);
    assert!(matches!(&s[0].origin, Origin::Task { id, .. } if id == "T2"));
    // E1: a done task without a commit never fires; it is unverifiable, out of the queue.
    let r = evaluate(&c);
    assert_eq!(r.unverifiable.len(), 1);
    assert_eq!(r.unverifiable[0].task, "T3");
    let q = build([&r]);
    assert_eq!(q.unverifiable.len(), 1);
    assert_eq!(q.groups.len(), 1);
    // A run with an unknown outcome (C2) is no approval and no failure: unknown.
    c.gates = gates(&format!(
        "{}{}",
        gate_line("2026-03-01T10:00:00Z", "fase", "pass", "a1b2c3d"),
        "{\"ts\":\"2026-03-01T10:00:00Z\",\"level\":\"fase\",\"head\":\"b2c3d4e\"}\n"
    ));
    assert!(signals(&c).is_empty());
    assert_eq!(
        unknown(&c),
        [(
            SignalKind::DoneWithoutGate,
            UnknownCause::GateOutcomeUnknown
        )]
    );
    // A failed run for the commit is no approval.
    c.gates = gates(&format!(
        "{}{}",
        gate_line("2026-03-01T10:00:00Z", "fase", "pass", "a1b2c3d"),
        gate_line("2026-03-01T11:00:00Z", "fase", "fail", "b2c3d4e"),
    ));
    let k = kinds(&c);
    assert_eq!(k, [SignalKind::GateFailed, SignalKind::DoneWithoutGate]);
}

// ------------------------------------------------------------------ queue

fn report(identity: CopyIdentity, hash: &str, sigs: &[(SignalKind, Option<i64>)]) -> CopyReport {
    CopyReport {
        content_hash: hash.into(),
        signals: sigs
            .iter()
            .map(|(kind, at)| Signal {
                kind: *kind,
                copy: identity.clone(),
                origin: Origin::Changed { file: "x".into() },
                detail: None,
                at: *at,
            })
            .collect(),
        identity,
        unknown: vec![],
        waiting: vec![],
        unverifiable: vec![],
    }
}

/// TRG-05: lowest weight, then most recent date of the reasons of that weight, then identity.
#[test]
fn queue_order_is_weight_then_date_then_identity() {
    use SignalKind as K;
    let a = report(id(PROJECT, "a", "/c/a"), "h", &[(K::Changed, Some(9_999))]);
    let b = report(
        id(PROJECT, "b", "/c/b"),
        "h",
        // Weight 2: only the date of the lint reasons counts, not the newer `changed`.
        &[(K::LintError, Some(10)), (K::Changed, Some(50_000))],
    );
    let c = report(id(PROJECT, "c", "/c/c"), "h", &[(K::LintError, Some(20))]);
    let d = report(id(PROJECT, "d", "/c/d"), "h", &[(K::LintError, Some(20))]);
    let e = report(id(PROJECT, "e", "/c/e"), "h", &[(K::GateFailed, None)]);
    let q = build([&a, &b, &c, &d, &e]);
    let order: Vec<(&str, u8)> = q
        .groups
        .iter()
        .map(|g| (g.spec.as_str(), g.weight))
        .collect();
    assert_eq!(order, [("e", 1), ("c", 2), ("d", 2), ("b", 2), ("a", 7)]);
    assert_eq!(q.groups[3].at, Some(10));
    // Deterministic whatever the input order.
    assert_eq!(build([&e, &d, &c, &b, &a]), q);
}

/// TRG-05: reasons and origins stay per worktree inside the group.
#[test]
fn group_keeps_reasons_per_worktree() {
    use SignalKind as K;
    let a = report(worktree(0), "h", &[(K::Blocked, Some(5))]);
    let b = report(worktree(1), "h", &[(K::LintError, Some(1))]);
    let quiet_copy = report(worktree(2), "h", &[]);
    let q = build([&b, &quiet_copy, &a]);
    assert_eq!(q.groups.len(), 1);
    let g = &q.groups[0];
    assert_eq!((g.weight, g.at), (2, Some(1)));
    let copies: Vec<&CopyIdentity> = g.copies.iter().map(|c| &c.copy).collect();
    assert_eq!(copies, [&worktree(0), &worktree(1)]);
    assert!(
        g.copies
            .iter()
            .all(|c| c.signals.iter().all(|s| s.copy == c.copy))
    );
}

/// TRG-06: same spec key in two repositories gives two groups.
#[test]
fn same_keys_in_two_repositories_never_mix() {
    use SignalKind as K;
    let a = report(
        id(
            "/w/acme/.git",
            SPEC,
            "/w/acme/.specs/features/demo-01-ledger",
        ),
        "h1",
        &[(K::Blocked, None)],
    );
    let b = report(
        id(
            "/w/demo/.git",
            SPEC,
            "/w/demo/.specs/features/demo-01-ledger",
        ),
        "h2",
        &[(K::Blocked, None)],
    );
    let q = build([&a, &b]);
    assert_eq!(q.groups.len(), 2);
    assert!(
        q.groups
            .iter()
            .all(|g| g.copies.len() == 1 && g.divergence.is_none())
    );
    assert_ne!(q.groups[0].project, q.groups[1].project);
}

fn worktree(n: usize) -> CopyIdentity {
    id(
        PROJECT,
        SPEC,
        &format!("/w/acme-wt{n}/.specs/features/{SPEC}"),
    )
}

fn divergent(hashes: &[&str]) -> Queue {
    let inputs: Vec<CopyInput> = hashes
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let mut c = quiet();
            c.identity = worktree(i);
            c.content_hash = (*h).into();
            c.siblings = hashes
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(j, h)| Sibling {
                    identity: worktree(j),
                    content_hash: (*h).into(),
                })
                .collect();
            c
        })
        .collect();
    let reports: Vec<CopyReport> = inputs.iter().map(evaluate).collect();
    build(&reports)
}

/// TRG-05: one divergence reason per group; two versions open the pair, three or more ask.
#[test]
fn one_divergence_reason_per_group() {
    // Two divergent worktrees and a third equal to one of them: two versions.
    let q = divergent(&["h1", "h2", "h1"]);
    assert_eq!(q.groups.len(), 1);
    let g = &q.groups[0];
    assert_eq!(g.weight, SignalKind::Diverged.weight());
    assert!(g.copies.is_empty(), "no per-copy diverged reason");
    let d = g.divergence.as_ref().unwrap();
    assert_eq!(d.versions.len(), 2);
    assert_eq!(d.versions[0].copies, [worktree(0), worktree(2)]);
    assert_eq!(
        d.action,
        DivergenceAction::Pair {
            a: worktree(0),
            b: worktree(1)
        }
    );

    let q = divergent(&["h1", "h2", "h3"]);
    let d = q.groups[0].divergence.as_ref().unwrap();
    assert_eq!(d.versions.len(), 3);
    assert_eq!(d.action, DivergenceAction::Choose);

    assert!(divergent(&["h1", "h1"]).groups.is_empty());
}

// ------------------------------------------------------------------ R4

const TASKS: &str = "### Fase 1: Base\n- [ ] T1 (aguardando revisão): a\n- [ ] T2: b\n";

fn review_signal() -> Signal {
    let mut c = quiet();
    c.tasks = tasks(TASKS);
    signals(&c).remove(0)
}

/// TRG-07: same place, moved, gone, ambiguous; never another copy.
#[test]
fn r4_resolves_again_in_the_same_copy() {
    let s = review_signal();
    let mut c = quiet();
    c.tasks = tasks(TASKS);
    assert!(matches!(resolve(&s, &c), Resolution::Found { .. }));

    c.tasks = tasks(&format!("# Tarefas\n\n{TASKS}"));
    let Resolution::Moved { from, to } = resolve(&s, &c) else {
        panic!("moved")
    };
    assert_eq!(from, s.origin);
    assert!(matches!(to, Origin::Task { line: 4, .. }));

    c.tasks = tasks("### Fase 1: Base\n- [ ] T2: b\n");
    assert_eq!(resolve(&s, &c), Resolution::Gone);

    c.tasks = tasks(
        "### Fase 1: Base\n- [ ] T2: b\n- [ ] T1 (aguardando revisão): a\n\
         - [ ] T1 (aguardando revisão): a de novo\n",
    );
    let Resolution::Ambiguous { candidates } = resolve(&s, &c) else {
        panic!("ambiguous")
    };
    assert_eq!(candidates.len(), 2);

    // Another copy with the same task is never followed.
    let mut other = quiet();
    other.identity = worktree(9);
    other.tasks = tasks(TASKS);
    assert_eq!(resolve(&s, &other), Resolution::OtherCopy);
}

#[test]
fn r4_keys_of_gates_lint_and_blockers() {
    let fail = gate_line("2026-03-01T10:00:00Z", "fase", "fail", "a1b2c3d");
    let mut c = quiet();
    c.gates = gates(&fail);
    c.lint = vec![problem(Severity::Error, 3)];
    c.summary = summary("# R\n\n## Onde parou\n\n- **Bloqueios:** falta acesso\n");
    let s = signals(&c);
    assert_eq!(s.len(), 3);
    for sig in &s {
        assert!(matches!(resolve(sig, &c), Resolution::Found { .. }));
    }

    // Lines added above every origin.
    let mut moved = c.clone();
    moved.gates = gates(&format!(
        "{}{fail}",
        gate_line("2026-02-01T10:00:00Z", "final", "pass", "0000000")
    ));
    moved.lint = vec![problem(Severity::Error, 9)];
    moved.summary =
        summary("# R\n\nTexto novo.\n\n## Onde parou\n\n- **Bloqueios:** falta acesso\n");
    for sig in &s {
        assert!(
            matches!(resolve(sig, &moved), Resolution::Moved { .. }),
            "{:?}",
            sig.kind
        );
    }

    // The blocker text changed: gone, not followed to the new text.
    let mut gone = c.clone();
    gone.summary = summary("# R\n\n## Onde parou\n\n- **Bloqueios:** outra coisa\n");
    let blocked = s.iter().find(|x| x.kind == SignalKind::Blocked).unwrap();
    assert_eq!(resolve(blocked, &gone), Resolution::Gone);
    gone.gates = Input::Unreadable {
        reason: "permission denied".into(),
    };
    let gate = s.iter().find(|x| x.kind == SignalKind::GateFailed).unwrap();
    assert_eq!(resolve(gate, &gone), Resolution::Gone);
}

#[test]
fn r4_files_divergence_and_changes() {
    let mut c = quiet();
    c.unreadable.push(UnreadableFile {
        file: "design.md".into(),
        reason: "permission denied".into(),
    });
    c.siblings.push(Sibling {
        identity: worktree(1),
        content_hash: "h2".into(),
    });
    c.changed = Some(ChangedInput {
        files: vec!["spec.md".into()],
    });
    let s = signals(&c);
    assert_eq!(s.len(), 3);
    for sig in &s {
        assert!(matches!(resolve(sig, &c), Resolution::Found { .. }));
    }
    let mut fixed = c.clone();
    fixed.unreadable.clear();
    fixed.siblings[0].content_hash = "h1".into();
    fixed.changed = Some(ChangedInput::default());
    for sig in &s {
        assert_eq!(resolve(sig, &fixed), Resolution::Gone, "{:?}", sig.kind);
    }
}

/// R4: the record is still there under the same key but the reason no longer holds there.
#[test]
fn r4_a_reason_that_stopped_holding_is_gone() {
    // A gate whose result was edited from failed to passed, same date, level, command and head.
    let mut c = quiet();
    c.gates = gates(&gate_line(
        "2026-03-01T10:00:00Z",
        "fase",
        "fail",
        "a1b2c3d",
    ));
    let gate = signals(&c).remove(0);
    assert!(matches!(resolve(&gate, &c), Resolution::Found { .. }));
    c.gates = gates(&gate_line(
        "2026-03-01T10:00:00Z",
        "fase",
        "pass",
        "a1b2c3d",
    ));
    assert_eq!(resolve(&gate, &c), Resolution::Gone);
    // Still failed, but no longer the last run of its level.
    c.gates = gates(&format!(
        "{}{}",
        gate_line("2026-03-01T10:00:00Z", "fase", "fail", "a1b2c3d"),
        gate_line("2026-03-02T10:00:00Z", "fase", "pass", "a1b2c3d"),
    ));
    assert_eq!(resolve(&gate, &c), Resolution::Gone);

    // A task that no longer waits on review: same id, same line.
    let review = review_signal();
    let mut c = quiet();
    c.tasks = tasks("### Fase 1: Base\n- [ ] T1: a\n- [ ] T2: b\n");
    assert_eq!(resolve(&review, &c), Resolution::Gone);
    // Now blocked instead: still a reason of the task, but not this one.
    c.tasks = tasks("### Fase 1: Base\n- [ ] T1 (bloqueada): a\n- [ ] T2: b\n");
    assert_eq!(kinds(&c), [SignalKind::Blocked]);
    assert_eq!(resolve(&review, &c), Resolution::Gone);

    // A lint error that became a warning.
    let mut c = quiet();
    c.lint = vec![problem(Severity::Error, 3)];
    let lint = signals(&c).remove(0);
    c.lint = vec![problem(Severity::Warning, 3)];
    assert_eq!(resolve(&lint, &c), Resolution::Gone);

    // A done task that got its passed gate.
    let mut c = quiet();
    c.tasks = tasks("### Fase 1: Base\n- [x] T1: a (a1b2c3d)\n");
    let done = signals(&c).remove(0);
    assert_eq!(done.kind, SignalKind::DoneWithoutGate);
    c.gates = gates(&gate_line(
        "2026-03-01T10:00:00Z",
        "fase",
        "pass",
        "a1b2c3d",
    ));
    assert_eq!(resolve(&done, &c), Resolution::Gone);
}

/// R4: of two tasks with the same id, only the one where the reason still holds is a match.
#[test]
fn r4_only_matches_that_still_hold_count() {
    let review = review_signal();
    let mut c = quiet();
    c.tasks =
        tasks("### Fase 1: Base\n- [ ] T2: b\n- [ ] T1: a\n- [ ] T1 (aguardando revisão): a\n");
    let Resolution::Moved { to, .. } = resolve(&review, &c) else {
        panic!("moved")
    };
    assert!(matches!(to, Origin::Task { line: 4, .. }));
}

const WAITING_TASKS: &str =
    "### Fase 1: Base\n- [ ] T1 (aguardando pipeline de CI): a\n- [ ] T2: b\n";

fn waiting_task() -> Waiting {
    let mut c = quiet();
    c.tasks = tasks(WAITING_TASKS);
    evaluate(&c).waiting.remove(0)
}

/// R4 for a task waiting for something else: found again by its id in the same copy, only while
/// it still waits; same place, moved, gone, ambiguous; never another copy.
#[test]
fn r4_a_waiting_task_is_found_again_while_it_waits() {
    let w = waiting_task();
    assert_eq!((w.task.as_str(), w.line), ("T1", 2));
    let mut c = quiet();
    c.tasks = tasks(WAITING_TASKS);
    assert!(matches!(
        resolve_waiting(&w, &c),
        Resolution::Found {
            origin: Origin::Task { line: 2, .. }
        }
    ));

    // Lines added above: the same task, on its new line.
    c.tasks = tasks(&format!("# Tarefas\n\n{WAITING_TASKS}"));
    let Resolution::Moved { from, to } = resolve_waiting(&w, &c) else {
        panic!("moved")
    };
    assert!(matches!(from, Origin::Task { line: 2, ref id, .. } if id == "T1"));
    assert!(matches!(to, Origin::Task { line: 4, ref id, .. } if id == "T1"));

    // Same id, same line, no longer waiting; waiting on the author instead; removed; unreadable.
    for md in [
        "### Fase 1: Base\n- [ ] T1: a\n- [ ] T2: b\n",
        "### Fase 1: Base\n- [ ] T1 (aguardando revisão): a\n- [ ] T2: b\n",
        "### Fase 1: Base\n- [ ] T2: b\n",
    ] {
        c.tasks = tasks(md);
        assert_eq!(resolve_waiting(&w, &c), Resolution::Gone, "{md}");
    }
    c.tasks = Input::Unreadable {
        reason: "permission denied".into(),
    };
    assert_eq!(resolve_waiting(&w, &c), Resolution::Gone);

    // The id twice, both waiting, neither where it was: ambiguous, nothing to open.
    c.tasks = tasks(
        "### Fase 1: Base\n- [ ] T2: b\n- [ ] T1 (aguardando pipeline de CI): a\n\
         - [ ] T1 (aguardando deploy em CI): a de novo\n",
    );
    let Resolution::Ambiguous { candidates } = resolve_waiting(&w, &c) else {
        panic!("ambiguous")
    };
    assert_eq!(candidates.len(), 2);
    // Of the two, only the one that still waits is a match.
    c.tasks = tasks(
        "### Fase 1: Base\n- [ ] T2: b\n- [ ] T1: a\n- [ ] T1 (aguardando pipeline de CI): a\n",
    );
    assert!(matches!(
        resolve_waiting(&w, &c),
        Resolution::Moved {
            to: Origin::Task { line: 4, .. },
            ..
        }
    ));

    // Another copy with the same waiting task is never followed.
    let mut other = quiet();
    other.identity = worktree(9);
    other.tasks = tasks(WAITING_TASKS);
    assert_eq!(resolve_waiting(&w, &other), Resolution::OtherCopy);
}

/// R4 for a divergence: the two copies picked, checked by identity against their content now.
#[test]
fn r4_pair_still_diverged_converged_or_gone() {
    let (a, b) = (main_id(), worktree(1));
    assert_eq!(
        resolve_pair(&a, Some("h1"), &b, Some("h2")),
        PairResolution::Diverged {
            a: a.clone(),
            b: b.clone()
        }
    );
    assert_eq!(
        resolve_pair(&a, Some("h1"), &b, Some("h1")),
        PairResolution::Converged
    );
    assert_eq!(resolve_pair(&a, Some("h1"), &b, None), PairResolution::Gone);
    assert_eq!(resolve_pair(&a, None, &b, Some("h2")), PairResolution::Gone);
    // Never the same copy twice, never copies of two specs.
    assert_eq!(
        resolve_pair(&a, Some("h1"), &a, Some("h2")),
        PairResolution::OtherSpec
    );
    let other = id(
        PROJECT,
        "demo-02-other",
        "/w/acme/.specs/features/demo-02-other",
    );
    assert_eq!(
        resolve_pair(&a, Some("h1"), &other, Some("h2")),
        PairResolution::OtherSpec
    );
}

/// C4a (SCP-02, SCP-05) on the compare path: the `spec.md` of copy A is a link inside its
/// worktree when it is listed and is pointed out of the worktree, at a file with the same text
/// as copy B, between the open and the second check of its read. The fingerprint never reads
/// the outside file: the pair still diverges (an outside read would call it converged) and the
/// index is behind for A, whose file is now unreadable.
#[cfg(unix)]
#[test]
fn a_compare_never_fingerprints_a_file_swapped_out_of_the_worktree() {
    use std::os::unix::fs::symlink;
    use std::path::Path;
    use std::sync::Arc;

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let (work_a, work_b, away) = (root.join("a"), root.join("b"), root.join("away"));
    let dir_of = |w: &Path| w.join(".specs/features").join(SPEC);
    let (dir_a, dir_b) = (dir_of(&work_a), dir_of(&work_b));
    for d in [&dir_a, &dir_b, &away, &work_a.join("notes")] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(work_a.join("notes/real.md"), "# Inside\n").unwrap();
    std::fs::write(dir_b.join("spec.md"), "# Secret\n").unwrap();
    std::fs::write(away.join("secret.md"), "# Secret\n").unwrap();
    let link = dir_a.join("spec.md");
    symlink(work_a.join("notes/real.md"), &link).unwrap();

    let settings = Arc::new(CopySettings::resolve(
        &crate::Config::default(),
        "acme",
        SPEC,
    ));
    let source = |work: &Path, dir: &Path| {
        let files = crate::scan::list_files(work, dir);
        let preset = &settings.preset;
        let (hash, _) = crate::model::fingerprint(work, dir, &files, &|f| preset.is_primary(f));
        CopySource {
            identity: id(PROJECT, SPEC, &dir.to_string_lossy()),
            dir: dir.to_path_buf(),
            repo_root: work.to_path_buf(),
            content_hash: hash,
            files: files.into_iter().map(|f| (f, 0, None)).collect(),
            git: false,
            settings: settings.clone(),
            changed: None,
        }
    };
    let (a, b) = (source(&work_a, &dir_a), source(&work_b, &dir_b));
    assert_ne!(a.content_hash, b.content_hash);

    let (l, secret, watched) = (link.clone(), away.join("secret.md"), dir_a.clone());
    let mut swapped = false;
    let hook = crate::scope::swap_hook::install(move |path, _| {
        if !swapped && path.starts_with(&watched) && path.ends_with("spec.md") {
            swapped = true;
            std::fs::remove_file(&l).unwrap();
            symlink(&secret, &l).unwrap();
        }
    });
    let check = check_pair(&[a.clone(), b.clone()], &a.identity, &b.identity);
    drop(hook);
    assert_eq!(std::fs::read_link(&link).unwrap(), away.join("secret.md"));
    assert_eq!(
        check,
        PairCheck {
            resolution: PairResolution::Diverged {
                a: a.identity.clone(),
                b: b.identity.clone(),
            },
            index_behind: true,
        }
    );
}
