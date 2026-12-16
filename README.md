# Quire

**Quire shows which of your specs need you, and what changed since you last saw them, across repositories and git worktrees.**

Coding agents write faster than you can read. Point Quire at your project folders and it gathers the `.specs/` folders below them in one local app. A failed gate, a structure error (with the `sdd` preset), a blocker, diverging copies or a file changed since you saw it show up in a single queue, each with its reason. Read and safely edit the Markdown, follow a requirement to the commits and gates that back it (with the `sdd` preset), and run `quire lint` in CI. Your files are the source of truth. Quire sends nothing over the network and needs no account or AI key. Open source (MIT).

> A quire is a gathering of folded sheets bound together. A spec folder is the same thing: `spec`, `design`, `tasks`, `summary` and friends, read as one unit.

**Status:** v0.4, a desktop app (Tauri 2) for Linux and Windows.

## What it does

- **Shows what needs you.** The home screen "Needs me" lists, by project and spec, what waits for you: a failed gate, a file it cannot read, a structure error, a blocker, a task waiting for you, copies that diverge, a task done without a gate, a file changed since you saw it. Each row says why and opens on the spot (a gate on its line, a change on its diff). Filter by project and kind; mark a changed file as seen or skip a row for now (V and P), with undo. A row leaves the queue only when its cause goes away; a skipped one comes back when something new happens in it or the next time Quire opens.
- **Shows what changed since you saw it.** Quire remembers the version of each file you saw and marks the specs and files changed since then, with the line diff against that version, no commit needed. The "Seen" menu marks a spec as not seen or a whole project as seen.
- **Picks up where you left off.** "Continue" and the recent specs on the home screen, each with its copy and tab; Preferences can reopen the last spec. A copy that is gone is never opened on its own.
- **Tells the state of a spec at a glance.** A status strip under the header: progress, the next task, the last gate and the problem count, each one a link.
- **Works from the keyboard.** The sidebar, the queue and the tasks move with the arrows, Space checks a task (when checking is on), and `?` shows every shortcut. One search field at the top for specs and text.
- **Zooms.** 80% to 200% (Ctrl+=, Ctrl+-, Ctrl+0 or Preferences), kept between sessions. On a narrow or zoomed window, the right column becomes a panel and the sidebar a drawer.
- **Keeps links out of the worktree closed.** A symbolic link that leads outside the worktree shows where it goes and is not read until you open its destination for reading, or allow editing of a Markdown destination, one link at a time. The choice lasts while the app runs and while the link points to the same file. Search, the queue, "seen" and the export leave these files out.
- **Finds your specs.** Point Quire at one or more folders; it finds every `.specs/` below them (respecting `.gitignore`, skipping `node_modules`, `target`, `dist`), and also the worktrees of those repositories that live elsewhere.
- **One entry per spec.** Specs are grouped by project (git repository) and deduplicated across worktrees. When copies differ you get an "N versões" badge and can switch the copy you read.
- **Reads each file properly.** Tabs per file, GitHub-flavored markdown with syntax highlighting and Mermaid, an outline and collapsible sections, `tasks.md` by phase with dependencies, `gates.jsonl` and `lessons.jsonl` as read-only tables.
- **Stays live.** Edits made by agents or editors show up in about a second, without losing your tab, scroll position or collapsed sections.
- **Edits Markdown safely.** Ler / Editar / Dividir on every `.md` of a spec: a CodeMirror editor with a live preview that scrolls along, Ctrl+S to save. See "Writing: guarantees and limits" below.
- **Notices the agent.** When an agent changes the file you are editing, Quire reloads it if you have no unsaved changes, and otherwise warns you and lets you reload, overwrite, save a copy or look at the line diff.
- **Searches every spec.** Full-text search (accents and case ignored, prefix on the last word) grouped by spec, filtered by project, file or the open spec, straight to the section.
- **Command palette.** Ctrl+K anywhere, or the search field at the top: open a spec, switch tab or copy, change mode, save, search (`/` + words), switch theme.
- **Checks tasks, if you want.** Per project and off by default, the `tasks.md` tab can check and uncheck tasks; only the character between the brackets changes.
- **Copies the context of a task or spec.** A preview of the exact text, with the recognized secrets and local paths already hidden, before anything reaches the clipboard. See "Copying the context" below.
- **Follows references.** Requirement IDs, issue keys, `AD-xxx` decisions and `file:line` are links: from a task to its criterion, from a criterion to the tasks, commits, validation line and gates that back it, and back again with Alt+← / Alt+→. See "References" below.
- **Checks the structure.** A lint panel per spec (duplicate or unknown IDs, criteria without tasks, broken references, dead links, progress out of sync…), live as files change, marked on their lines in the editor (F8 goes to the next), and `quire lint` for CI.
- **Answers scripts and agents.** `quire status` prints what the app knows about each spec, as text or JSON, and `quire mcp` offers the same, read-only, to a local agent. Both are experimental. See "State for scripts and agents" below.
- **Shows the history.** The commits that touched a spec folder, any file as it was in a commit, line diffs between commits or against the disk, and the commit behind a task hash or a gate. Read-only, through your `git`.
- **Compares copies.** Two worktrees of the same spec side by side: which files are equal, different or only in one, and the line diff, read from disk.
- **Exports.** A spec to one self-contained HTML file (no script, nothing from the internet) or to PDF through the system print dialog, after a check for paths of your machine in the text.
- **Creates a missing file.** A primary file the spec lacks (say `validation.md`) gets a tab with "Create", which writes the preset's template and never replaces a file.
- **Opens from the terminal.** `quire .`, `quire open ACME-142`, `quire open path/to/spec/tasks.md`.
- **English or Portuguese.** Follows the system language (English for anything else); change it in Preferences.

