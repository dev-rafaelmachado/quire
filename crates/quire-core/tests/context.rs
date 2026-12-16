//! "Copiar contexto" (SKI-44): CTX-01..CTX-03, CTX-05..CTX-07 and the security requirements of
//! the issue, on folders written by each test. Only synthetic data.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use quire_core::context::{
    ContextError, ContextFreshness, ContextOptions, ContextSource, ContextTarget, CopyContext,
    Locale, build, freshness,
};
use quire_core::inspect::{self, LeakKind};
use quire_core::preset::Preset;
use quire_core::redact::HiddenKind;

const SPEC: &str = "\
# Tokens de serviço

**Status:** Em andamento
**Issue:** [ACME-142](https://tracker.example/ACME-142)

## Requisitos

1. QUANDO o token expira ENTÃO o sistema nega,
   como em `src/auth.rs:2` e AD-001. <!-- TOK-01 -->
2. QUANDO o token é válido ENTÃO segue. <!-- TOK-02 -->
3. QUANDO repete. <!-- TOK-03 -->
4. QUANDO repete de novo. <!-- TOK-03 -->
";

const TASKS: &str = "\
# Tasks

### Fase 1: Núcleo

- [x] T1: Ler o token (a1b2c3d)
- [ ] T2: Negar o token expirado
- [ ] T3: Sem critério
- [ ] T4: Referências quebradas

### T1: Ler o token

**Requirement**: TOK-02

### T2: Negar o token expirado

**What**: texto que não é copiado
**Onde**: `src/auth.rs:1`, [plano](plano.md#etapa-dois)
**Depende de**: T1, T3, T9
**Requirement**: TOK-01, TOK-09
**Pronto quando**:
- o teste passa
- TOK-02 continua verde

---

### T3: Sem critério

**Depende de**: nenhuma
**Pronto quando**: revisado

### T4: Referências quebradas

**Onde**: `src/nada.rs:1`, `src/auth.rs:99`, [x](sumiu.md), [y](plano.md#nada), AD-009
**Requirement**: TOK-03
";

struct Copy {
    _tmp: tempfile::TempDir,
    base: PathBuf,
    root: PathBuf,
    dir: PathBuf,
    preset: Preset,
    branch: Option<String>,
    places: Vec<(LeakKind, String)>,
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A copy with `spec` and `tasks`, in `<tmp>/wt/a`.
fn copy(spec: &str, tasks: &str) -> Copy {
    let tmp = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(tmp.path()).unwrap();
    let root = base.join("wt").join("a");
    let dir = root.join(".specs/features/acme-142-service-tokens");
    write(&dir.join("spec.md"), spec);
    write(&dir.join("tasks.md"), tasks);
    write(
        &dir.join("plano.md"),
        "# Plano\n\n## Etapa dois\n\nCONTEUDO-DO-PLANO\n",
    );
    write(&root.join("src/auth.rs"), "CONTEUDO-DO-CODIGO\nb\n");
    write(
        &root.join(".specs/STATE.md"),
        "# Estado\n\n- **AD-001**: CONTEUDO-DA-DECISAO\n",
    );
    // Each folder in all its forms, as the app gives them.
    let mut places = vec![(LeakKind::User, "bia".to_owned())];
    for (kind, path) in [
        (LeakKind::Instance, &dir),
        (LeakKind::Repository, &root),
        (LeakKind::Home, &base),
    ] {
        places.extend(inspect::forms(path).into_iter().map(|f| (kind, f)));
    }
    Copy {
        places,
        _tmp: tmp,
        base,
        root,
        dir,
        preset: Preset::sdd(),
        branch: Some("feat/acme-142".to_owned()),
    }
}

impl Copy {
    fn with<T>(&self, f: impl FnOnce(&ContextSource) -> T) -> T {
        let files = ["spec.md", "tasks.md", "plano.md"].map(str::to_owned);
        f(&ContextSource {
            worktree: &self.root,
            dir: &self.dir,
            files: &files,
            preset: &self.preset,
            repository: "acme_gateway",
            branch: self.branch.as_deref(),
            places: &self.places,
        })
    }

    fn build(
        &self,
        target: &ContextTarget,
        o: &ContextOptions,
    ) -> Result<CopyContext, ContextError> {
        self.with(|src| build(src, target, o))
    }

    fn text(&self, target: &ContextTarget) -> String {
        self.build(target, &PT).unwrap().text
    }
}

const PT: ContextOptions = ContextOptions {
    locale: Locale::PtBr,
    absolute_path: false,
};
const PT_ABSOLUTE: ContextOptions = ContextOptions {
    absolute_path: true,
    ..PT
};
const EN: ContextOptions = ContextOptions {
    locale: Locale::En,
    absolute_path: false,
};

fn task(id: &str) -> ContextTarget {
    ContextTarget::Task { id: id.to_owned() }
}

fn criterion(id: &str) -> ContextTarget {
    ContextTarget::Criterion { id: id.to_owned() }
}

/// Every file under `dir` with the hash of its content (links are not followed).
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, u128> {
    let mut out = BTreeMap::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(d).unwrap() {
            let e = e.unwrap();
            let kind = e.file_type().unwrap();
            if kind.is_dir() {
                todo.push(e.path());
            } else if kind.is_file() {
                let bytes = fs::read(e.path()).unwrap();
                out.insert(e.path(), xxhash_rust::xxh3::xxh3_128(&bytes));
            } else {
                out.insert(e.path(), 0);
            }
        }
    }
    out
}

const COPY: &str = "\
Repositório: acme_gateway
Branch · worktree: feat/acme-142 · a
";
const F: &str = ".specs/features/acme-142-service-tokens";

/// The text of `target` after its first part (the title, the repository and the copy).
fn body(c: &Copy, target: &ContextTarget) -> String {
    let text = c.text(target);
    text.splitn(3, "\n\n").nth(2).unwrap().to_owned()
}

#[test]
fn ctx_01_text_of_a_task() {
    let want = format!(
        "\
Contexto da tarefa T2 · ACME-142 Tokens de serviço

{COPY}\
Arquivo: {F}/tasks.md:6

Tarefa T2: Negar o token expirado
Pronto quando:
- o teste passa
- TOK-02 continua verde
Depende de: T1 (feita), T3 (pendente), T9 (não encontrada)

Critérios:
- TOK-01 (spec.md:9): QUANDO o token expira ENTÃO o sistema nega, como em `src/auth.rs:2` e AD-001.
- TOK-09: não encontrada

Referências:
- src/auth.rs:1
- {F}/plano.md#etapa-dois
- TOK-02: spec.md:10
- src/auth.rs:2
- AD-001: .specs/STATE.md:3
"
    );
    let lf = copy(SPEC, TASKS);
    let got = lf.build(&task("T2"), &PT).unwrap();
    assert_eq!(got.text, want);
    assert_eq!((got.unresolved, got.outside_references), (2, 0));
    assert!(got.hidden.is_empty() && got.unread.is_empty());
    // The same text from files with CRLF, and no carriage return in what is copied.
    let crlf = copy(&SPEC.replace('\n', "\r\n"), &TASKS.replace('\n', "\r\n"));
    assert_eq!(crlf.text(&task("T2")), want);
}

#[test]
fn ctx_01_text_of_a_spec() {
    let want = format!(
        "\
Contexto da spec ACME-142 · Tokens de serviço

Status: Em andamento
Progresso: 1 de 4 tarefas
Próxima tarefa: T2 · Negar o token expirado
Requisitos: TOK-01, TOK-02, TOK-03
{COPY}\
Pasta: {F}/
"
    );
    assert_eq!(copy(SPEC, TASKS).text(&ContextTarget::Spec), want);
    let crlf = copy(&SPEC.replace('\n', "\r\n"), &TASKS.replace('\n', "\r\n"));
    assert_eq!(crlf.text(&ContextTarget::Spec), want);
}

#[test]
fn ctx_01_what_the_app_does_not_know_is_never_empty() {
    let fields = |c: &Copy| {
        let text = c.text(&ContextTarget::Spec);
        let lines: Vec<&str> = text.lines().collect();
        (lines[0].to_owned(), lines[2..6].join("\n"))
    };
    // The title may carry the key; an empty one is unknown.
    for (title, want) in [
        ("# ACME-142 — Nome", "ACME-142 · Nome"),
        ("# acme-142: Nome", "ACME-142 · Nome"),
        ("# ACME-1420 Nome", "ACME-142 · ACME-1420 Nome"),
        ("# ACME-142", "ACME-142 · desconhecido"),
        ("sem título", "ACME-142 · desconhecido"),
    ] {
        let c = copy(&format!("{title}\n"), "- [x] T1: a\n");
        assert_eq!(fields(&c).0, format!("Contexto da spec {want}"));
    }
    let done = copy("# X\n\n**Status:**\n", "- [x] T1: a\n");
    assert_eq!(
        fields(&done).1,
        "Status: desconhecido\nProgresso: 1 de 1 tarefa\nPróxima tarefa: nenhuma\nRequisitos: nenhum"
    );
    let mut generic = copy(SPEC, TASKS);
    generic.preset = Preset::generic();
    assert_eq!(
        fields(&generic).1,
        "Status: desconhecido\nProgresso: desconhecido\nPróxima tarefa: desconhecido\nRequisitos: desconhecido"
    );
    let bare = copy(SPEC, TASKS);
    fs::remove_file(bare.dir.join("tasks.md")).unwrap();
    assert!(
        fields(&bare)
            .1
            .contains("Progresso: sem tarefas\nPróxima tarefa: nenhuma\n")
    );
    fs::remove_file(bare.dir.join("spec.md")).unwrap();
    let got = bare.build(&ContextTarget::Spec, &PT).unwrap();
    assert!(got.text.contains("Requisitos: desconhecido\n"));
    assert!(
        got.text
            .ends_with(&format!("\n\nNão lido: {F}/spec.md (não encontrado)\n")),
        "{}",
        got.text
    );
    assert_eq!(got.unread[0].reason, "missing");
    let mut detached = copy(SPEC, TASKS);
    detached.branch = None;
    assert!(
        detached
            .text(&ContextTarget::Spec)
            .contains("Branch · worktree: HEAD destacada · a\n")
    );
    // A task without its fields.
    assert_eq!(
        body(&copy(SPEC, TASKS), &task("T1")),
        "Tarefa T1: Ler o token\nPronto quando: desconhecido\nDepende de: desconhecido\n\nCritérios:\n- TOK-02 (spec.md:10): QUANDO o token é válido ENTÃO segue.\n"
    );
}

#[test]
fn ctx_01_text_of_a_criterion() {
    let c = copy(SPEC, TASKS);
    assert_eq!(
        c.text(&criterion("TOK-01")),
        format!(
            "\
Contexto do critério TOK-01 · ACME-142 Tokens de serviço

{COPY}\
Arquivo: {F}/spec.md:9

Critério TOK-01: QUANDO o token expira ENTÃO o sistema nega, como em `src/auth.rs:2` e AD-001.

Referências:
- src/auth.rs:2
- AD-001: .specs/STATE.md:3
"
        )
    );
    // A repeated id shows every definition instead of choosing one.
    assert_eq!(
        body(&c, &criterion("TOK-03")),
        "Critério TOK-03 (spec.md:11, id repetido): QUANDO repete.\n\
         Critério TOK-03 (spec.md:12, id repetido): QUANDO repete de novo.\n"
    );
}

#[test]
fn ctx_01_references_that_do_not_resolve() {
    let got = copy(SPEC, TASKS).build(&task("T4"), &PT).unwrap();
    let refs = got.text.split_once("Referências:\n").unwrap().1;
    assert_eq!(
        refs,
        "\
- src/nada.rs:1: não encontrada
- src/auth.rs:99: linha não encontrada
- sumiu.md: não encontrada
- plano.md#nada: seção não encontrada
- AD-009: não encontrada
"
    );
    assert_eq!(got.unresolved, 5);
}

#[test]
fn ctx_01_issue_keys_lead_to_a_spec_of_the_same_copy() {
    let tasks = TASKS.replace(
        "revisado",
        "ver ACME-101, ACME-102, ACME-142, UTF-8 e TOK-77",
    );
    let c = copy(SPEC, &tasks);
    fs::create_dir_all(c.root.join(".specs/features/acme-101-outra")).unwrap();
    // ACME-102 exists, but in another copy.
    fs::create_dir_all(c.base.join("wt/b/.specs/features/acme-102-longe")).unwrap();
    let got = c.build(&task("T3"), &PT).unwrap();
    assert_eq!(
        got.text.split_once("Referências:\n").unwrap().1,
        "- ACME-101: .specs/features/acme-101-outra/\n- ACME-102: não encontrada\n"
    );
    assert_eq!(got.unresolved, 1);
}

#[test]
fn ctx_06_task_without_requirement() {
    let c = copy(SPEC, TASKS);
    let got = c.build(&task("T3"), &PT).unwrap();
    assert!(got.without_criterion);
    assert!(got.text.ends_with(
        "Pronto quando: revisado\nDepende de: nenhuma\n\nCritérios: sem critério vinculado\n"
    ));
    assert!(!c.build(&task("T2"), &PT).unwrap().without_criterion);
}

#[test]
fn targets_that_do_not_exist_have_their_own_code() {
    let c = copy(SPEC, TASKS);
    let code = |c: &Copy, t: &ContextTarget| c.build(t, &PT).unwrap_err().code();
    assert_eq!(code(&c, &task("T99")), "task_not_found");
    assert_eq!(code(&c, &criterion("TOK-99")), "criterion_not_found");
    fs::remove_file(c.dir.join("tasks.md")).unwrap();
    assert_eq!(code(&c, &task("T1")), "missing");
    fs::remove_file(c.dir.join("spec.md")).unwrap();
    assert_eq!(code(&c, &criterion("TOK-01")), "missing");
    let mut generic = copy(SPEC, TASKS);
    generic.preset = Preset::generic();
    assert_eq!(code(&generic, &task("T1")), "task_not_found");
    assert_eq!(code(&generic, &criterion("TOK-01")), "criterion_not_found");
}

#[test]
fn both_languages_have_the_same_shape() {
    let c = copy(SPEC, TASKS);
    for t in [
        ContextTarget::Spec,
        task("T2"),
        task("T3"),
        criterion("TOK-01"),
    ] {
        let pt = c.text(&t);
        let en = c.build(&t, &EN).unwrap().text;
        assert_eq!(pt.lines().count(), en.lines().count());
        assert!(en.contains("Repository: acme_gateway") && !en.contains("Repositório"));
    }
    let en = c.build(&task("T2"), &EN).unwrap().text;
    for part in [
        "Context of task T2 · ACME-142 Tokens de serviço\n\nRepository: acme_gateway\nBranch · worktree: ",
        "\nDepends on: T1 (done), T3 (pending), T9 (not found)\n\nCriteria:\n- TOK-01 (spec.md:9): ",
    ] {
        assert!(en.contains(part), "{en}");
    }
    assert!(
        c.build(&task("T3"), &EN)
            .unwrap()
            .text
            .contains("Criteria: no linked criterion")
    );
}

/// `path` without the verbatim prefix that `canonicalize` gives on Windows.
fn plain(path: &Path) -> String {
    let path = path.to_string_lossy();
    path.strip_prefix(r"\\?\").unwrap_or(&path).to_owned()
}

/// How many times `path` is in `text` in any form: verbatim, plain, with `\` or with `/`. The
/// verbatim form has the plain one inside it.
fn times(text: &str, path: &Path) -> usize {
    let slashes = |s: &str| s.replace('\\', "/");
    slashes(text).matches(&slashes(&plain(path))).count()
}

#[test]
fn ctx_02_absolute_path_only_when_asked_and_only_of_the_copy() {
    let tasks = TASKS.replace("o teste passa", "ver `/home/MARCA/outro.md` aqui");
    let c = copy(SPEC, &tasks);
    for t in [ContextTarget::Spec, task("T2"), criterion("TOK-01")] {
        let off = c.build(&t, &PT).unwrap();
        assert_eq!(times(&off.text, &c.root), 0, "{}", off.text);
        let on = c.build(&t, &PT_ABSOLUTE).unwrap();
        let line = format!("Pasta da cópia: {}\n", plain(&c.root));
        // The option adds one line and changes nothing else.
        assert_eq!(on.text.replacen(&line, "", 1), off.text);
        assert!(on.text.contains(&line) && !on.text.contains("MARCA"));
        assert_eq!(times(&on.text, &c.root), 1, "{}", on.text);
        assert_eq!(on.hidden, off.hidden);
        let before = on.text.split_once(&line).unwrap().0;
        let last = before.lines().last().unwrap();
        assert!(
            last.starts_with("Arquivo: ") || last.starts_with("Pasta: "),
            "{last}"
        );
    }
    // The copy's own path in the source is hidden too, in every form, with the option on or off.
    let c = copy(SPEC, TASKS);
    let verbatim = c.root.to_string_lossy().into_owned();
    for form in [verbatim, plain(&c.root), plain(&c.root).replace('\\', "/")] {
        let own = TASKS.replace("o teste passa", &format!("ver {form}/x.md"));
        assert_eq!(times(&own, &c.root), 1, "{own}");
        fs::write(c.dir.join("tasks.md"), own).unwrap();
        for (options, written) in [(PT, 0), (PT_ABSOLUTE, 1)] {
            let got = c.build(&task("T2"), &options).unwrap().text;
            assert_eq!(times(&got, &c.root), written, "{got}");
            assert!(got.contains("- ver [oculto: caminho local]\n"), "{got}");
        }
    }
}

/// Folders whose names have spaces: only knowing them tells where an unquoted path ends.
#[test]
fn ctx_03_known_folders_are_hidden_whole_with_the_option_on_or_off() {
    let mut c = copy(
        SPEC,
        &TASKS.replace("o teste passa", "ver /dados/Ana Maria Lima/MARCA/x.md aqui"),
    );
    c.places
        .push((LeakKind::Home, "/dados/Ana Maria Lima".to_owned()));
    for o in [PT, PT_ABSOLUTE] {
        let got = c.build(&task("T2"), &o).unwrap();
        // Without quotes nothing says where it ends: the rest of the line goes too.
        assert!(
            got.text.contains("- ver [oculto: caminho local]\n"),
            "{}",
            got.text
        );
        assert_eq!(got.hidden.len(), 1);
        assert_eq!(
            (got.hidden[0].kind, got.hidden[0].count),
            (HiddenKind::LocalPath, 1)
        );
    }
}

/// Finding of Cipher: the folders of a Windows machine, in another case and with other bars, with
/// and without quotes, in a title, an item and a listed reference.
#[test]
fn ctx_03_no_piece_of_a_windows_path_stays_in_the_preview() {
    let root = r"\\?\C:\Users\Zeta Maria Quux\Cliente Novo Sul";
    for (path, in_quotes) in [
        (r"c:\USERS\zeta maria quux\CLIENTE novo sul", false),
        (
            r"C:/Users\ZETA MARIA QUUX/Cliente Novo Sul\Plano Geral Dois",
            true,
        ),
        (r"C:\\Users\\Zeta Maria Quux\\Cliente Novo Sul\\x.md", false),
        (r"\\?\c:\users\Zeta Maria Quux\cliente Novo Sul", true),
        (r"D:\Zeta\Cliente Novo Sul\Plano Geral Dois", false),
    ] {
        let (text, want) = if in_quotes {
            (
                format!("ver `{path}` aqui"),
                "ver `[oculto: caminho local]` aqui",
            )
        } else {
            (format!("ver {path} aqui"), "ver [oculto: caminho local]")
        };
        let tasks = TASKS
            .replace("o teste passa", &text)
            .replace("T2: Negar o token expirado", &format!("T2: Negar, {text}"))
            .replace("[plano](plano.md#etapa-dois)", &format!("[x](<{path}>)"));
        let mut c = copy(SPEC, &tasks);
        let forms = inspect::forms(Path::new(root)).into_iter();
        c.places.extend(forms.map(|f| (LeakKind::Repository, f)));
        for t in [task("T2"), ContextTarget::Spec] {
            let off = c.build(&t, &PT).unwrap();
            let on = c.build(&t, &PT_ABSOLUTE).unwrap();
            let line = format!("Pasta da cópia: {}\n", plain(&c.root));
            assert_eq!(on.text.replacen(&line, "", 1), off.text);
            assert!(
                off.text.contains(&format!("Negar, {want}\n")),
                "{}",
                off.text
            );
            assert_eq!(times(&off.text, &c.root), 0);
            let low = off.text.to_lowercase();
            for name in ["zeta", "maria", "quux", "cliente", "novo", "sul", "geral"] {
                assert!(!low.contains(name), "{name} of {path}\n{}", off.text);
            }
        }
    }
}

#[test]
fn ctx_07_counts_references_out_of_the_worktree() {
    // In a listed reference, twice in free text, and in a title.
    let tasks = TASKS
        .replace("[plano](plano.md#etapa-dois)", "[x](../../../../b/x.md#s)")
        .replace(
            "o teste passa",
            "ver ../../../../b/x.md, e `../../b/y.rs:3`",
        )
        .replace("T2: Negar", "T2: ../../../../b/z.md Negar");
    let c = copy(SPEC, &tasks);
    let got = c.build(&task("T2"), &PT).unwrap();
    assert_eq!(got.outside_references, 3, "{}", got.text);
    assert!(!got.text.contains("../"), "{}", got.text);
    assert!(
        got.text
            .contains("- [oculto: caminho local]: fora da worktree, não lida\n")
    );
    // The next task of a spec is free text too, and there it is the only place.
    let got = c.build(&ContextTarget::Spec, &PT).unwrap();
    assert!(
        got.text
            .contains("Próxima tarefa: T2 · [oculto: caminho local]\n"),
        "{}",
        got.text
    );
    assert_eq!(got.outside_references, 1);
    assert_eq!(c.build(&task("T1"), &PT).unwrap().outside_references, 0);
}

#[test]
fn hidden_pieces_say_their_kind_in_the_language_of_the_app() {
    let secret = format!("ghp_{}", "a1B2c3D4e5F6g7H8");
    let tasks = TASKS.replace(
        "o teste passa",
        &format!("{secret} em `/home/x/y` e git@github.com:a/b.git"),
    );
    let c = copy(SPEC, &tasks);
    let pt = c.build(&task("T2"), &PT).unwrap();
    assert!(pt.text.contains(
        "- [oculto: segredo] em `[oculto: caminho local]` e [oculto: endereço de remoto]\n"
    ));
    let en = c.build(&task("T2"), &EN).unwrap();
    assert!(
        en.text
            .contains("- [hidden: secret] em `[hidden: local path]` e [hidden: remote address]\n")
    );
    assert_eq!(
        serde_json::to_value(&pt.hidden).unwrap(),
        serde_json::json!([
            { "kind": "secret", "count": 1 },
            { "kind": "localPath", "count": 1 },
            { "kind": "remoteUrl", "count": 1 },
        ])
    );
    // Without quotes the path takes the rest of the line along.
    let text = format!("{secret} em /home/x/y e git@github.com:a/b.git");
    let c = copy(SPEC, &TASKS.replace("o teste passa", &text));
    let got = c.build(&task("T2"), &PT).unwrap().text;
    assert!(
        got.contains("- [oculto: segredo] em [oculto: caminho local]\n"),
        "{got}"
    );
}

/// Values that must never be copied, all with `MARCA` in them, and the kind they count as.
fn markers() -> Vec<(String, HiddenKind)> {
    use HiddenKind::{LocalPath, RemoteUrl, Secret};
    let dash = "-----";
    [
        (format!("ghp_{}", "MARCAa1B2c3D4e5F6g7H8"), Secret),
        (format!("sk-{}", "MARCA-a1B2c3D4e5F6g7H8"), Secret),
        (format!("AKIA{}", "MARCA1B2C3D4E5F6"), Secret),
        ("senha: MARCA-1".to_owned(), Secret),
        ("API_KEY=MARCA".to_owned(), Secret),
        ("password=\"MARCA com espaço MARCA\"".to_owned(), Secret),
        ("Authorization: Bearer MARCA.abc1".to_owned(), Secret),
        (
            format!("{dash}BEGIN PRIVATE KEY{dash} MARCA abc MARCA"),
            Secret,
        ),
        ("https://u:MARCA@app.example/x".to_owned(), Secret),
        // An invisible character in the middle does not help a secret through.
        (format!("gh\u{200b}p_{}", "MARCAa1B2c3D4e5F6g7H8"), Secret),
        ("/home/MARCA/x.md".to_owned(), LocalPath),
        ("`/home/a b/MARCA c/x.md`".to_owned(), LocalPath),
        ("~/MARCA/x.md".to_owned(), LocalPath),
        ("C:\\Users\\MARCA Silva\\MARCA.md".to_owned(), LocalPath),
        ("\\\\servidor\\MARCA\\x".to_owned(), LocalPath),
        ("file:///MARCA/x.md".to_owned(), LocalPath),
        ("[x](/opt/MARCA/x.md)".to_owned(), LocalPath),
        ("git@github.com:MARCA/x.git".to_owned(), RemoteUrl),
        ("https://github.com/MARCA/x".to_owned(), RemoteUrl),
        ("[x](../../../../MARCA/x.md)".to_owned(), LocalPath),
        ("`../../MARCA/x.rs:3`".to_owned(), LocalPath),
        ("../../../../../MARCA/x".to_owned(), LocalPath),
        ("..\\..\\..\\..\\MARCA\\x.md".to_owned(), LocalPath),
    ]
    .into()
}

#[test]
fn no_marker_reaches_the_text_from_any_free_field() {
    for (value, kind) in markers() {
        let spec = format!(
            "# {value}\n\n**Status:** {value}\n\n1. QUANDO {value} ENTÃO nega <!-- TOK-01 -->\n   segue {value}\n"
        );
        let tasks = format!(
            "### Fase 1: {value}\n\n- [ ] T1: Fazer {value}\n- [x] T2: Outra {value}\n\n### T1: Fazer\n\n\
**What**: {value}\n**Onde**: {value}\n**Depende de**: T2, {value}\n**Requirement**: TOK-01, {value}\n\
**Pronto quando**: {value}\n- item {value}\n- outro {value}\n\n### T3: Só detalhe {value}\n\n**Depende de**: {value}\n"
        );
        for crlf in [false, true] {
            let eol = |s: &str| {
                if crlf {
                    s.replace('\n', "\r\n")
                } else {
                    s.to_owned()
                }
            };
            let mut c = copy(&eol(&spec), &eol(&tasks));
            c.branch = Some(format!("feat {value}"));
            for t in [
                ContextTarget::Spec,
                task("T1"),
                task("T3"),
                criterion("TOK-01"),
            ] {
                for o in [PT, PT_ABSOLUTE, EN] {
                    let got = c.build(&t, &o).unwrap();
                    // Neither the text nor any other field of the result.
                    let all = serde_json::to_string(&got).unwrap();
                    assert!(!all.contains("MARCA"), "{value} {t:?}\n{}", got.text);
                    assert!(
                        got.hidden.iter().any(|h| h.kind == kind && h.count > 0),
                        "{value} {t:?} {:?}\n{}",
                        got.hidden,
                        got.text
                    );
                }
            }
        }
    }
}

#[test]
fn ctx_07_nothing_of_another_copy_or_of_the_files_it_names() {
    let c = copy(SPEC, TASKS);
    let other = c.base.join("wt/b/.specs/features/acme-142-service-tokens");
    write(
        &other.join("spec.md"),
        &SPEC.replace("QUANDO", "OUTRA-COPIA"),
    );
    write(
        &other.join("tasks.md"),
        &TASKS.replace("Negar", "OUTRA-COPIA"),
    );
    write(&c.root.join(".env"), "AMBIENTE=OUTRA-COPIA\n");
    for t in [
        ContextTarget::Spec,
        task("T1"),
        task("T2"),
        criterion("TOK-01"),
    ] {
        let got = c.build(&t, &PT).unwrap();
        assert!(!got.text.contains("OUTRA-COPIA"));
        assert!(!got.text.contains("CONTEUDO-"), "{}", got.text);
        assert!(!got.text.contains("texto que não é copiado"));
        assert!(got.files.iter().all(|f| f.starts_with(".specs/")));
    }
}

#[cfg(unix)]
#[test]
fn ctx_07_links_out_of_the_copy_are_named_and_not_read() {
    use std::os::unix::fs::symlink;
    let c = copy(SPEC, TASKS);
    let away = c.base.join("fora");
    write(&away.join("spec.md"), &SPEC.replace("QUANDO", "DE-FORA"));
    write(&away.join("tasks.md"), &TASKS.replace("Negar", "DE-FORA"));
    write(&away.join("STATE.md"), "- **AD-001**: DE-FORA\n");
    write(&away.join("x.md"), "DE-FORA\n");
    symlink(away.join("x.md"), c.dir.join("link.md")).unwrap();
    let tasks = TASKS.replace("plano.md#etapa-dois", "link.md");
    fs::write(c.dir.join("tasks.md"), tasks).unwrap();
    let got = c.build(&task("T2"), &PT).unwrap();
    assert!(
        got.text.contains("- link.md: fora da worktree, não lida\n"),
        "{}",
        got.text
    );
    assert_eq!(got.outside_references, 1);

    for name in ["spec.md", "STATE.md"] {
        let at = if name == "spec.md" {
            c.dir.join(name)
        } else {
            c.root.join(".specs").join(name)
        };
        fs::remove_file(&at).unwrap();
        symlink(away.join(name), &at).unwrap();
    }
    let got = c.build(&task("T2"), &PT).unwrap();
    assert!(!got.text.contains("DE-FORA"));
    assert!(got.text.contains("- TOK-01: não encontrada\n"));
    assert!(
        got.text
            .contains(&format!("Não lido: {F}/spec.md (fora da worktree)\n"))
    );
    assert_eq!(got.unread[0].reason, "outside_worktree");
    let code = |t: &ContextTarget| c.build(t, &PT).unwrap_err().code();
    assert_eq!(code(&criterion("TOK-01")), "outside_worktree");
    fs::remove_file(c.dir.join("tasks.md")).unwrap();
    symlink(away.join("tasks.md"), c.dir.join("tasks.md")).unwrap();
    assert_eq!(code(&task("T2")), "outside_worktree");
    let spec = c.build(&ContextTarget::Spec, &PT).unwrap();
    assert!(!spec.text.contains("DE-FORA"), "{}", spec.text);
    assert!(spec.text.contains("Progresso: desconhecido\n"));
}

/// The folder that holds the specs is a link out of the copy, and the spec in it leads back in:
/// the spec is read, and the names next to it, which are not of this copy, are not even listed.
#[cfg(unix)]
#[test]
fn ctx_07_a_folder_of_specs_out_of_the_copy_is_not_listed() {
    use std::os::unix::fs::symlink;
    let c = copy(SPEC, &TASKS.replace("revisado", "ver ACME-101"));
    let features = c.root.join(".specs/features");
    let away = c.base.join("fora");
    fs::create_dir_all(&away).unwrap();
    fs::rename(&features, c.root.join("specs")).unwrap();
    symlink(&away, &features).unwrap();
    let name = "acme-142-service-tokens";
    symlink(c.root.join("specs").join(name), away.join(name)).unwrap();
    fs::create_dir_all(c.root.join("specs/acme-101-outra")).unwrap();
    symlink(
        c.root.join("specs/acme-101-outra"),
        away.join("acme-101-nome-de-fora"),
    )
    .unwrap();
    let got = c.build(&task("T3"), &PT).unwrap();
    assert!(got.text.contains("ACME-101: não encontrada\n"));
    assert!(!got.text.contains("nome-de-fora"), "{}", got.text);
}

/// What exists and is not a regular file is named as that, not as missing, and a named pipe does
/// not hold the preview (SKI-49).
#[cfg(unix)]
#[test]
fn ctx_07_what_is_not_a_file_is_named_and_not_read() {
    let c = copy(SPEC, &TASKS.replace("plano.md#etapa-dois", "notas.md#x"));
    fs::create_dir_all(c.dir.join("notas.md")).unwrap();
    fs::remove_file(c.dir.join("spec.md")).unwrap();
    let made = std::process::Command::new("mkfifo")
        .arg(c.dir.join("spec.md"))
        .status()
        .unwrap();
    assert!(made.success());
    let got = c.build(&task("T2"), &PT).unwrap();
    assert!(
        got.text.contains("- notas.md#x: não é um arquivo\n"),
        "{}",
        got.text
    );
    assert!(
        got.text
            .contains(&format!("Não lido: {F}/spec.md (não é um arquivo)\n")),
        "{}",
        got.text
    );
    assert_eq!(got.unread[0].reason, "special_file");
}

#[test]
fn ctx_05_version_follows_the_source() {
    let c = copy(SPEC, TASKS);
    let check = |c: &Copy, t: &ContextTarget, o: &ContextOptions, v: &str| {
        c.with(|src| freshness(src, t, o, v))
    };
    let t = task("T2");
    let first = c.build(&t, &PT).unwrap();
    assert_eq!(
        check(&c, &t, &PT, &first.version),
        ContextFreshness::Current
    );
    // Another option is another text: it was not the reviewed one.
    assert_eq!(
        check(&c, &t, &PT_ABSOLUTE, &first.version),
        ContextFreshness::Stale
    );

    let change = |path: &Path, from: &str, to: &str| {
        let before = fs::read_to_string(path).unwrap();
        assert!(before.contains(from));
        fs::write(path, before.replace(from, to)).unwrap();
        let got = check(&c, &t, &PT, &first.version);
        fs::write(path, before).unwrap();
        assert_eq!(
            check(&c, &t, &PT, &first.version),
            ContextFreshness::Current
        );
        got
    };
    let (spec, tasks) = (c.dir.join("spec.md"), c.dir.join("tasks.md"));
    assert_eq!(
        change(&tasks, "o teste passa", "outro"),
        ContextFreshness::Stale
    );
    assert_eq!(change(&spec, "nega", "recusa"), ContextFreshness::Stale);
    // A change that the text does not show, and one in the hidden part of it.
    assert_eq!(
        change(&spec, "TOK-02 -->", "TOK-07 -->"),
        ContextFreshness::Stale
    );
    assert_eq!(
        change(&tasks, "Sem critério", "Outro nome"),
        ContextFreshness::Stale
    );
    assert_eq!(
        change(&c.root.join(".specs/STATE.md"), "CONTEUDO", "OUTRO"),
        ContextFreshness::Stale
    );
    // A reference that stops resolving.
    assert_eq!(
        change(&c.root.join("src/auth.rs"), "\nb\n", "\n"),
        ContextFreshness::Stale
    );
    // The target is gone.
    assert_eq!(
        change(&tasks, "T2", "T8"),
        ContextFreshness::Unavailable {
            reason: "task_not_found".to_owned()
        }
    );
    // Another branch in the same folder.
    let mut moved = c;
    moved.branch = Some("main".to_owned());
    assert_eq!(
        check(&moved, &t, &PT, &first.version),
        ContextFreshness::Stale
    );
}

#[test]
fn building_changes_no_file() {
    let c = copy(SPEC, TASKS);
    let before = snapshot(&c.base);
    for t in [
        ContextTarget::Spec,
        task("T2"),
        task("T4"),
        criterion("TOK-01"),
    ] {
        let got = c.build(&t, &PT_ABSOLUTE).unwrap();
        c.with(|src| freshness(src, &t, &PT, &got.version));
    }
    assert!(!before.is_empty());
    assert_eq!(snapshot(&c.base), before);
}
