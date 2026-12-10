//! Templates of a preset's primary files and creation of a missing one (NEW-02, NEW-03; TD-36).
//!
//! A template holds only the title and the fixed section headings of `docs/spec-format.md`: no
//! invented content. Creating a file is the exclusive write of the v0.2 pipeline: it never
//! replaces a file that exists or appears meanwhile, and it is refused on file systems without a
//! verified atomic rename (TD-22). Only Markdown primary files of the preset can be created, only
//! inside an existing spec folder.

use std::collections::BTreeMap;
use std::path::Path;

use crate::fingerprint::Fingerprint;
use crate::preset::{Preset, PrimaryFiles};
use crate::write::{self, Expect, Fs, NoGuard, RealFs, WriteError};

const SPEC: &str = "# {key} — {title}

## Fontes

## Problema

## Objetivos

## Fora do escopo

## Premissas e perguntas em aberto

## Histórias de usuário

## Casos de borda

## Rastreabilidade de requisitos

## Critérios de sucesso
";

const DESIGN: &str = "# {key} — {title}
";

const TASKS: &str = "# {key} — {title}
";

const SUMMARY: &str = "# {key} — {title}

## Em uma frase

## Fases

<!-- progress:start -->
<!-- progress:end -->

## Onde parou

## Journal
";

const VALIDATION: &str = "# {key} — {title}

| ID | Resultado da spec | Evidência | Status |
| --- | --- | --- | --- |

## Sensor de discriminação

## Casos de borda

## Gates

## Não verificado
";

/// The built-in templates of the `exban` preset, by file name.
pub fn exban_templates() -> BTreeMap<String, String> {
    [
        ("spec.md", SPEC),
        ("design.md", DESIGN),
        ("tasks.md", TASKS),
        ("summary.md", SUMMARY),
        ("validation.md", VALIDATION),
    ]
    .into_iter()
    .map(|(n, t)| (n.to_owned(), t.to_owned()))
    .collect()
}

/// Markdown primary files of the preset that the folder lacks, in tab order (NEW-01). Presets
/// that read primary files by extension have none.
pub fn missing_files(preset: &Preset, files: &[String]) -> Vec<String> {
    match &preset.primary_files {
        PrimaryFiles::Names(names) => names
            .iter()
            .filter(|n| n.to_ascii_lowercase().ends_with(".md") && !files.contains(n))
            .cloned()
            .collect(),
        PrimaryFiles::Extensions(_) => vec![],
    }
}

/// `{key}` and `{title}` filled in.
pub fn render(template: &str, key: &str, title: &str) -> String {
    template.replace("{key}", key).replace("{title}", title)
}

/// The title of a spec: what follows the dash of the first heading of `spec.md` (`# KEY — Title`),
/// else the folder name without its key, in words.
pub fn spec_title(spec_md: Option<&str>, folder: &str, key: Option<&str>) -> String {
    if let Some(heading) = spec_md.and_then(|t| t.lines().find(|l| l.starts_with("# "))) {
        let h = heading.trim_start_matches('#').trim();
        let title = h
            .split_once(" — ")
            .or_else(|| h.split_once(" - "))
            .map_or(h, |(_, t)| t);
        if !title.trim().is_empty() {
            return title.trim().to_owned();
        }
    }
    let mut rest = folder;
    if let Some(k) = key {
        let k = k.to_ascii_lowercase();
        rest = rest
            .strip_prefix(k.as_str())
            .unwrap_or(rest)
            .trim_start_matches('-');
    }
    let words = rest.replace(['-', '_'], " ");
    if words.trim().is_empty() {
        folder.to_owned()
    } else {
        words.trim().to_owned()
    }
}

/// Whether `name` may be created in `dir` (NEW-03): one plain Markdown file name that is a
/// primary file of the preset and has a template, in a spec folder that exists.
pub fn creatable<'a>(dir: &Path, preset: &'a Preset, name: &str) -> Result<&'a str, WriteError> {
    let refuse = |why: &str| Err(WriteError::Refused(format!("{name}: {why}")));
    let mut parts = Path::new(name).components();
    let single = matches!(
        (parts.next(), parts.next()),
        (Some(std::path::Component::Normal(_)), None)
    );
    if !single || name.contains(['/', '\\']) {
        return refuse("not a file name of the spec folder");
    }
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".jsonl") {
        return refuse("gates.jsonl and lessons.jsonl are written by agents");
    }
    if !lower.ends_with(".md") {
        return refuse("only Markdown files can be created");
    }
    let primary =
        matches!(&preset.primary_files, PrimaryFiles::Names(n) if n.iter().any(|x| x == name));
    if !primary {
        return refuse("not a primary file of the preset");
    }
    let Some(template) = preset.templates.get(name) else {
        return refuse("the preset has no template for it");
    };
    if !dir.is_dir() {
        return refuse("the spec folder does not exist");
    }
    Ok(template)
}

/// Creates `name` in the spec folder `dir` from the preset's template, never over an existing
/// file (NEW-02). Returns the text written (LF line ends) and its fingerprint.
pub fn create_missing(
    worktree: &Path,
    dir: &Path,
    preset: &Preset,
    name: &str,
    key: &str,
    title: &str,
) -> Result<(String, Fingerprint), WriteError> {
    create_missing_with(&RealFs, worktree, dir, preset, name, key, title)
}

