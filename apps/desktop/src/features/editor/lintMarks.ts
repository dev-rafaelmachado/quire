// The marks of the structure lint in the editor (SKI-45): a gutter that is always there, a wavy
// line under each marked line, and a tip with what is wrong, on hover or with F8. Part of the
// editor chunk. The lint reads the disk, so each mark is bound to the text it was found in (LED-03)
// and follows the edits from there: CodeMirror maps it through every change, and a mark whose line
// was deleted points nowhere until that line comes back.
import { type EditorState, type Extension, MapMode, Prec, RangeSet, RangeSetBuilder, StateEffect, StateField, Text, type Transaction } from "@codemirror/state";
import { closeHoverTooltips, Decoration, EditorView, gutter, GutterMarker, hoverTooltip, keymap, showTooltip, type Tooltip, tooltips } from "@codemirror/view";
import { t } from "../../lib/i18n";
import type { Problem, Severity } from "../../lib/ipc";
import { problemMessage } from "../problems/messages";
import { alignLines } from "./lineMap";

/** The problems of the open file, with the text the lint read. */
export interface LintResult {
  analysed: string;
  problems: readonly Problem[];
}

/** The line (1-based) each problem is on now; null when its line was deleted. */
export type ProblemLines = ReadonlyMap<Problem, number | null>;

/** Width of the gutter; the text keeps its distance from the edge (`.cm-content`). */
export const GUTTER_WIDTH = 20;
/** Lines kept in sight above and below a jump (LED-04). */
const CONTEXT_LINES = 3;
const HOVER_MS = 300;

type Shown = Exclude<Severity, "off">;
const RANK: Record<Severity, number> = { error: 0, warning: 1, info: 2, off: 3 };
const shown = (s: Severity): Shown => (s === "off" ? "info" : s);

interface Mark {
  problem: Problem;
  /** Start of the line in the text the lint read. */
  origin: number;
  /** Start of the line now, or null when it was deleted. */
  at: number | null;
}

interface Marks {
  analysed: Text;
  marks: readonly Mark[];
  /** The result is not of the text on screen: no severity colour (LED-03). */
  muted: boolean;
  lines: ProblemLines;
  /** Problems of each marked line, worst first, by the start of the line. */
  byLine: ReadonlyMap<number, readonly Problem[]>;
}

const setResult = StateEffect.define<LintResult | null>();
const setMuted = StateEffect.define<boolean>();

const linesOf = (doc: Text) => doc.toString().split("\n");

/** The marks' places, worked out by comparing the two texts. */
function aligned(analysed: Text, doc: Text, marks: readonly Mark[]): Mark[] {
  const same = analysed.eq(doc);
  const lines = same ? null : alignLines(linesOf(analysed), linesOf(doc));
  return marks.map((m) => {
    if (lines === null) return { ...m, at: m.origin };
    const line = lines[analysed.lineAt(m.origin).number - 1] ?? null;
    return { ...m, at: line === null ? null : doc.line(line + 1).from };
  });
}

/** The marks after an edit. A deleted line takes its mark; a line typed over keeps it only while
 *  something of it is left. */
function mapped(marks: readonly Mark[], tr: Transaction): Mark[] {
  return marks.map((m) => {
    if (m.at === null) return m;
    const line = tr.startState.doc.lineAt(m.at);
    const from = tr.changes.mapPos(line.from, 1);
    const to = tr.changes.mapPos(line.to, -1);
    const gone = line.length > 0 ? from >= to : tr.changes.mapPos(line.from, 1, MapMode.TrackDel) === null;
    return { ...m, at: gone ? null : tr.newDoc.lineAt(from).from };
  });
}

function build(analysed: Text, marks: readonly Mark[], muted: boolean, doc: Text, before: Marks | null): Marks {
  const lines = new Map<Problem, number | null>();
  const byLine = new Map<number, Problem[]>();
  for (const m of marks) {
    lines.set(m.problem, m.at === null ? null : doc.lineAt(m.at).number);
    if (m.at === null) continue;
    const here = byLine.get(m.at);
    if (here) here.push(m.problem);
    else byLine.set(m.at, [m.problem]);
  }
  for (const list of byLine.values()) list.sort((a, b) => RANK[a.severity] - RANK[b.severity]);
  const same = before !== null && before.lines.size === lines.size && [...lines].every(([p, l]) => before.lines.get(p) === l);
  return { analysed, marks, muted, lines: same ? before.lines : lines, byLine: new Map([...byLine].sort(([a], [b]) => a - b)) };
}

