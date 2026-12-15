//! Difference summary by requirement (SKI-55): DIF-01..DIF-07, on synthetic data.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use quire_core::preset::Preset;
use quire_core::reqdiff::{
    LineRange, PairSide, RequirementChanges, RequirementDiff, RequirementItem, RequirementOutcome,
    SpecCopy, SpecMdProblem, SpecMdRelation, UnreadSpecMd, compare, compare_text,
};

const BASE: &str = "\
# CSV

Texto de abertura.

1. QUANDO exporto ENTÃO gera o arquivo. <!-- CSV-01 -->
2. QUANDO escolho o separador
   ENTÃO usa o escolhido. <!-- CSV-02 -->
3. QUANDO há cabeçalho ENTÃO vai na primeira linha. <!-- CSV-03 -->

Texto de fim.
";

fn changes(before: &str, after: &str) -> RequirementChanges {
    match compare_text(before, after, &Preset::sdd()) {
        RequirementOutcome::Compared { changes } => changes,
        other => panic!("{other:?}"),
    }
}

fn ids(items: &[RequirementItem]) -> Vec<&str> {
    items.iter().map(|i| i.id.as_str()).collect()
}

fn lines(first: u32, last: u32) -> LineRange {
    LineRange { first, last }
}

/// The same pair with LF, with CRLF on one side and on both.
fn line_ends(before: &str, after: &str) -> [(String, String); 4] {
    let crlf = |s: &str| s.replace('\n', "\r\n");
    [
        (before.to_owned(), after.to_owned()),
        (crlf(before), after.to_owned()),
        (before.to_owned(), crlf(after)),
        (crlf(before), crlf(after)),
    ]
}

struct Case {
    name: &'static str,
    after: String,
    changed: &'static [&'static str],
    added: &'static [&'static str],
    removed: &'static [&'static str],
    outside: bool,
    spec_md: SpecMdRelation,
}

#[test]
fn dif_01_dif_02_dif_04_what_counts_as_a_change() {
    use SpecMdRelation::{Different, Identical, LayoutOnly};
    let case = |name, after: String, changed, added, removed, outside, spec_md| Case {
        name,
        after,
        changed,
        added,
        removed,
        outside,
        spec_md,
    };
    let cases = [
        case("equal", BASE.into(), &[], &[], &[], false, Identical),
        case(
            "another text",
            BASE.replace("gera o arquivo", "gera dois arquivos"),
            &["CSV-01"],
            &[],
            &[],
            false,
            Different,
        ),
        case(
            "upper case is another text",
            BASE.replace("gera o arquivo", "Gera o arquivo"),
            &["CSV-01"],
            &[],
            &[],
            false,
            Different,
        ),
        case(
            "a continuation line",
            BASE.replace("usa o escolhido", "usa ponto e vírgula"),
            &["CSV-02"],
            &[],
            &[],
            false,
            Different,
        ),
        case(
            "repeated spaces, tabs and spaces at the end",
            BASE.replace("QUANDO exporto ENTÃO", "QUANDO   exporto\tENTÃO")
                .replace("<!-- CSV-01 -->", "<!--  CSV-01  -->   ")
                .replace("Texto de fim.", "Texto  de fim."),
            &[],
            &[],
            &[],
            false,
            LayoutOnly,
        ),
        case(
            "wrapped in another column",
            BASE.replace("separador\n   ENTÃO usa o", "separador ENTÃO\n   usa o"),
            &[],
            &[],
            &[],
            false,
            LayoutOnly,
        ),
        case(
            "blank lines",
            BASE.replace("\n\n", "\n\n\n"),
            &[],
            &[],
            &[],
            false,
            LayoutOnly,
        ),
        case(
            "moved, with other list numbers",
            "\
# CSV

Texto de abertura.

1. QUANDO há cabeçalho ENTÃO vai na primeira linha. <!-- CSV-03 -->
2. QUANDO exporto ENTÃO gera o arquivo. <!-- CSV-01 -->
3. QUANDO escolho o separador
   ENTÃO usa o escolhido. <!-- CSV-02 -->

Texto de fim.
"
            .into(),
            &[],
            &[],
            &[],
            false,
            LayoutOnly,
        ),
        case(
            "renumbered: one removed and one new",
            BASE.replace("CSV-03", "CSV-09"),
            &[],
            &["CSV-09"],
            &["CSV-03"],
            false,
            Different,
        ),
        case(
            "no longer an id of the preset",
            BASE.replace("CSV-01", "CSV-010"),
            &[],
            &[],
            &["CSV-01"],
            true,
            Different,
        ),
        case(
            "only outside the requirements",
            BASE.replace("Texto de fim.", "Outro fim."),
            &[],
            &[],
            &[],
            true,
            Different,
        ),
        case(
            "an item without id",
            BASE.replace(
                "\nTexto de fim.",
                "4. QUANDO ainda não tem id.\n\nTexto de fim.",
            ),
            &[],
            &[],
            &[],
            true,
            Different,
        ),
        case(
            "both",
            BASE.replace("# CSV", "# Exportar")
                .replace("gera o", "cria o"),
            &["CSV-01"],
            &[],
            &[],
            true,
            Different,
        ),
        case(
            "all gone: the side with ids is enough to compare",
            "# CSV\n\nTexto de abertura.\n\nTexto de fim.\n".into(),
            &[],
            &[],
            &["CSV-01", "CSV-02", "CSV-03"],
            false,
            Different,
        ),
    ];
    for c in cases {
        for (before, after) in line_ends(BASE, &c.after) {
            let got = changes(&before, &after);
            assert_eq!(ids(&got.changed), c.changed, "{}", c.name);
            assert_eq!(ids(&got.added), c.added, "{}", c.name);
            assert_eq!(ids(&got.removed), c.removed, "{}", c.name);
            assert_eq!(got.outside_changed, c.outside, "{}", c.name);
            assert_eq!(got.spec_md, c.spec_md, "{}", c.name);
            assert!(got.repeated.is_empty(), "{}", c.name);

            // The other way round, new and removed change places.
            let back = changes(&after, &before);
            assert_eq!(ids(&back.added), c.removed, "{}", c.name);
            assert_eq!(ids(&back.removed), c.added, "{}", c.name);
            assert_eq!(back.spec_md, c.spec_md, "{}", c.name);
        }
    }
}

