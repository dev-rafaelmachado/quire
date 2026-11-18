# T7 spike: export HTML and PDF in WebKitGTK (disposable, v0.3)

Isolated Vite project, never part of the app build (it has its own `vite.config.ts`, and
Tailwind skips it). The page builds the export HTML of TD-33 from the same hast tree as the Ler
mode (`toHast`), with Shiki inline styles and Mermaid as inline SVG, for the synthetic 40 KB spec
of the v0.1 spike (`../spike/generate.ts`, 6 diagrams). `print.py` drives the same WebKitGTK as the
app through PyGObject: it loads the page, waits for the documents, and prints each one to PDF with
a WebKit print operation, without a dialog. Everything is written to `$SPIKE_OUT`, a temporary
folder. Results and the decision live in `.specs/features/quire-v0-3/summary.md` (Medições, T7).
Delete this folder and the `spike-export:*` scripts in T20.

From `apps/desktop`:

```bash
pnpm spike-export:build
SPIKE_OUT=$(mktemp -d) pnpm spike-export:preview &
python3 src/spike-export/print.py "http://localhost:1420/?fonts=file://$PWD/src/assets/fonts" "$SPIKE_OUT"
```