const NONE: Marks = { analysed: Text.empty, marks: [], muted: false, lines: new Map(), byLine: new Map() };

const marksField = StateField.define<Marks>({
  create: () => NONE,
  update(value, tr) {
    let { analysed, marks, muted } = value;
    let touched = false;
    if (tr.docChanged && marks.length > 0) {
      touched = true;
      if (analysed.eq(tr.newDoc) || tr.isUserEvent("input.reload")) marks = aligned(analysed, tr.newDoc, marks);
      else {
        marks = mapped(marks, tr);
        // An undo can bring a deleted line back.
        if ((tr.isUserEvent("undo") || tr.isUserEvent("redo")) && marks.some((m) => m.at === null)) {
          const back = aligned(analysed, tr.newDoc, marks);
          marks = marks.map((m, i) => (m.at === null ? (back[i] ?? m) : m));
        }
      }
    }
    for (const e of tr.effects) {
      if (e.is(setMuted) && e.value !== muted) {
        muted = e.value;
        touched = true;
      }
      if (!e.is(setResult)) continue;
      touched = true;
      const text = e.value === null ? Text.empty : Text.of(e.value.analysed.split("\n"));
      analysed = text;
      const found = (e.value?.problems ?? []).filter((p) => p.severity !== "off" && p.line <= text.lines);
      marks = aligned(
        text,
        tr.newDoc,
        found.map((problem) => ({ problem, origin: text.line(Math.max(1, problem.line)).from, at: null })),
      );
    }
    return touched ? build(analysed, marks, muted, tr.newDoc, value) : value;
  },
});

// The icons of lucide the rest of the app uses for the severities, drawn without React.
const ICON: Record<Shown, readonly (readonly [string, Readonly<Record<string, string>>])[]> = {
  error: [
    ["circle", { cx: "12", cy: "12", r: "10" }],
    ["path", { d: "m15 9-6 6" }],
    ["path", { d: "m9 9 6 6" }],
  ],
  warning: [
    ["path", { d: "m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3" }],
    ["path", { d: "M12 9v4" }],
    ["path", { d: "M12 17h.01" }],
  ],
  info: [
    ["circle", { cx: "12", cy: "12", r: "10" }],
    ["path", { d: "M12 16v-4" }],
    ["path", { d: "M12 8h.01" }],
  ],
};

function icon(severity: Shown): SVGSVGElement {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  const attributes = { width: "14", height: "14", viewBox: "0 0 24 24", fill: "none", stroke: "currentColor", "stroke-width": "2", "stroke-linecap": "round", "stroke-linejoin": "round", "aria-hidden": "true" };
  for (const [k, v] of Object.entries(attributes)) svg.setAttribute(k, v);
  for (const [tag, attrs] of ICON[severity]) {
    const el = document.createElementNS(ns, tag);
    for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
    svg.append(el);
  }
  return svg;
}

const word = (s: Severity) => t(`editor.lint.word.${shown(s)}`);
const tipLine = (p: Problem) => t("editor.lint.problem", { severity: word(p.severity), message: problemMessage(p) });

class SeverityMarker extends GutterMarker {
  constructor(
    readonly severity: Shown,
    readonly muted: boolean,
  ) {
    super();
  }
  override eq(other: SeverityMarker) {
    return other.severity === this.severity && other.muted === this.muted;
  }
  override toDOM() {
    const el = document.createElement("span");
    el.className = "cm-problem-icon";
    el.dataset["severity"] = this.severity;
    if (this.muted) el.dataset["stale"] = "";
    el.append(icon(this.severity));
    return el;
  }
}

const worst = (problems: readonly Problem[]) => shown(problems[0]?.severity ?? "info");

const underlines = EditorView.decorations.compute([marksField], (state) => {
  const { byLine, muted } = state.field(marksField);
  const set = new RangeSetBuilder<Decoration>();
  for (const [at, problems] of byLine) {
    set.add(at, at, Decoration.line({ attributes: { class: "cm-problem", "data-severity": worst(problems), ...(muted ? { "data-stale": "" } : {}) } }));
  }
  return set.finish();
});

function markers(view: EditorView): RangeSet<GutterMarker> {
  const { byLine, muted } = view.state.field(marksField);
  return RangeSet.of([...byLine].map(([at, problems]) => new SeverityMarker(worst(problems), muted).range(at)));
}

// ---- The tip ----

