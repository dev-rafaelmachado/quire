# Fixtures

Synthetic workspace for Quire's tests and demos. **Everything here is invented**: no real
company, project, path or person. Project names use the fictional `acme` prefix and the
tracker URL is `tracker.example`.

`templates/` holds the versioned file contents. Git does not version nested repositories, so
`scripts/make-fixtures.sh` builds the actual workspace (git repos, branches and worktrees):

```bash
scripts/make-fixtures.sh                 # -> fixtures/workspace (gitignored)
scripts/make-fixtures.sh /tmp/quire-ws   # any empty or previously generated directory
```

The script is idempotent: it deletes and rebuilds the output directory, but only if that
directory is empty or carries the `.quire-fixtures` marker. Commits use a fixed author and
dates, and file mtimes are fixed, so commit hashes and "most recently modified" are
deterministic.

## Layout

```
<out>/
├─ projects/                         # scan path
│  ├─ acme_gateway/                  # repo, origin git@git.example.com:acme/acme_gateway.git, branch main
│  │  ├─ node_modules/…/.specs/      # decoy (gitignored)
│  │  └─ target/…/.specs/            # decoy (gitignored)
│  ├─ acme_billing/                  # repo without origin, branch main
│  │  └─ dist/…/.specs/              # decoy (gitignored)
│  └─ .worktrees/acme-142/acme_gateway/   # worktree, branch feat/acme-142-service-tokens, identical content
├─ external/acme-170/acme_gateway/   # worktree OUTSIDE the scan path, branch feat/acme-170-rate-limit, divergent
├─ lab/acme_lab/                     # v0.3 lab (references, lint, history): a second scan path, outside projects/
└─ shared/acme_shared/               # plain folder outside every repo: targets of the links of bill-40-refunds (Unix only)
```

`lab/` is kept out of `projects/` so the counts of the v0.1 and v0.2 tests stay the same. To see it in
the app, add `<out>/lab` to `scan_paths`.

## Coverage

| Case | Where |
| --- | --- |
| Complete spec (7 files) + other files (`notes.md`, `payload.json`) | `acme_gateway/.specs/features/acme-142-service-tokens` |
| Spec identical across instances (same mtime: tie broken by path) | `acme-142-service-tokens`: 3 identical copies (main checkout and both worktrees; each worktree checks out the whole repo) |
| Spec divergent between instances (newer copy in the worktree) | `acme-170-rate-limit`: 3 copies, `tasks.md` differs (and is newer) in `external/acme-170` |
| Worktree outside the scan path (DSC-03) | `external/acme-170/acme_gateway` |
| Partial specs | `acme-170-rate-limit` (no summary/validation/JSONL), `acme-200-shared-auth`, `bill-40-refunds` |
| JSONL with an invalid line and a truncated last line | `acme_billing/.specs/features/bill-31-invoice-export/gates.jsonl` |
| JSONL with unknown extra fields | `bill-31-invoice-export` (`gates.jsonl`, `lessons.jsonl`) |
| Repo without `origin` | `acme_billing` |
| Links out of the worktree and broken links (C4b, T22; Unix only) | `bill-40-refunds`: `notas-externas.md` and `diagrama-externo.png` lead to `shared/acme_shared/`; `link-quebrado.md` and `imagem-quebrada.png` point to names that do not exist; `anexos.md` shows both images (export leaves them out) |
| Same issue key in two projects (CLI-02) | `acme-200-shared-auth` in both repos |
| `.specs` inside `node_modules`, `target`, `dist` (must be ignored) | decoys created by the script |
| Project decisions file | `acme_gateway/.specs/STATE.md` (v0.3: `AD-xxx` defined in a heading, at the start of a list item and in the first cell of a table row; uses, a repeated definition and one in a code block; `expected-refs.json` lists them), `acme_lab/.specs/STATE.md`; `acme_billing` has none |
| Decision cited but never defined (v0.3) | `AD-004` in `acme-170-rate-limit/design.md` |
| Spec with zero structure lint problems (v0.3) | `acme_lab/.specs/features/spec-10-clean` |
| One planted defect per lint rule, with the expected list (v0.3) | `acme_lab/.specs/features/spec-11-defects`, `templates/acme_lab/expected-lint.json` |
| Same requirement id in two specs of one project (v0.3) | `TOK-01` in `spec-10-clean` and `spec-12-collide` |
| Prose tokens shaped like ids that are not requirements (v0.3, TD-39) | `TD-12`, `PRG-02`, `BILL-31` in `spec-10-clean/spec.md`; `TD-07`, `DEF-99` in `spec-11-defects/spec.md` |
| Task hashes and gate heads of real commits (v0.3) | `spec-10-clean/tasks.md` and `gates.jsonl`, written by the script after the `(T1)` and `(T2)` commits |
| Tasks with out-of-order ids, phase without diagram, task without hash | `acme-142-service-tokens/tasks.md` (Fase 3) |
| "Precisa de mim" queue on a fresh start (v0.4) | gate failed in `bill-31-invoice-export` (`gates.jsonl` line 3), done without gate in `bill-31-invoice-export` and `acme-142-service-tokens`, structure error in `spec-11-defects`, diverged copies of `acme-170-rate-limit`; none of these can be marked seen |
| Queue row that can be marked seen, and an unreadable gates file (v0.4) | made during the run, not by the script: open a file, then append to it (`docs/e2e.md`, step 110); `chmod 000` on `bill-31-invoice-export/gates.jsonl` (step 119) |