pub(crate) fn create_missing_with(
    fs: &dyn Fs,
    worktree: &Path,
    dir: &Path,
    preset: &Preset,
    name: &str,
    key: &str,
    title: &str,
) -> Result<(String, Fingerprint), WriteError> {
    let template = creatable(dir, preset, name)?;
    let target = dir.join(name);
    if target.exists() {
        return Err(WriteError::Conflict { disk: None });
    }
    let text = render(template, key, title);
    let fingerprint = write::save_with(
        fs,
        &target,
        text.as_bytes(),
        Expect::Absent,
        &write::Within {
            worktree,
            inner: &NoGuard,
        },
    )?;
    Ok((text, fingerprint))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs_kind::FsClass;

    fn folder() -> (tempfile::TempDir, std::path::PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(".specs")
            .join("features")
            .join("acme-9-tokens");
        std::fs::create_dir_all(&dir).unwrap();
        (tmp, dir)
    }

    #[test]
    fn creates_a_missing_file_from_the_template() {
        let (_tmp, dir) = folder();
        std::fs::write(dir.join("spec.md"), "# ACME-9 — Tokens de serviço\n").unwrap();
        let p = Preset::exban();
        let files = vec!["spec.md".to_owned()];
        assert_eq!(
            missing_files(&p, &files),
            ["design.md", "tasks.md", "summary.md", "validation.md"]
        );
        let title = spec_title(
            Some("# ACME-9 — Tokens de serviço\n"),
            "acme-9-tokens",
            Some("ACME-9"),
        );
        let (text, _) = create_missing(&dir, &dir, &p, "validation.md", "ACME-9", &title).unwrap();
        assert!(text.starts_with("# ACME-9 — Tokens de serviço\n"));
        assert!(text.contains("## Não verificado") && !text.contains('\r'));
        assert_eq!(
            std::fs::read_to_string(dir.join("validation.md")).unwrap(),
            text
        );
        assert!(missing_files(&Preset::generic(), &files).is_empty());
    }

    #[test]
    fn never_overwrites_and_refuses_what_is_not_a_primary_markdown_file() {
        let (_tmp, dir) = folder();
        // Created by someone else meanwhile: kept byte for byte.
        std::fs::write(dir.join("validation.md"), "do agente\n").unwrap();
        let p = Preset::exban();
        assert!(matches!(
            create_missing(&dir, &dir, &p, "validation.md", "K", "T"),
            Err(WriteError::Conflict { .. })
        ));
        assert_eq!(
            std::fs::read_to_string(dir.join("validation.md")).unwrap(),
            "do agente\n"
        );
        for name in [
            "gates.jsonl",
            "lessons.jsonl",
            "notes.md",
            "../x.md",
            "a/spec.md",
            "payload.json",
        ] {
            assert!(
                matches!(
                    create_missing(&dir, &dir, &p, name, "K", "T"),
                    Err(WriteError::Refused(_))
                ),
                "{name}"
            );
        }
        let new_folder = dir.parent().unwrap().join("acme-10-new");
        assert!(matches!(
            create_missing(&dir, &new_folder, &p, "spec.md", "K", "T"),
            Err(WriteError::Refused(_))
        ));
        assert!(!new_folder.exists());
        assert!(matches!(
            create_missing(&dir, &dir, &Preset::generic(), "spec.md", "K", "T"),
            Err(WriteError::Refused(_))
        ));
    }

    #[test]
    fn a_blocked_file_system_refuses_the_creation() {
        struct Blocked;
        impl Fs for Blocked {
            fn create_new(&self, path: &Path) -> std::io::Result<std::fs::File> {
                RealFs.create_new(path)
            }
            fn write_all(&self, file: &mut std::fs::File, bytes: &[u8]) -> std::io::Result<()> {
                RealFs.write_all(file, bytes)
            }
            fn set_permissions(
                &self,
                path: &Path,
                perm: std::fs::Permissions,
            ) -> std::io::Result<()> {
                RealFs.set_permissions(path, perm)
            }
            fn sync(&self, file: &std::fs::File) -> std::io::Result<()> {
                RealFs.sync(file)
            }
            fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
                RealFs.rename(from, to)
            }
            fn hard_link(&self, from: &Path, to: &Path) -> std::io::Result<()> {
                RealFs.hard_link(from, to)
            }
            fn sync_dir(&self, dir: &Path) -> std::io::Result<()> {
                RealFs.sync_dir(dir)
            }
            fn same_owner(&self, ours: &Path, theirs: &Path) -> std::io::Result<bool> {
                RealFs.same_owner(ours, theirs)
            }
            fn fs_class(&self, _: &Path) -> FsClass {
                FsClass::WslUnc
            }
        }
        let (_tmp, dir) = folder();
        let e = create_missing_with(&Blocked, &dir, &dir, &Preset::exban(), "spec.md", "K", "T")
            .unwrap_err();
        assert!(matches!(e, WriteError::UnreliableFs(_)), "{e:?}");
        assert!(!dir.join("spec.md").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_without_write_permission_creates_nothing() {
        use std::os::unix::fs::PermissionsExt;
        let (_tmp, dir) = folder();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let result = create_missing(&dir, &dir, &Preset::exban(), "spec.md", "K", "T");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(result.is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    }

    #[test]
    fn titles_come_from_the_heading_or_the_folder() {
        assert_eq!(
            spec_title(
                Some("# ACME-1 — Limite de taxa\n"),
                "acme-1-x",
                Some("ACME-1")
            ),
            "Limite de taxa"
        );
        assert_eq!(
            spec_title(None, "acme-170-rate-limit", Some("ACME-170")),
            "rate limit"
        );
        assert_eq!(spec_title(Some("sem título\n"), "notas", None), "notas");
    }
}