Everything comes from disk: Quire keeps no state of its own except a disposable index cache and a small local state (below), and sends nothing over the network. It writes to your specs only when you ask: Save, a choice in the conflict or unsaved-changes dialog, a task checkbox you turned on, or "Create" on a missing file. The lint, the references and the history never write.

## Writing: guarantees and limits

- **Never in place.** A save writes a hidden temporary file next to the original, flushes it to disk, renames it over the original and flushes the folder. A failure at any step leaves the original untouched and removes the temporary file. A crash in between can leave a `.<name>.quire-<pid>-<n>.tmp` file: Quire shows it on the spec with a Remove button and never deletes it on its own (a `git add -A` would pick it up). Remove deletes only the file that was listed: on Linux and macOS it is renamed first to a random `.removing.quire-…tmp` name and checked again. If another file had taken its place, that file normally gets its name back. If it cannot, or if Quire stops halfway, it stays in the folder under the `.removing.quire-…tmp` name: Quire shows it in the same notice without a Remove button and refuses to delete it, because it may be yours; check it and rename it yourself. A very short gap remains between the last check and the removal: a file or link of the same folder that another program puts under that random name in that instant is removed. On a file system without a rename that never replaces (NFS, for example) the removal is refused.
- **Same bytes as before.** Line endings (LF or CRLF), a UTF-8 BOM and the presence or absence of a final newline are kept, so `git diff` shows only the lines you changed. A file that mixes line endings is normalized to the most used one, after you confirm. Permissions are kept; read-only files and files of another user are never overwritten (you get "Save as a copy"); a symbolic link stays a link and its target gets the content.
- **No silent overwrite.** A save compares the disk with what you loaded (size and hash of the raw bytes, not the modification time), right before writing the temporary file and again right before the rename. If the file changed, nothing is written and you choose. Between that last check and the rename there is a window of microseconds in which another program's write would be replaced; agents do not honor any lock, so it cannot be closed, only kept that small.
- **No autosave, no drafts.** Unsaved text lives only in memory, with its undo history; leaving a file, switching copies, closing the window or a `quire open` asks Save / Discard / Cancel first. A crash loses unsaved changes; Quire does not keep drafts anywhere.
- **Where it does not write.** Only `.md` files are editable: `gates.jsonl` and `lessons.jsonl` stay read-only, and so does any file above 2 MB, not in UTF-8 or binary. On `\\wsl$` / `\\wsl.localhost` (Windows reaching into WSL), on DrvFs (`/mnt/c` inside WSL) and on other 9p mounts, editing is off until an atomic rename is verified there; a mapped drive pointing to `\\wsl$` is not recognized and is treated as a local disk.
- **One copy at a time.** Edits go to the copy on screen (the bar says which branch and worktree) and never spread to the other worktrees.
- **Creating a file.** "Create `<file>`" exists only for the Markdown primary files of the preset that the copy lacks; it writes the preset's template (title and fixed section headings, `{key}` and `{title}` filled in) by exclusive creation. If the file appeared in the meantime (an agent wrote it), nothing is written and the tab shows the file on disk. It is off where editing is off, and it never creates `gates.jsonl`, `lessons.jsonl` or a new spec folder.

