# Changelog

All notable changes to Quire. Versions follow [Semantic Versioning](https://semver.org/).
Release candidates are tagged `vX.Y.Z-rc.N` and built from the same `X.Y.Z` version: the
Windows installer accepts only numeric versions.

## v0.4.2

- **Copy the context (SKI-44):** "Copiar contexto", in the panel of a task and in the status
  strip of a spec, opens a preview of the finished text: the criteria, dependencies and references
  of a task, or the status, progress, next task and requirements of a spec, with paths relative
  to the copy. Nothing reaches the clipboard until
  "Copiar", and what is copied is exactly the text on screen. Secrets and local paths Quire
  recognizes are already hidden in the preview, counted by kind and never shown; the absolute
  path of the copy is included only if you turn it on, in that preview. If the source changes,
  the preview says so and has to be refreshed before it can be copied. If the clipboard refuses,
  the text stays selected for a manual copy. Nothing outside the worktree is read.
- **Requirements in the comparison of copies (SKI-55):** the comparison of two copies shows, above
  the files, "Requisitos": the ids of `spec.md` that are changed, new or removed in the second
  copy, with counts, each in its own list. A criterion counts as changed when its text differs
  after line ends, repeated spaces and the list number are ignored; moving it is not a change,
  and a renumbered id is one removed and one new. An id that appears twice in a copy is listed as
  "Não comparados" with the copy that repeats it, and is not counted. Choosing an item (mouse or
  keyboard; arrows, Home and End move inside the list) opens the line diff of `spec.md` at that
  criterion. When nothing changed by requirement the summary says so and never that the copies
  are equal: it says "O spec.md é igual nas duas" only when the text is the same, notes when the
  difference is only in spaces, blank lines or the order of the criteria, and warns "Há mudanças
  fora dos requisitos" when other lines changed, with "Ver spec.md". When a side cannot be read
  the summary gives the reason instead of a list, naming the branch: no `spec.md`, one that
  points outside the worktree (not followed), or one that cannot be read; a `spec.md` with no ids
  says so. The file list and the line diff stay. It only reads, in the two worktrees.
- **Paths are hidden whole in the context:** a Windows folder is recognized in any case and with
  any mix of `/` and `\`. A path without quotes is hidden to the end of its line, with the words
  after it, because a name may have spaces; write it between quotes or backticks to keep them.
- **Known limit, the filter of the context:** it recognizes known formats and names. A secret
  with neither, the second line of a path broken in two and the addresses of ordinary sites pass.
  Read the text before copying.
- **`quire status` (experimental):** prints what the app knows about each spec under the folders
  you give, as text or JSON, without a window: copies, header status, progress, next task, last
  gate, lint counts, why it needs you and what could not be told. `--spec` adds the tasks and the
  requirements of one spec. It reads neither the index nor what you marked as seen, writes
  nothing and includes no text of the documents. Neither it, `quire mcp` nor `quire lint` runs
  `git`; they read a `.git` only when all of it is under the folders given, else the project has
  the name of its folder and the branch is unknown (`git-not-followed`).
- **`quire mcp` (experimental):** a read-only server for a local agent, over standard input and
  output, with two tools, `quire_status` and `quire_lint`. The folders are fixed when it starts
  (another folder put in the place of one is refused) and the tools take no path. Quire uses no network, but the connected agent may send what it
  receives to its model provider: read the README before you turn it on.
- **Both work in the standalone Linux binary** and in the Windows console helper. To open a
  folder that is called `status` or `mcp`, write `quire ./status`.
- **Structure problems while you edit:** in Editar and Dividir, each line with a problem has an
  icon beside it and an underline, with the message on hover. F8 and Shift+F8 go from one to the
  next, open the message and say it to a screen reader. The editing bar counts the errors and
  warnings of the copy and opens a list that takes the cursor to each one, in other files too.
  The check reads the files on disk: it runs when you save and when a file changes, never while
  you type. Until you save, the result is marked as out of date, the marks follow the text and an
  item whose line you deleted cannot be opened. Nothing is written or sent by it.
- **The outline in Dividir:** "Neste arquivo", over the preview, goes to a section.
- **Folders that lead out of the project (SKI-51):** the scan, the structure check, the watcher
  and the notice of leftover temporary files now open a spec folder and prove it is inside the
  project before listing it. One that leads outside, through a symbolic link or a junction, is
  not listed, and the app and `quire lint` name that folder and why, never what is behind it.
  Removing a leftover temporary file checks again, on the click, that the folder and the file
  are the ones that were listed. Links to a folder of the same project keep working.
  On Linux a file that takes the place of the temporary one before the last check is not removed:
  it gets its name back or, if that fails or the app stops halfway, stays as
  `.removing.quire-…tmp`. The notice shows such a file without a Remove button, because it may be
  yours. A file system without a rename that never replaces (NFS, for example) refuses the
  removal. The reason of a watch that failed no longer names a folder outside the project. Where
  it polls, Quire now reads the folders itself in the same way, at every interval; the limit that
  is left with system events is in the README, under "Watching".
- **Structure problems in plain words (SKI-49):** the panel and `quire lint` say why a link or a
  reference does not work instead of showing a code. With `--format json` the code is still in
  `params.reason`; a target that is a folder or a special file now has the code `not_a_file`
  instead of `missing_file`.
- **Windows, a project in a network or WSL folder:** its path in the form people write
  (`\\server\share\...`) is now recognized as a local path, also when its names have spaces, by the
  check of the HTML export and by the filter of the context, which also writes it in that form.
- **Special files (SKI-49):** a named pipe, socket or device in a spec folder is never opened,
  and the app says it was not read. `quire lint` names it and exits with 3.
- **Windows, the local state (SKI-50):** Quire now checks every folder from the root of the disk
  down to `user-state`, by the access it really gives other accounts (allow and deny entries
  together), and keeps them open while it runs so none can be replaced. A folder another account
  could delete, rename, redirect or replace, a link on the way, a network, mapped, removable or
  substituted drive, and a permission that cannot be evaluated are refused: nothing is written,
  the app works without remembering what you saw, and the status bar says why. A `QUIRE_INDEX`
  on a data drive or in a folder made by hand at the root of a drive may now be refused: use a
  folder of your profile.
- **Windows, an old `seen.sqlite`:** a database left in WAL mode by an older version is made
  private together with its `-wal`, `-shm` and `-journal` files before any of them is opened,
  and upgraded in one step that an interruption does not lose.
- **Windows is tested only in CI:** OneDrive and other real synchronization, a managed corporate
  profile and a second real account were not tested.
- **Narrow and zoomed windows:** at 960 px, also with a zoom of 150%, the icons at the right of
  the header stay whole. Asking for the notices opens the panel, which has one close button, and
  Esc closes it and gives the focus back. Each notice about `config.toml` takes fewer lines.
  "Compare the two" keeps its distance from the status bar.
- **The list of copies in a small or zoomed window:** it stays inside the window, also when the
  size or the zoom changes while it is open. With many copies only the list scrolls; the title
  and the buttons stay in view.
- **Long names in the header:** the branch is cut before the project, also while two copies are
  compared, and the hint has both names in full.
- **Zoom in the status bar:** "Zoom N%" stays while the zoom is not 100%.
- **One count of versions:** the header and the queue now count different contents, not copies,
  and use the same words ("2 versions across 3 copies").
- **Queue:** every row that opens something ends with an arrow. Disabled buttons are easier to
  read in both themes. The notice "No spec found for …" leaves when you close it or go somewhere
  else, when the queue changes or when a new request arrives.
- **Half the `git` processes after a save:** the check of the configuration that v0.4.1 added
  before each `git` call doubled the processes of every refresh of the list. The folders, the
  branch and the address of `origin` now come with fewer calls, so a refresh starts as many as
  in v0.4.0. The check still runs right before each call.
- **Known limit, a repository whose own configuration includes another file:** with `include` or
  `includeIf` in its `.git/config`, since v0.4.1, the history is not read, the project takes the
  name of the folder and only the worktrees inside the folders you added are shown.

## v0.4.1

Fixes for the history and the queue.

- **History runs no configured program:** the history no longer runs repository-configured
  programs. The signature check is off, so a signed commit also shows its right hash in the
  list and in the detail. Every `git` call of the app, the discovery of
  repositories and worktrees included, now starts from the same protected settings.
- **History downloads nothing:** in a partial clone, reading the history no longer makes `git`
  fetch missing content from the remote. The screen says which content is not on this machine
  and how to bring it, and still shows the rest of the commit. This needs a `git` that can turn
  the download off: 2.45.1 or newer, or a maintenance release from 2.39.4, 2.40.2, 2.41.1,
  2.42.2, 2.43.4 or 2.44.1 on. With any other, the history of a partial clone is not read and
  the screen says which version it needs. Complete clones are not affected.
- **Known limit, renames in a partial clone:** a rename that cannot be confirmed without the
  content that was left out shows as a deleted and an added file.
- **The queue keeps the focus on a task whose line moved:** after you open such a task and come
  back with Alt+←, the row is still selected and Enter works at once.
- **README:** a new opening that says what Quire is for.

## v0.4.0

What needs you, what changed since you saw it, the keyboard and the zoom.

- **"Precisa de mim":** the home screen lists what waits for you, by project and spec: a failed
  gate, an unreadable file, a structure error, a blocker, a task awaiting you, copies that
  diverge, a task done without a gate and a file changed since you saw it. Each row says why
  and when, opens on the spot (a gate on its line, a change on its diff) and leaves the queue
  only when its cause goes away. Filters by project and kind, arrows, Enter and Alt+Home. A row
  is checked again when you open it, a task under "Esperando outra coisa" too (it opens on the
  line where the task is now): if its cause went away, a copy is gone or the copies are the
  same again, nothing opens, the queue is refreshed and you stay in it. With three or more
  versions, you pick the two to compare.
- **Seen and skip from the queue:** V marks a changed file as seen and P skips a row for now,
  also by button, with undo and the focus kept on the list. A row that seeing does not clear
  says what clears it. Skipped rows sit in "Pulados (N)" and come back when something new
  happens in them or when Quire opens again; nothing about them is saved.
- **What changed since you saw it:** Quire keeps the version of each file you saw and marks
  the specs and files changed since then, with the line diff against that version, no commit
  needed. The "Visto" menu marks a spec as not seen or a project as seen, with undo. The first
  scan counts what it finds as seen (fingerprint only, no text), so a new install does not call
  everything new; files that show up later start unseen.
- **Pick up where you left off:** "Continuar" and the recent specs above the queue, with copy
  and tab. Preferences → "Ao abrir" chooses the home screen, the last spec or nothing, and how
  many recents to show; `quire open` still comes first and a copy that is gone is never opened
  on its own.
- **Status strip:** under the spec header, the progress, the next task, the last gate and the
  problem count, each one a link, with history, export and "seen" in a "···" menu. "No gate
  recorded" and "unreadable gates" are told apart.
- **Tasks:** "Ir para a próxima", phases found and complete phases collapsed, a skeleton and a
  retry while the tasks or the gates load, and the tasks still shown when `gates.jsonl` cannot
  be read.
- **Keyboard:** the sidebar is one tab stop with arrows, Home/End and Enter; the queue and the
  tasks too (Space checks a task when checking is on, N goes to the next one); spec tabs and
  segmented controls use roving focus with Ctrl+1…5 and Ctrl+[ / Ctrl+]. `?` (or the palette)
  opens a sheet with every shortcut by area, from one catalog. AltGr characters are left to the
  page.
- **One search field:** the field at the top opens the palette, which shows content snippets
  grouped by spec from the third letter. A result is checked again in its copy before opening.
- **Zoom:** 80% to 200% with Ctrl+=, Ctrl+- and Ctrl+0 or in Preferences, kept between
  sessions. Below 1100 CSS px of window width the right column becomes a panel
  (Ctrl+Shift+B), and below 800 the sidebar becomes a drawer (Ctrl+B); both keep the focus
  inside and close with Esc.
- **Links out of the worktree:** a symbolic link that leads outside the worktree shows where it
  goes and is not read until you open its destination for reading or allow editing (Markdown
  only), one link at a time and only while it points to the same file. Search, the queue,
  "seen" and the export leave these files out; a broken link is never followed. A link
  pointed elsewhere while a file is being read is not read, also when copies are indexed or
  compared. The evidence chain, the lines under "Referenciado em", the lint and the history
  comparison with the disk read these files the same way. Named pipes, sockets and devices
  are never read and never make a read wait, and the history lists new files as the scan does.
  A save checks the file it is about to replace by the same reading, so a link swapped during
  the save is refused, not compared.
- **Local state:** a `user-state/` folder next to the index cache keeps the recents, filters,
  collapsed groups and columns, the zoom and what you saw, with sizes, limits and "Esquecer" in
  Preferences → "Estado local". Quire does not send your local state over the network. Keep the
  cache on a private, unsynced local drive if the copies of your specs must stay on this device:
  a folder synced by OneDrive or a redirected `%APPDATA%` is not detected.
  - On Windows the folder and its files, including ones already there and SQLite's journal,
    get an access list for your user alone instead of the permissions of the folder above; if
    that cannot be set, the state is not written and the status bar says so.
  - On Windows a location other accounts control is refused, with nothing written and a
    warning in the status bar: the folder of the cache (or an existing `user-state` folder) owned
    by another account or letting one create, delete or rename what is in it or change its
    permissions, or a file of the state owned by another account. An existing `seen.sqlite`
    that cannot be made private is left untouched (not opened, upgraded or started over). The
    check is strict: a managed profile, a group that can change the folder or a delegated owner
    can make it refuse a folder that is in fact safe, and then no copies of the text are kept.
- **Custom cache location:** a `QUIRE_INDEX` whose real location (links followed) is inside a git
  repository or worktree is refused at startup, so the local copies of the specs you read cannot
  be committed by accident. On Windows a custom cache must also be inside your user profile,
  like the default location.
- **Watcher at start:** the status bar no longer shows "Watcher desligado" when the first scan
  ends after the watcher started, and says why when the watcher cannot read the index.
- **Preset name:** the structured built-in preset is now called `sdd`. A `config.toml` that
  still uses the old name keeps working (it is accepted as an alias), and saving from
  Preferences writes `sdd`. The problems panel and `quire lint` point to the entry to change
  without repeating the old name.
- **Preset inheritance:** a preset is built after the preset it extends, whatever their names or
  order in the file, so a derived preset gets the configured base (under either name of `sdd`)
  instead of the built-in one; a cycle of `extends` is reported with its line.
- **Visual:** stronger control edges, 24 px targets, an error color always paired with an icon
  and a word, and the app's own tooltips.

Known limits: skipped rows and link choices last only while the app runs; a file that only
loses its read permission (no other change) keeps its last reading until it changes again; the
Windows installer is still unsigned and WSL support is still not verified.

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
