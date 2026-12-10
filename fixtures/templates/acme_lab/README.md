# acme_lab

Synthetic repository for the v0.3 tests: references, structure lint and git history. Built by
`scripts/make-fixtures.sh` into `<out>/lab/acme_lab`, outside the `projects/` scan path, so the
counts of the v0.1 and v0.2 tests do not change. Everything here is invented.

- `spec-10-clean`: a spec with zero lint problems; its tasks and gates carry the hashes of real
  commits of this repository, written by the script.
- `spec-11-defects`: one planted defect per lint rule; `expected-lint.json` lists them.
- `spec-12-collide`: defines `TOK-01` again, which `spec-10-clean` also defines.