/** Start of the line whose tip is open from the gutter or F8, or null. */
const setTip = StateEffect.define<number | null>();

function tipAt(state: EditorState, at: number): Tooltip | null {
  const problems = state.field(marksField).byLine.get(at);
  if (!problems) return null;
  return {
    pos: at,
    end: state.doc.lineAt(at).to,
    above: false,
    create: () => {
      const dom = document.createElement("div");
      dom.className = "cm-problem-tip";
      dom.setAttribute("role", "tooltip");
      for (const p of problems) {
        const line = document.createElement("div");
        line.textContent = tipLine(p);
        dom.append(line);
      }
      return { dom };
    },
  };
}

const tipField = StateField.define<{ at: number; tip: Tooltip } | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) {
      if (!e.is(setTip)) continue;
      const tip = e.value === null ? null : tipAt(tr.state, e.value);
      return tip && e.value !== null ? { at: e.value, tip } : null;
    }
    if (value === null) return null;
    if (tr.docChanged || tr.selection) return null;
    if (!tr.effects.some((e) => e.is(setResult))) return value;
    // The lint also runs on its own (a scan, a file saved by someone else): the tip being read
    // stays, with what the new result says of its line.
    const tip = tipAt(tr.state, value.at);
    return tip && { at: value.at, tip };
  },
  provide: (f) => showTooltip.from(f, (v) => v?.tip ?? null),
});

const hover = hoverTooltip(
  (view, pos) => {
    const at = view.state.doc.lineAt(pos).from;
    return view.state.field(tipField)?.at === at ? null : tipAt(view.state, at);
  },
  { hoverTime: HOVER_MS, hideOnChange: true },
);

/** The gutter's tip waits like the one over the text, and goes away with the pointer. */
function gutterTip() {
  let timer: ReturnType<typeof setTimeout> | null = null;
  let opened: number | null = null;
  const stop = () => {
    if (timer !== null) clearTimeout(timer);
    timer = null;
  };
  return {
    mouseover: (view: EditorView, line: { from: number }) => {
      stop();
      if (!view.state.field(marksField).byLine.has(line.from) || view.state.field(tipField)?.at === line.from) return false;
      timer = setTimeout(() => {
        timer = null;
        opened = line.from;
        view.dispatch({ effects: setTip.of(line.from) });
      }, HOVER_MS);
      return false;
    },
    mouseout: (view: EditorView) => {
      stop();
      if (opened !== null && view.state.field(tipField)?.at === opened) view.dispatch({ effects: setTip.of(null) });
      opened = null;
      return false;
    },
  };
}

/** Scrolls the editor's own scroller, and only it, until the line at `pos` is in sight with its
 *  context: CodeMirror's scroll effect also scrolls the ancestors, the document included, when the
 *  context does not fit (RL-08). The height of a line not drawn yet is an estimate, so the place is
 *  measured again after each scroll, until it holds. */
function reveal(view: EditorView, pos: number, tries = 5): void {
  view.requestMeasure({
    read: (v) => {
      const line = v.lineBlockAt(Math.min(pos, v.state.doc.length));
      const margin = CONTEXT_LINES * v.defaultLineHeight;
      const { scrollTop, clientHeight } = v.scrollDOM;
      // Where the text starts inside the scroller, whose own padding is above it.
      const start = v.documentTop - v.scrollDOM.getBoundingClientRect().top + scrollTop;
      const top = start + line.top - margin;
      const bottom = start + line.bottom + margin;
      if (top < scrollTop) return Math.max(0, top);
      return bottom > scrollTop + clientHeight ? Math.min(top, bottom - clientHeight) : null;
    },
    write: (top, v) => {
      if (top === null) return;
      v.scrollDOM.scrollTop = top;
      if (tries > 1) reveal(v, pos, tries - 1);
    },
  });
}

/** F8 and Shift+F8: the next marked line of the file, around the ends, with its tip (LED-01). */
function step(view: EditorView, dir: 1 | -1): boolean {
  const { byLine } = view.state.field(marksField);
  const starts = [...byLine.keys()];
  if (starts.length === 0) return true;
  const here = view.state.doc.lineAt(view.state.selection.main.head).from;
  const at = dir === 1 ? (starts.find((s) => s > here) ?? starts[0]) : (starts.filter((s) => s < here).at(-1) ?? starts.at(-1));
  if (at === undefined) return true;
  const problems = byLine.get(at) ?? [];
  const [first, ...rest] = problems;
  const said = first
    ? [t("editor.lint.atLine", { severity: word(first.severity), line: view.state.doc.lineAt(at).number, message: problemMessage(first) }), ...rest.map(tipLine)].join(". ")
    : "";
  view.dispatch({ selection: { anchor: at }, effects: [setTip.of(at), EditorView.announce.of(said)] });
  reveal(view, at);
  return true;
}