#[test]
fn dif_03_each_item_says_where_it_is_in_each_copy() {
    let after = "\
# CSV

1. QUANDO escolho o separador
   ENTÃO usa ponto e vírgula. <!-- CSV-02 -->
2. QUANDO exporto ENTÃO gera o arquivo. <!-- CSV-01 -->
3. QUANDO há data
   ENTÃO vai no nome. <!-- CSV-04 -->
";
    for (before, after) in line_ends(BASE, after) {
        let got = changes(&before, &after);
        let item = |id: &str, text: &str, before, after| RequirementItem {
            id: id.into(),
            text: text.into(),
            before,
            after,
        };
        assert_eq!(
            got.changed,
            [item(
                "CSV-02",
                "QUANDO escolho o separador ENTÃO usa ponto e vírgula.",
                Some(lines(6, 7)),
                Some(lines(3, 4)),
            )]
        );
        assert_eq!(
            got.added,
            [item(
                "CSV-04",
                "QUANDO há data ENTÃO vai no nome.",
                None,
                Some(lines(6, 7)),
            )]
        );
        assert_eq!(
            got.removed,
            [item(
                "CSV-03",
                "QUANDO há cabeçalho ENTÃO vai na primeira linha.",
                Some(lines(8, 8)),
                None,
            )]
        );
    }
}