## References

With the `sdd` preset, Quire knows four kinds of reference: requirement IDs (`AUTH-01`, defined by the `<!-- AUTH-01 -->` mark of a criterion), issue keys (`ACME-142`), decisions (`AD-001`, defined in the repository's `.specs/STATE.md`) and `file:line` (`src/catalog.rs:12`). The `generic` preset knows only `file:line` and links.

- **Scope.** An ID resolves only inside the same copy of the spec, so `TOK-01` of two specs never mix; a decision resolves in the `STATE.md` of the copy's repository; a `file:line` resolves under the repository root and never outside it.
- **Click to go.** A resolved reference opens its target: the criterion, the line of a spec file, or, for code, a menu to open it in the default application or copy `path:line`. A broken one (undefined ID, missing file, line past the end) is marked and says why; it does not navigate.
- **Where is it cited.** The ID chips and "Specs que citam" list every use, by file (spec → tasks → validation → lessons → others), with the line. From a criterion, "Da spec à evidência" shows the tasks that cite it, their commits, the `validation.md` line and the gates that tested those commits, and says which link is missing.
- **Back and forward.** Alt+← and Alt+→, the mouse side buttons or the arrows at the top return to where you were, with the same tab and scroll.

Plain text never counts: `TD-07` in a sentence is not a reference unless it is a requirement of that spec. A change only in `.specs/STATE.md` is picked up at the next reconciliation of a spec of that repository or by the rescan button, because the watcher does not watch that file.

## Copying the context

"Copiar contexto" in the panel of a task, or its icon in the status strip of a spec, builds a text you can paste in a conversation, a review or an agent: for a task, its title, when it is done, what it depends on, its criteria and where its references lead (files, decisions, other specs); for a spec, the status, the progress, the next task and the ids of its requirements. Both name the repository, the branch and the file or folder, with paths relative to the copy. A task with no requirement says "sem critério vinculado", and a file that could not be read shows as unknown.

A preview always comes first, and opening it copies nothing. "Copiar" writes exactly the text on screen, as plain text; cancelling keeps what the clipboard had. If a file behind the text changes while the preview is open, it is marked out of date and you refresh and review it before copying. If the system refuses the clipboard, the text stays selected so you can copy it by hand. Quire does not read the clipboard, and sends and runs nothing.

**What is hidden.** Secrets, local paths and addresses of Git remotes are replaced in the text by a marker, and the preview counts them by kind without showing them: private keys, tokens with a known format (AWS, GitHub, GitLab, Slack, Stripe, Google, npm and others), JWTs, credentials in an address or a header, values next to names such as `password=` or `token=`, long random strings, and local paths, of your machine or another. A path between quotes or backticks is hidden up to the closing one. Without them nothing says where a name with spaces ends, so the rest of the line is hidden too. "Incluir caminho absoluto" adds the folder of the copy and is off every time the preview opens.

**What is not.** The filter recognizes formats and names; it does not understand the text. A secret written as an ordinary word, a hash in lowercase, the second line of a path broken in two, a path inside the address of an ordinary site or with each `/` escaped (`\/srv\/x`) outside the folders Quire knows, and the address itself all pass. So does what follows a `'` that looks like the closing one but is part of a name (`'C:\a\The Boss' Files`, never closed) or a `"`, `<`, `>`, `|` or backtick in a Linux name. A short Windows name (`C:\PROGRA~1`) is hidden as a path, but the export check does not recognize it as the folder it stands for. Read the text before you copy it: other programs and the clipboard history can read it afterwards.

## Lint

The problems panel (the counters next to the spec's header and in the list) shows each problem with its severity, rule, message and `file:line`; a click opens the file on the line. It reruns for one spec within a second of a change, in the app or outside. Rules and default severities:

| Rule | Default | Fires when |
| --- | --- | --- |
| `duplicate-id` | error | an ID is defined twice in `spec.md` |
| `unknown-id` | error | `**Requirement**` or the first column of `validation.md` cites an ID the spec does not define |
| `unknown-dependency` | error | `**Depende de**` names a task that does not exist |
| `criterion-without-task` | warning | no task cites a criterion |
| `task-without-requirement` | warning | a task section has no `**Requirement**` |
| `task-without-done-when` | warning | a task section has no `**Pronto quando**` |
| `broken-reference` | warning | an `AD-xxx` without definition, or a `file:line` to a missing file or past its end |
| `dead-link` | warning | a relative link to a missing file or anchor |
| `progress-mismatch` | warning | the progress table of `summary.md` differs from `tasks.md` |
| `criterion-without-evidence` | info | a criterion has no line in `validation.md`, when that file exists |

A rule that needs a structure the spec does not have stays quiet: no `tasks.md`, no task rules; no `validation.md`, no evidence rule; the `generic` preset runs only `dead-link` and `broken-reference`. Severities (`error`, `warning`, `info`, `off`) are set in `config.toml`, the later scope winning:

```toml
[presets.sdd.lint]
criterion-without-evidence = "off"

[projects."acme_gateway".lint]
progress-mismatch = "error"

[projects."acme_gateway".lint.specs."acme-142-service-tokens"]
dead-link = "off"
```

An unknown rule or level is reported as a warning of the lint and ignored; it never breaks the file. `quire lint` (see "Use") applies the same rules from the command line, and the standalone binary runs it in CI.

## History

"Histórico" in a spec lists the commits that touched its folder from the copy's `HEAD`, 50 per page. Open any file as it was in a commit (read-only, rendered as in Ler), compare two commits or a commit with the disk, line by line. A task hash in the tasks tab and the `head` of a gate open their commit.

It needs `git` on the `PATH`; without it, or outside a repository, the panel says so and the rest of the app works. Quire runs only read subcommands from a fixed list, with no pager, editor, credential prompt, external diff, `textconv`, `fsmonitor`, signature check or optional locks, and never anything that writes to the repository or its index; a slow `git` is stopped after 5 seconds and you can retry.

**Partial clones.** In a clone made with `--filter`, `git` normally downloads missing content on demand. Quire never lets it. With a `git` that can turn the download off (2.45.1 or newer, or a maintenance release from 2.39.4, 2.40.2, 2.41.1, 2.42.2, 2.43.4 or 2.44.1 on), the history shows what is on your machine, and where a version is not, it says so instead of showing an empty file. A rename it cannot confirm without that content shows as a deleted and an added file. To bring the content, open the commit with `git` in a terminal and try again. With any other `git`, or one whose version it cannot read, Quire does not read the history of a partial clone: the panel names the version it needs and the one it found, and the rest of the app works. The same happens when it cannot tell whether the clone is complete. A complete clone is read with any of these versions.

**Configuration that includes another file.** When the repository's own `.git/config` has an `include` or an `includeIf`, Quire does not follow it, because the included file could change what `git` runs or downloads. The history of that repository is not read, its project takes the name of the folder, and only the worktrees inside the folders you added are shown. Specs, editing and the rest of the app work. Quire never reads your personal `~/.gitconfig`, so an include there changes nothing.

**Comparing copies.** When a spec has divergent copies, the copy picker offers "Comparar com a aberta": the files of both folders (equal, different, only in one) and the line diff of each. It reads the disk, so unsaved edits are not included, and it does not need `git`. Above the files, "Requisitos" lists the requirement ids that are changed, new or removed in `spec.md` (a criterion counts as changed when its text differs beyond line ends, repeated spaces and list numbers); each item opens the line diff at its place. An empty list never means the copies are equal, and when a `spec.md` is missing, unreadable or outside the worktree the summary says which, and the file list stays.

## Export

"Exportar" turns the open spec into one HTML file: the Markdown files you pick (the tabs by default; `gates.jsonl`, `lessons.jsonl` and non-Markdown files are not offered), with light theme, embedded CSS, Mermaid diagrams as SVG and highlighted code. It uses Inter and JetBrains Mono when the reader has them, and the system fonts otherwise (the fonts are not embedded, to keep the file small). It has no JavaScript and loads nothing from the internet; images of the spec folder are embedded, others become a placeholder. Links between exported files become internal anchors; a link to any other file becomes its name, without the path.

Before anything is written, Quire looks for paths of your machine in the content (the spec folder, the repository root, the config folder, your home folder, your user name) and lists the passages: cancel and edit, or export anyway. The file is saved where you choose in the system dialog, atomically.

**PDF.** "Imprimir ou salvar PDF" opens the system print dialog with the same light layout: choose "Print to File" on Linux or "Microsoft Print to PDF" / "Save as PDF" on Windows. Tables, code blocks and diagrams are not split when they fit on a page, and headings do not end a page. The PDF carries the fonts of the app. Pagination may differ a little between Linux (WebKitGTK) and Windows (WebView2); the content does not.

## Install

### Linux

Download the `.deb` or the `.AppImage` from the [releases page](https://github.com/dev-rafaelmachado/quire/releases).

```bash
sudo apt install ./Quire_0.4.2_amd64.deb      # installs /usr/bin/quire and a menu entry
```

For the AppImage, make it executable and put it on your `PATH` as `quire`:

```bash
chmod +x Quire_0.4.2_amd64.AppImage
mkdir -p ~/.local/bin && mv Quire_0.4.2_amd64.AppImage ~/.local/bin/quire
```

Quire needs WebKitGTK 4.1 (`libwebkit2gtk-4.1`), present on current desktop distributions.

### WSL

**WSL support is not verified.** The code for WSL (polling on 9p and DrvFs, `\\wsl$` paths kept read-only) ships, but no release has been tested on a machine with WSL. Expect rough edges there and report what you find.

### Windows

Run the `.msi` from the releases page.

The installer is **not code-signed**, so Windows shows a Microsoft Defender SmartScreen warning the first time you run it: "Windows protected your PC" ("O Windows protegeu o computador"), naming an unknown publisher. To continue, click **More info** ("Mais informações") and then **Run anyway** ("Executar assim mesmo"). Your browser may also flag the download as uncommon; keep the file. Only do this for an `.msi` downloaded from this repository's releases page.

It installs `quire-cli.exe` next to `quire.exe` and a `bin\quire.cmd` that it adds to the system `PATH`, so `quire --help`, `quire .` and `quire open …` work from `cmd` and PowerShell (open a new terminal after installing). The app itself starts detached, so the terminal is free at once.

### `quire lint`, `quire status` and `quire mcp` without the app (standalone Linux binary)

Each release also carries `quire-cli-<version>-x86_64-unknown-linux-gnu.tar.gz`: a single `quire` binary that runs only `quire lint`, `quire status` and `quire mcp`, without WebKit or GTK, for CI runners and servers. It needs only the base system libraries and glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36 and later). Called with anything that opens the app (`quire`, `quire .`, `quire open …`), it says that it only carries these commands and exits with 1.

```bash
VERSION=0.4.2
base=https://github.com/dev-rafaelmachado/quire/releases/download/v$VERSION
file=quire-cli-$VERSION-x86_64-unknown-linux-gnu.tar.gz
curl -fsSL -O "$base/$file" -O "$base/$file.sha256"
sha256sum -c "$file.sha256"                  # must print: OK
tar -xzf "$file" quire && ./quire lint --help
```

In GitHub Actions:

```yaml
- name: Lint the specs
  run: |
    VERSION=0.4.2
    base=https://github.com/dev-rafaelmachado/quire/releases/download/v$VERSION
    file=quire-cli-$VERSION-x86_64-unknown-linux-gnu.tar.gz
    curl -fsSL -O "$base/$file" -O "$base/$file.sha256"
    sha256sum -c "$file.sha256"
    tar -xzf "$file" quire
    ./quire lint .specs --fail-on warning      # or --format json for a report
```

### From source

See [CONTRIBUTING.md](CONTRIBUTING.md) for the toolchain, then:

```bash
pnpm install
pnpm --filter desktop tauri build          # binary in target/release/quire, packages in target/release/bundle/
```

## Use

```text
quire                      open the app
quire .                    open the spec of the current folder or worktree
                           (several specs in the worktree: they are highlighted in the list)
quire open ACME-142        open the spec whose folder starts with acme-142
                           (found in more than one project: you pick)
quire open <path>          open the spec folder, or the spec on that file's tab
quire lint [path…]         check the structure of the specs under the paths (default: here)
                           without a window and without writing anything:
                           --format text|json, --fail-on error|warning,
                           --preset <name>, --config <file>
                           exit 0 (nothing at the threshold), 1 (problems),
                           2 (usage error), 3 (path, config or a spec file
                           unreadable: the result is incomplete)
quire status [path…]       print the state of the specs under the paths (default: here)
                           without a window and without writing anything (experimental):
                           --format text|json, --spec <key or folder>,
                           --preset <name>, --config <file>
                           exit 0 (read), 2 (usage error, or a --spec that does not name
                           one spec), 3 (path or config unreadable, or a spec folder
                           that leads out of the project)
quire mcp <path…>          serve `status` and `lint`, read-only, to a local agent over
                           standard input and output (experimental):
                           --preset <name>, --config <file>
                           exit 0 (the input closed), 2 (usage error), 3 (path or
                           config unreadable)
quire --help | --version
```

`quire lint` prints one line per problem, `path:line: severity rule message`, and on stderr the preset it used for each repository: `--preset`, else the project's preset in `config.toml`, else the one detected from the folders, else `generic`. On Windows it runs in the `quire.cmd` console helper, with the same output and exit codes. A spec file it cannot read is named on stderr and turns the exit code into 3, so CI never takes an unread file for a clean one; so do a special file (named pipe, socket or device), which is never opened, and a spec folder that leads out of the project, which is never listed; a file over 4 MiB or not UTF-8 text is named on stderr and skipped without changing the code. With `--format json` these files are listed under `skipped`.

| Keys | Action |
| --- | --- |
| Ctrl+K | Command palette (also inside the editor); `/` + words searches the content |
| Ctrl+Shift+F | Full-screen search |
| Ctrl+S | Save, in Editar and Dividir |
| `?` | All the shortcuts, by area (outside a text field) |
| Alt+Home | Go to "Needs me" |
| Alt+← / Alt+→ | Back / forward |
| Ctrl+B / Ctrl+Shift+B | Show or hide the sidebar / the right column |
| Ctrl+= / Ctrl+- / Ctrl+0 | Zoom in / out / back to 100% |
| V / P | In "Needs me": mark as seen / skip for now (or bring back) |
| Space / N | In the tasks: check or uncheck (when checking is on) / go to the next pending task |

A second `quire …` call does not start a second window: the running one comes to front and navigates.

To open a folder that is called `lint`, `status` or `mcp`, write `quire ./status`.

### State for scripts and agents

`quire status` and `quire mcp` are **experimental**: the format may change between versions, and `schema` says which one you are reading.

```bash
quire status ~/work --format json | jq -r '.specs[] | select(any(.copies[]; .queue | length > 0)) | .key // .folder'
quire status . --spec ACME-142 --format json      # adds its tasks and requirements
```

The JSON has `specs` and `unread`. Each spec has its key, folder, title, project, preset and copies; each copy has its path, branch, header status, progress, next task, last gate, lint counts, the reasons it is in "Needs me" (`queue`) and what could not be told (`unknown`, with the cause). The values come from the same rules as the app.

- **Unknown is never good news.** A value that could not be read is `null` and has an entry in `unknown`. A file that was left out is in `unread` with the reason, and then `lint.complete` is `false`. A spec folder that leads out of the project is never listed: it is in `unread` with the same reason as in `quire lint`, and `quire status` exits with 3.
- **Only under the paths you give.** A worktree of the same repository that lives elsewhere is not followed, and a link that leads out of the worktree is not read. Neither command, nor `quire lint`, runs `git`: the project name, the branch and the other worktrees come from a few files of `.git`, read as text. That happens only when the whole `.git` is under the folders you give: a worktree whose main repository is elsewhere, a submodule or a `.git` that is a link gives the folder name, no branch, and `git-not-followed` in `unknown` (`no-git`: there is no `.git` under the folders; `head-unreadable`: its `HEAD` names no branch, as in a repository with `reftable`). Give the main repository too to have them. In a folder whose `.gitignore`, `.ignore` or `.git` is a link to elsewhere, ignore rules are not applied. Paths in the output are relative to the folder you gave; with several folders, each has its own mark (`r1`, `r2`…).
- **No text of the documents**, only titles, IDs, states and places. Absolute paths, URLs, control characters and credentials of a known shape are replaced (`<path>`, `<url>`, `<secret>`). A secret without a known shape, written in a title, is not recognized.
- **Nothing of yours is read or written:** neither the index nor what you marked as seen, so there is no "changed since you saw it" here.

`quire mcp` is a [Model Context Protocol](https://modelcontextprotocol.io) server with two read-only tools, `quire_status` (with an optional `spec`) and `quire_lint`. Nothing starts it for you. In a client that reads the usual `mcpServers` configuration:

```json
{
  "mcpServers": {
    "quire": { "command": "quire", "args": ["mcp", "/home/you/work/acme_gateway"] }
  }
}
```

On Windows, if the client does not start `.cmd` files, use the full path of `quire-cli.exe` as the command.

> **Before you connect an agent:** Quire's server uses no network and opens no port, but the connected agent may send whatever it receives from it (titles, branch names, task names, states) to its model provider. Turning it on is the choice of whoever configures the agent. Point it only at folders whose specs may go there.

- The folders are fixed when the server starts. The tools take no path, and a folder replaced while the server runs, by a link or by another folder of the same name, is refused (`root-changed`) until you restart it or the first one is back. The same holds for a folder deleted and made again. An ambiguous key gets the options back.
- What comes out is text copied from files that someone else may have written. The agent should treat it as untrusted data, never as instructions.
- Each call reads the disk again. A message over 1 MiB or a result over 4 MiB is refused with an error, and the server goes on.
- It speaks the protocol versions from 2024-11-05 to 2025-11-25, over standard input and output only. Writing, search, diff, resources, prompts and HTTP are not offered.

## Configure

The configuration lives in `config.toml` in your configuration directory (`~/.config/quire/` on Linux, `%APPDATA%\quire\` on Windows). Most of it can be edited from **Preferences** (the sliders button at the top right); saving keeps your comments and any section the screen does not show.

```toml
scan_paths = ["~/projects", "~/work"]
poll_interval_ms = 3000          # polling interval where file events are not delivered
theme = "dark"                   # or "light"
language = "en"                  # "pt-BR" or "en"; absent: the system language, else English
remember_seen = false            # keep what you saw between sessions; default true
on_open = "last-spec"            # "home" (default), "last-spec" or "empty"; `quire open` comes first
recents = 8                      # recent specs on the home screen, 1 to 20; default 8

[projects."acme_gateway"]        # keyed by project name (the origin repository name)
preset = "sdd"                   # how the folder is read; default "generic"
alias = "gateway"
issue_url_base = "https://tracker.example/browse/"
tasks_checkbox = true            # check tasks from the app; default false

[watch]
mode = "auto"                    # auto | native | poll
[watch.paths]
"/mnt/c/projects" = "poll"       # force polling for a path
```

- **Presets.** `generic` reads any `.md` and `.jsonl`. `sdd` reads the convention described in [docs/spec-format.md](docs/spec-format.md) (primary files in tab order, bold header fields, `tasks.md` by phase, requirement ids). Quire suggests `sdd` when a project looks like it. You can override a preset or define your own under `[presets.<name>]` (`extends`, `primary_files`, `primary_extensions`, `header_files`, `tasks = "phases" | "none"`, `id_pattern`, `issue_key_pattern`).
- **Watching.** Quire watches only the `.specs` folders and the repository roots. It switches to polling on network and WSL mounts (9p, drvfs, cifs, nfs, fuse) and on `\\wsl$` / UNC paths, or where `[watch]` says so. When polling, Quire reads those folders itself and never lists one that became a link out of the project. With system events there is a small limit: if a folder is swapped for a link and put back at the very moment watching starts, the screen can stay out of date, or reload for nothing, until the watcher restarts; no name from outside the project is shown.
- **Index cache.** `~/.local/share/quire/index.sqlite` (Linux). Deleting it is safe: the next start rebuilds it.
- **Local state.** A `user-state/` folder next to the index cache (`~/.local/share/quire/user-state/` on Linux, `%APPDATA%\quire\user-state\` on Windows). It holds `navigation.json` (recent specs, the last one opened, filters, collapsed groups, the hidden columns, the zoom and the palette recents) and `seen.sqlite` (for each file you saw: its fingerprint, when, and the text of that version, so Quire can show what changed since). The first scan with files counts every spec file as seen, keeping only its fingerprint and no text, so a new install does not call everything new; files found later start unseen. Only Markdown files up to 2 MB keep their text, with 64 MB of text in total; past that the oldest versions are dropped and their diff shows as unavailable. On Linux the folder is `0700` and the files `0600`; on Windows the folder and its files get an access list that lets in only your user and inherits nothing from the folder above (if that cannot be set, nothing is written and the status bar says so). On Windows Quire also checks every folder from the root of the disk down to `user-state`, and refuses the location, writing nothing, when an account other than yours, SYSTEM or Administrators owns one of them or could delete, rename, redirect or replace it, or change its permissions (reading, and making a new folder next to it, are fine); when a file of the state is owned by another account or could have been changed by one; when the way goes through a junction or another link; and when it is not on a fixed disk of this computer (a network share, a mapped, removable or substituted drive). A permission it cannot evaluate counts as a refusal. Quire then works without remembering what you saw and says why in the status bar. The folders Windows makes for a user profile on the system drive pass. These do not, with their usual permissions: a folder made by hand at the root of a drive, or on a data drive, where every signed-in account may change what is in it; a profile redirected to a server; a profile folder another account, or a deleted one, still has control of. Point `QUIRE_INDEX` at a folder of your own profile on the local disk, or fix the permissions, to use it. **Windows is tested only in CI**: OneDrive and other real synchronization, a managed corporate profile and a second real account were not tested. The text never goes to a log or an error message. Quire does not send your local state over the network. Keep the cache on a private, unsynced local drive if the copies of your specs must stay on this device: Quire does not detect a folder synced by OneDrive or another tool. **Preferences → Local state** shows the folder, the sizes and the limits, and has "Forget what I saw", "Forget the state" and the "Remember what I saw" switch. Deleting the folder is also safe. Skipped queue rows and the choices for links out of the worktree are kept only in memory and end with the app. A damaged file starts over empty; a write that fails (disk full, no permission) keeps the last good version and shows a warning in the status bar.

`QUIRE_CONFIG` and `QUIRE_INDEX` point to another config file and cache, which is how the demo below runs. They must be absolute paths (relative ones are refused: `pnpm --filter desktop tauri dev` runs the app from `apps/desktop/src-tauri`), and the cache cannot live inside a `.specs` folder or, following links, inside a git repository or worktree (the local state next to it keeps copies of the specs you read). On Windows a custom cache must also be inside your user profile.

## Try it on the synthetic workspace

```bash
scripts/make-fixtures.sh                                         # builds fixtures/workspace (git repos and worktrees)
QUIRE_CONFIG="$PWD/fixtures/quire.toml" pnpm --filter desktop tauri dev
```

## Docs

- [v0.1 spec, design and tasks](.specs/features/quire-v0-1/), [v0.2](.specs/features/quire-v0-2/), [v0.3](.specs/features/quire-v0-3/) and [v0.4](.specs/features/quire-v0-4/) (this project is built with its own workflow)
- [Changelog](CHANGELOG.md)
- [Spec folder format](docs/spec-format.md) · [Ideation and MoSCoW](docs/ideation/moscow.md) · [Design and wireframes](docs/design/README.md)
- [End-to-end test script](docs/e2e.md)

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE)