// One property at a time: the WebKit in the Linux package (2.50) takes only the line in the
// `text-decoration` shorthand, so a style or a colour there would leave no line at all.
const underline = (style: string, color: string) => ({ textDecorationLine: "underline", textDecorationStyle: style, textDecorationColor: color, textDecorationThickness: "1px", textUnderlineOffset: "4px", textDecorationSkipInk: "none" });
const MUTED = "var(--muted)";

const theme = EditorView.theme({
  ".cm-gutters": { backgroundColor: "transparent", border: "none", color: MUTED },
  ".cm-problem-gutter": { width: `${GUTTER_WIDTH}px` },
  ".cm-problem-icon": { display: "flex", alignItems: "center", justifyContent: "center", height: "1.65em" },
  ".cm-problem-icon[data-severity=error]": { color: "var(--err)" },
  ".cm-problem-icon[data-severity=warning]": { color: "var(--warn)" },
  ".cm-problem-icon[data-stale]": { color: MUTED },
  ".cm-problem[data-severity=error]": underline("wavy", "var(--err)"),
  ".cm-problem[data-severity=warning]": underline("wavy", "var(--warn)"),
  ".cm-problem[data-severity=info]": underline("dotted", MUTED),
  ".cm-problem[data-severity=error][data-stale], .cm-problem[data-severity=warning][data-stale]": { textDecorationColor: MUTED },
  ".cm-tooltip": { border: "none", backgroundColor: "transparent" },
  // The look of the app's tooltip (ui/Tooltip.tsx).
  ".cm-problem-tip": {
    maxWidth: "min(420px, calc(100vw - 16px))",
    padding: "6px 10px",
    border: "1px solid var(--line-strong)",
    borderRadius: "var(--radius-md)",
    backgroundColor: "var(--panel)",
    color: "var(--text)",
    fontFamily: "var(--font-ui)",
    fontSize: "12px",
    lineHeight: "1.45",
    overflowWrap: "anywhere",
  },
});

/** Marks, tip and keys; `onLines` hears where the problems are whenever that changes. */
export function lintMarks(onLines: (lines: ProblemLines) => void): Extension {
  return [
    marksField,
    tipField,
    underlines,
    gutter({ class: "cm-problem-gutter", markers, domEventHandlers: gutterTip() }),
    hover,
    // The tip stays over the editor, also in Dividir, where the preview is next to it.
    tooltips({ tooltipSpace: (view) => view.dom.getBoundingClientRect() }),
    theme,
    // Leaving the editor closes the tip of F8.
    EditorView.focusChangeEffect.of((_state, focusing) => (focusing ? null : setTip.of(null))),
    Prec.high(
      keymap.of([
        { key: "F8", run: (v) => step(v, 1), shift: (v) => step(v, -1), preventDefault: true },
        {
          key: "Escape",
          run: (view) => {
            const open = view.state.field(tipField) !== null || view.state.field(hover.active).length > 0;
            if (open) view.dispatch({ effects: [setTip.of(null), closeHoverTooltips] });
            return open;
          },
        },
      ]),
    ),
    EditorView.updateListener.of((u) => {
      const { lines } = u.state.field(marksField);
      if (lines !== u.startState.field(marksField).lines) onLines(lines);
    }),
  ];
}

/** Puts the result of a lint in the editor: its problems, at their lines in `analysed`. */
export function showLint(view: EditorView, result: LintResult | null): void {
  view.dispatch({ effects: setResult.of(result) });
}

/** Whether the marks are of another text than the one the lint read last. */
export function muteLint(view: EditorView, muted: boolean): void {
  if (view.state.field(marksField).muted !== muted) view.dispatch({ effects: setMuted.of(muted) });
}

/** Cursor at the start of `line` (1-based), with some lines of context, and the focus here. */
export function goToLine(view: EditorView, line: number): void {
  const at = view.state.doc.line(Math.min(Math.max(1, line), view.state.doc.lines)).from;
  view.dispatch({ selection: { anchor: at } });
  view.focus();
  reveal(view, at);
}