#[test]
fn dif_05_a_repeated_id_is_not_compared() {
    use PairSide::{After, Before};
    let twice = BASE.replace("CSV-03", "CSV-02");
    let other = twice.replace("primeira linha", "última linha");
    let both = &[Before, After][..];
    for (before, after, sides, old, new, spec_md) in [
        (
            BASE,
            &*twice,
            &[After][..],
            vec![lines(6, 7)],
            vec![lines(6, 7), lines(8, 8)],
            SpecMdRelation::Different,
        ),
        (
            &*twice,
            BASE,
            &[Before][..],
            vec![lines(6, 7), lines(8, 8)],
            vec![lines(6, 7)],
            SpecMdRelation::Different,
        ),
        (
            &*twice,
            &*twice,
            both,
            vec![lines(6, 7), lines(8, 8)],
            vec![lines(6, 7), lines(8, 8)],
            SpecMdRelation::Identical,
        ),
        // Nothing in the lists and nothing outside, but the file is another one.
        (
            &*twice,
            &*other,
            both,
            vec![lines(6, 7), lines(8, 8)],
            vec![lines(6, 7), lines(8, 8)],
            SpecMdRelation::Different,
        ),
        // Repeated in one copy and absent from the other: not "new".
        (
            "1. x <!-- CSV-01 -->\n",
            "1. x <!-- CSV-01 -->\n2. y <!-- CSV-02 -->\n3. z <!-- CSV-02 -->\n",
            &[After][..],
            vec![],
            vec![lines(2, 2), lines(3, 3)],
            SpecMdRelation::Different,
        ),
    ] {
        for (before, after) in line_ends(before, after) {
            let got = changes(&before, &after);
            assert_eq!(got.repeated.len(), 1);
            let r = &got.repeated[0];
            assert_eq!(r.id, "CSV-02");
            assert_eq!(r.repeated_in, sides);
            assert_eq!(r.before, old);
            assert_eq!(r.after, new);
            assert_eq!(got.spec_md, spec_md);
            let listed = [&got.changed, &got.added, &got.removed];
            assert!(listed.iter().all(|l| !ids(l).contains(&"CSV-02")));
        }
    }
}

#[test]
fn dif_06_no_ids_is_not_an_empty_comparison() {
    let none = "# CSV\n\nSem ids.\n\n`<!-- CSV-01 -->`\n";
    for (before, after) in line_ends(none, "# Outro\n") {
        let got = compare_text(&before, &after, &Preset::sdd());
        assert_eq!(got, RequirementOutcome::NoIds);
    }
    let got = compare_text("", "", &Preset::sdd());
    assert_eq!(got, RequirementOutcome::NoIds);
    // A preset without requirement ids finds none.
    let got = compare_text(BASE, BASE, &Preset::generic());
    assert_eq!(got, RequirementOutcome::NoIds);
}

#[test]
fn a_bom_hides_nothing_and_is_not_a_change_of_text() {
    let md = "1. a <!-- CSV-01 -->\n";
    let got = changes(md, &format!("\u{feff}{md}"));
    assert!(got.changed.is_empty() && !got.outside_changed);
    assert_eq!(got.spec_md, SpecMdRelation::LayoutOnly);
}

struct Pair {
    _tmp: tempfile::TempDir,
    base: PathBuf,
}

impl Pair {
    /// Two worktrees with the same spec folder and a `spec.md` in each.
    fn new(before: &[u8], after: &[u8]) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let base = fs::canonicalize(tmp.path()).unwrap();
        let pair = Self { _tmp: tmp, base };
        for (side, bytes) in [("a", before), ("b", after)] {
            fs::create_dir_all(pair.dir(side)).unwrap();
            fs::write(pair.spec_md(side), bytes).unwrap();
        }
        pair
    }

    fn dir(&self, side: &str) -> PathBuf {
        self.base.join(side).join(".specs/features/acme-142-csv")
    }

    fn spec_md(&self, side: &str) -> PathBuf {
        self.dir(side).join("spec.md")
    }

    fn compare(&self) -> RequirementDiff {
        let side = |name: &str| (self.base.join(name), self.dir(name));
        let ((ra, da), (rb, db)) = (side("a"), side("b"));
        let copy = |worktree, dir, branch| SpecCopy {
            worktree,
            dir,
            branch,
        };
        compare(
            &copy(&ra, &da, Some("main")),
            &copy(&rb, &db, Some("feat/acme-142-csv")),
            &Preset::sdd(),
        )
    }

    fn unread(&self) -> Vec<UnreadSpecMd> {
        match self.compare().outcome {
            RequirementOutcome::NotRead { unread } => unread,
            other => panic!("{other:?}"),
        }
    }
}

fn before(problem: SpecMdProblem) -> UnreadSpecMd {
    UnreadSpecMd {
        side: PairSide::Before,
        branch: Some("main".into()),
        problem,
    }
}

fn after(problem: SpecMdProblem) -> UnreadSpecMd {
    UnreadSpecMd {
        side: PairSide::After,
        branch: Some("feat/acme-142-csv".into()),
        problem,
    }
}

