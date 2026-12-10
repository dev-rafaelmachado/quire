# Changelog

All notable changes to Quire. Versions follow [Semantic Versioning](https://semver.org/).
Release candidates are tagged `vX.Y.Z-rc.N` and built from the same `X.Y.Z` version: the
Windows installer accepts only numeric versions.

## v0.3.0

References, structure lint, history and export.

- **References you can follow:** requirement IDs, issue keys, `AD-xxx` decisions (defined in
  `.specs/STATE.md`) and `file:line` are links in the Ler view, the task chips, the
  `validation.md` table and the lesson sources. IDs resolve inside their own spec; a broken
  reference is marked with the reason. Alt+← / Alt+→ (and the mouse side buttons) go back and
  forward with the same tab and scroll.
- **From the criterion to the evidence:** "Onde … é citado" lists every use by file, and a
  criterion shows the tasks that cite it, their commits, its `validation.md` line and the gates
  that tested those commits, saying which link is missing.
- **Structure lint:** ten rules (duplicate or unknown IDs and dependencies, criteria without
  tasks or evidence, tasks without requirement or "Pronto quando", broken references, dead
  links, progress out of sync with `summary.md`), with severities set per preset, project or
  spec in `config.toml`. A problems panel per spec and error and warning counters in the list,
  updated within a second of a change.
- **`quire lint [path…]`** for scripts and CI: text or `--format json`, `--fail-on error|warning`,
  exit codes 0, 1, 2 and 3, no window, no index, no writes. A spec file that cannot be read
  is named and exits with 3 (the result is incomplete), never as a clean run. Releases carry a standalone Linux
  x86_64 `quire` binary that runs only the lint, without WebKit or GTK (glibc 2.35 or newer).
- **History:** the commits that touched a spec, any file as it was in a commit, line diffs
  between commits or against the disk, and the commit behind a task hash or a gate head.
  Read-only `git` with a closed list of subcommands, a timeout and cancellation.
- **Compare copies:** two worktrees of a spec side by side, file by file, from disk.
- **Export:** one self-contained HTML file (no script, no remote resource, diagrams and code
  embedded) or a PDF through the system print dialog, with a check for local paths in the
  text a reader sees and in the links (entities and URL encoding decoded) before anything is
  written.
- **Create a missing file:** a Markdown primary file the spec lacks gets a tab with "Create",
  which writes the preset's template by exclusive creation and opens it in Editar.
- **Fonts:** Inter and JetBrains Mono ship with the app, so the look no longer depends on the
  system fonts.
- **Outline:** the visible section is highlighted from the first render.

Known limits: a change only in `.specs/STATE.md` shows up at the next reconciliation of that
repository or with the rescan button; the history needs `git` on the `PATH`; the Windows
installer is still unsigned (see the README for the SmartScreen warning); WSL support is not
verified: the code ships, but this release was not tested on a machine with WSL.

## v0.2.0

Editing, search and the command palette.

- **Edit Markdown safely:** Ler / Editar / Dividir on every `.md` of a spec, with a CodeMirror
  editor, a live preview that scrolls along and Ctrl+S to save.
- **Atomic writes:** every save goes through a hidden temporary file, fsync and rename, and keeps
  the line endings, BOM, final newline, permissions and symlinks of the file. Read-only files
  and WSL mounts (DrvFs, 9p, `\\wsl$`), where the rename is not verified, stay read-only.
- **Unsaved changes are never dropped silently:** switching file, tab, mode, spec or opening the
  search asks first; closing the window too.
- **Agent conflicts:** when the file you edit changes on disk, Quire reloads it if you have no
  unsaved changes, and otherwise lets you reload, overwrite, save a copy or see the line diff.
- **Leftover temporary files** from a crash are found and removed only on request.
- **Full-text search** across every spec (accents and case ignored, prefix on the last word),
  grouped by spec and filtered by project, file or the open spec, straight to the section.
- **Command palette** (Ctrl+K): open a spec, switch tab or copy, change mode, save, search,
  switch theme.
- **Task checkboxes**, opt-in per project and off by default: only the character between the
  brackets changes.
- **English or Portuguese**, following the system language, with a selector in Preferences.
- **Windows:** the `quire` command works in `cmd` and PowerShell through a console helper
  installed by the MSI.

## v0.1.0

First release: a reader for spec-driven folders.

- Finds every `.specs/` below the configured folders, including worktrees that live elsewhere.
- One entry per spec, grouped by project and deduplicated across worktrees, with an
  "N versões" badge when copies differ.
- Tabs per file: GitHub-flavored Markdown with syntax highlighting and Mermaid, an outline,
  collapsible sections, `tasks.md` by phase, `gates.jsonl` and `lessons.jsonl` as tables.
- Live updates from disk in about a second, keeping the tab, scroll and collapsed sections,
  with a polling fallback where file events do not arrive (WSL).
- Opens from the terminal: `quire .`, `quire open ACME-142`, `quire open path/to/file`.
- Dark and light themes; no telemetry and no network.
