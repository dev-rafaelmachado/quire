// The editor chunk (TD-11, EDT-02): everything CodeMirror lives here and is loaded with a
// dynamic import the first time the user enters Editar or Dividir, never in the initial bundle.
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { highlightSelectionMatches, search, searchKeymap } from "@codemirror/search";
import { EditorState, Prec, type Text } from "@codemirror/state";
import { drawSelection, EditorView, highlightActiveLine, keymap } from "@codemirror/view";
import { tags } from "@lezer/highlight";
import { alignLines } from "./lineMap";
import { goToLine, type LintResult, lintMarks, muteLint, type ProblemLines, showLint } from "./lintMarks";
import { leanMarkdown } from "./markdownLanguage";

export interface EditorHandle {
  /** The current text (LF line endings). */
  getText: () => string;
  /** Replaces the whole text as one undoable transaction (a reload from disk, CNF-04). */
  replaceText: (text: string) => void;
  /** The text the buffer now matches on disk: dirtiness is measured against it. */
  markSaved: (text: string) => void;
  /** Top visible line (1-based) and the line at a vertical offset (sync scroll, T17). */
  view: EditorView;
  focus: () => void;
  /** The problems of the structure lint, with the text it read (LED-01, LED-03). */
  setProblems: (result: LintResult | null) => void;
  /** Whether the problems are of another text than the one on screen: shown without colour. */
  setMuted: (muted: boolean) => void;
  /** Cursor and focus at a line of the text on screen (1-based), with some context (LED-04). */
  goToLine: (line: number) => void;
  /** The same for a line of the saved text, wherever the edits since took it. */
  goToSavedLine: (line: number) => void;
  destroy: () => void;
}

export interface EditorOptions {
  text: string;
  /** The text on disk when the editor starts with other text (carried edits, INS-04). */
  saved?: string;
  /** Called on every change with whether the text differs from the saved one. */
  onDirty: (dirty: boolean) => void;
  /** Called after each change, for the live preview (T17). */
  onChange?: () => void;
  onSave: () => void;
  /** Called when the problems are on other lines than before (LED-03). */
  onLines?: (lines: ProblemLines) => void;
  /** Accessible name of the text area. */
  label: string;
}

// Colors come from the design tokens, so the dark and light themes both apply (TD-09).
const theme = EditorView.theme({
  "&": { height: "100%", backgroundColor: "var(--bg)", color: "var(--text)", fontSize: "13.5px" },
  ".cm-scroller": { fontFamily: "var(--font-mono)", lineHeight: "1.65", padding: "24px 0 96px" },
  // 40 px on each side of the text: on the left, the gutter of the problems is the first 20.
  ".cm-content": { caretColor: "var(--acc)", padding: "0 40px 0 20px", maxWidth: "840px" },
  ".cm-cursor, .cm-dropCursor": { borderLeftColor: "var(--acc)" },
  "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, ::selection": {
    backgroundColor: "var(--acc-bg) !important",
  },
  ".cm-activeLine": { backgroundColor: "color-mix(in srgb, var(--raise) 45%, transparent)" },
  ".cm-selectionMatch": { backgroundColor: "color-mix(in srgb, var(--acc-bg) 70%, transparent)" },
  "&.cm-focused": { outline: "none" },
  ".cm-panels": { backgroundColor: "var(--panel)", color: "var(--text)", borderColor: "var(--line)" },
  ".cm-panels.cm-panels-top": { borderBottom: "1px solid var(--line)" },
  ".cm-searchMatch": { backgroundColor: "var(--warn-bg)", outline: "1px solid var(--warn)" },
  ".cm-searchMatch.cm-searchMatch-selected": { backgroundColor: "var(--acc-bg)" },
  ".cm-textfield": {
    backgroundColor: "var(--bg)",
    color: "var(--text)",
    border: "1px solid var(--line)",
    borderRadius: "var(--radius-sm)",
  },
  ".cm-button": {
    backgroundImage: "none",
    backgroundColor: "var(--raise)",
    color: "var(--text)",
    border: "1px solid var(--line)",
    borderRadius: "var(--radius-sm)",
  },
  ".cm-panel button[name=close]": { color: "var(--muted)" },
});

const highlight = HighlightStyle.define([
  { tag: tags.heading1, fontWeight: "700", fontSize: "1.25em", color: "var(--text)" },
  { tag: tags.heading2, fontWeight: "700", fontSize: "1.12em", color: "var(--text)" },
  { tag: [tags.heading3, tags.heading4, tags.heading5, tags.heading6], fontWeight: "700", color: "var(--text)" },
  { tag: tags.strong, fontWeight: "700" },
  { tag: tags.emphasis, fontStyle: "italic" },
  { tag: tags.strikethrough, textDecoration: "line-through" },
  { tag: [tags.link, tags.url], color: "var(--acc)" },
  { tag: tags.monospace, color: "var(--ok)" },
  { tag: tags.quote, color: "var(--muted)" },
  // Marks only (#, *, -, >, ```): `tags.list` would grey out the whole list item.
  { tag: [tags.processingInstruction, tags.contentSeparator], color: "var(--faint)" },
  { tag: tags.meta, color: "var(--faint)" },
  { tag: tags.comment, color: "var(--faint)", fontStyle: "italic" },
]);

export function createEditor(parent: HTMLElement, options: EditorOptions): EditorHandle {
  let saved: Text | null = null;
  const view = new EditorView({
    parent,
    state: EditorState.create({
      doc: options.text,
      extensions: [
        history(),
        drawSelection(),
        highlightActiveLine(),
        search({ top: true }),
        highlightSelectionMatches(),
        leanMarkdown,
        syntaxHighlighting(highlight),
        EditorView.lineWrapping,
        EditorView.contentAttributes.of({ "aria-label": options.label, "aria-multiline": "true" }),
        theme,
        lintMarks((lines) => options.onLines?.(lines)),
        // Ctrl+S saves (EDT-05) ahead of every other binding; Ctrl+K is left alone so the
        // command palette opens from inside the editor (CMD-01).
        Prec.highest(
          keymap.of([
            {
              key: "Mod-s",
              preventDefault: true,
              run: () => {
                options.onSave();
                return true;
              },
            },
          ]),
        ),
        keymap.of([...defaultKeymap, ...historyKeymap, ...searchKeymap, indentWithTab]),
        EditorView.updateListener.of((u) => {
          if (!u.docChanged) return;
          options.onDirty(saved === null ? false : !u.state.doc.eq(saved));
          options.onChange?.();
        }),
      ],
    }),
  });
  saved = options.saved === undefined || options.saved === options.text ? view.state.doc : EditorState.create({ doc: options.saved }).doc;
  if (!view.state.doc.eq(saved)) options.onDirty(true);
  return {
    view,
    getText: () => view.state.doc.toString(),
    replaceText: (text) => {
      view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text }, userEvent: "input.reload" });
    },
    markSaved: (text) => {
      saved = text === view.state.doc.toString() ? view.state.doc : EditorState.create({ doc: text }).doc;
      options.onDirty(!view.state.doc.eq(saved));
    },
    focus: () => view.focus(),
    setProblems: (result) => showLint(view, result),
    setMuted: (muted) => muteLint(view, muted),
    goToLine: (line) => goToLine(view, line),
    goToSavedLine: (line) => {
      const now = saved === null || view.state.doc.eq(saved) ? line - 1 : alignLines(saved.toString().split("\n"), view.state.doc.toString().split("\n"))[line - 1];
      goToLine(view, (now ?? line - 1) + 1);
    },
    destroy: () => view.destroy(),
  };
}