#[test]
fn dif_01_names_both_branches() {
    let got = Pair::new(BASE.as_bytes(), BASE.as_bytes()).compare();
    assert_eq!(got.before_branch.as_deref(), Some("main"));
    assert_eq!(got.after_branch.as_deref(), Some("feat/acme-142-csv"));
}

#[test]
fn dif_06_each_reason_names_its_copy() {
    use SpecMdProblem::{Missing, Unreadable};
    let ok = BASE.as_bytes();

    let p = Pair::new(ok, ok);
    fs::remove_file(p.spec_md("b")).unwrap();
    assert_eq!(p.unread(), [after(Missing)]);
    fs::remove_file(p.spec_md("a")).unwrap();
    assert_eq!(p.unread(), [before(Missing), after(Missing)]);

    for bytes in [
        &b"1. caf\xe9 <!-- CSV-01 -->\n"[..],
        b"a\0b",
        b"\xff\xfe1\0",
    ] {
        assert_eq!(Pair::new(bytes, ok).unread(), [before(Unreadable)]);
    }

    // A folder with the name of the file.
    let p = Pair::new(ok, ok);
    fs::remove_file(p.spec_md("a")).unwrap();
    fs::create_dir(p.spec_md("a")).unwrap();
    assert_eq!(p.unread(), [before(Unreadable)]);
}

#[cfg(unix)]
#[test]
fn dif_06_a_link_out_of_the_worktree_is_not_followed() {
    use SpecMdProblem::{OutsideWorktree, Unreadable};
    use std::os::unix::fs::symlink;
    let ok = BASE.as_bytes();
    let p = Pair::new(ok, ok);
    let outside = p.base.join("fora.md");
    fs::write(&outside, "1. SEGREDO-DE-FORA <!-- CSV-01 -->\n").unwrap();
    fs::remove_file(p.spec_md("b")).unwrap();
    symlink(&outside, p.spec_md("b")).unwrap();
    assert_eq!(p.unread(), [after(OutsideWorktree)]);
    assert!(!format!("{:?}", p.compare()).contains("SEGREDO"));

    // The `spec.md` of the other copy is also outside of this one.
    fs::remove_file(p.spec_md("b")).unwrap();
    symlink(p.spec_md("a"), p.spec_md("b")).unwrap();
    assert_eq!(p.unread(), [after(OutsideWorktree)]);

    fs::remove_file(p.spec_md("b")).unwrap();
    symlink("sumiu.md", p.spec_md("b")).unwrap();
    assert_eq!(p.unread(), [after(Unreadable)]);

    // A link inside the worktree is read as any file.
    fs::remove_file(p.spec_md("b")).unwrap();
    fs::write(p.base.join("b/real.md"), BASE).unwrap();
    symlink(p.base.join("b/real.md"), p.spec_md("b")).unwrap();
    assert!(matches!(
        p.compare().outcome,
        RequirementOutcome::Compared { .. }
    ));
}

type Snapshot = BTreeMap<PathBuf, (Option<Vec<u8>>, std::time::SystemTime)>;

/// Every path under `root`, with its content and date. The date comes from the file or folder
/// itself (a link is not followed): on Windows `DirEntry::metadata` gives the copy kept in the
/// parent folder, which NTFS updates later, so a date from before the first snapshot may show up
/// only in the second.
fn snapshot(root: &Path) -> Snapshot {
    let mut out = Snapshot::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for e in fs::read_dir(dir).unwrap().flatten() {
            let modified = fs::symlink_metadata(e.path()).unwrap().modified().unwrap();
            let file = e.file_type().unwrap().is_file();
            if e.file_type().unwrap().is_dir() {
                todo.push(e.path());
            }
            let bytes = file.then(|| fs::read(e.path()).unwrap());
            out.insert(e.path(), (bytes, modified));
        }
    }
    out
}

#[test]
fn dif_07_comparing_changes_no_file() {
    let other = BASE.replace("CSV-03", "CSV-02");
    for after in [BASE.as_bytes(), other.as_bytes(), b"sem ids", b"\xff"] {
        let p = Pair::new(BASE.as_bytes(), after);
        let before = snapshot(&p.base);
        p.compare();
        assert!(before.len() > 2);
        assert_eq!(snapshot(&p.base), before);
    }
}
