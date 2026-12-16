// The line diff of the app (TD-32): conflict (CNF-09), history (HIS-03, HIS-04) and instances
// (HIS-07) show the same view. Loaded on demand next to the editor chunk.
import { getChunks, getOriginalDoc, unifiedMergeView } from "@codemirror/merge";
import { EditorState } from "@codemirror/state";
import { BlockType, EditorView } from "@codemirror/view";

const theme = EditorView.theme({
  "&": { maxHeight: "50vh", backgroundColor: "var(--bg)", color: "var(--text)", fontSize: "12.5px" },
  ".cm-scroller": { fontFamily: "var(--font-mono)", lineHeight: "1.55" },
  ".cm-content": { padding: "8px 12px" },
  ".cm-changedLine": { backgroundColor: "color-mix(in srgb, var(--ok-bg) 70%, transparent)" },
  ".cm-deletedChunk": { backgroundColor: "color-mix(in srgb, var(--warn-bg) 80%, transparent)" },
  ".cm-insertedLine, .cm-changedText": { backgroundColor: "var(--ok-bg)" },
  ".cm-deletedLine, .cm-deletedText": { backgroundColor: "var(--warn-bg)" },
});

/** Lines of context kept above the first change when the view opens on it. */
const CONTEXT_LINES = 3;

/** A read-only view of `after` with the lines that differ from `before` marked. With `reveal`,
 *  it opens on the first change. */
export function createDiff(parent: HTMLElement, after: string, before: string, label: string, reveal = false): () => void {
  const view = new EditorView({
    parent,
    state: EditorState.create({
      doc: after,
      extensions: [
        EditorState.readOnly.of(true),
        EditorView.editable.of(false),
        EditorView.lineWrapping,
        EditorView.contentAttributes.of({ "aria-label": label }),
        unifiedMergeView({ original: before, mergeControls: false, highlightChanges: true, gutter: true }),
        theme,
      ],
    }),
  });
  if (reveal) revealFirstChange(view);
  return () => view.destroy();
}

/** Scrolls the diff's own scroller, and only it, so `topOf` (a height in the document) stays a few
 *  lines below the top. Neither `scrollIntoView` nor CodeMirror's scroll effect: both also scroll
 *  the ancestors, the document included (RL-08). Not `scrollWithin` either: the line may be outside
 *  the lines CodeMirror draws, so its position comes from the editor's height map. */
function scrollToTop(view: EditorView, topOf: (view: EditorView) => number, settled?: (view: EditorView) => void): void {
  view.requestMeasure({
    read: (v) => topOf(v) - CONTEXT_LINES * v.defaultLineHeight,
    write: (top, v) => {
      v.scrollDOM.scrollTop = Math.max(0, top);
      settled?.(v);
    },
  });
}

function revealFirstChange(view: EditorView): void {
  const first = getChunks(view.state)?.chunks[0];
  if (!first) return;
  scrollToTop(view, (v) => v.lineBlockAt(Math.min(first.fromB, v.state.doc.length)).top);
}

/** A place of the diff, by 1-based line: of `after` or, when it is only in `before`, of `before`. */
export type DiffPoint = { after: number } | { before: number };

/** Where a point is in the view: a position of `after` and, when the line was deleted, its index
 *  in the block of deleted lines drawn above that position. Lines past the end stop at the end. */
export function locate(state: EditorState, point: DiffPoint): { pos: number; deleted: number | null } {
  const { doc } = state;
  if ("after" in point) return { pos: doc.line(Math.min(Math.max(1, point.after), doc.lines)).from, deleted: null };
  const original = getOriginalDoc(state);
  const line = original.line(Math.min(Math.max(1, point.before), original.lines));
  // The lines `before` and `after` share move by what the chunks above added or took.
  let shift = 0;
  for (const c of getChunks(state)?.chunks ?? []) {
    if (line.from < c.fromA) break;
    if (line.from < c.toA) return { pos: Math.min(c.fromB, doc.length), deleted: line.number - original.lineAt(c.fromA).number };
    shift = c.toB - c.toA;
  }
  return { pos: Math.min(Math.max(0, line.from + shift), doc.length), deleted: null };
}

/** The height of a point in the document, as well as the editor knows it now. */
function topOfPoint(view: EditorView, { pos, deleted }: ReturnType<typeof locate>): number {
  const block = view.lineBlockAt(pos);
  if (deleted !== null) {
    const chunk = [...view.contentDOM.querySelectorAll<HTMLElement>(".cm-deletedChunk")].find((el) => view.posAtDOM(el) === pos);
    const line = chunk?.querySelectorAll(".cm-deletedLine")[deleted];
    // Not drawn yet: the block of deleted lines; the next pass finds the line in it.
    return line ? line.getBoundingClientRect().top - view.documentTop : block.top;
  }
  // The old text of a changed line is drawn above it: show both, unless the old one is so tall
  // that the line itself would be out of sight.
  const text = Array.isArray(block.type) ? block.type.find((b) => b.type === BlockType.Text) : undefined;
  return text && text.top - block.top > view.scrollDOM.clientHeight / 2 ? text.top : block.top;
}

/** Scrolls the diff drawn inside `host` to a point. The heights of lines never drawn are
 *  estimates, so it looks again once the lines around the point are on screen. */
export function goToPoint(host: HTMLElement, point: DiffPoint): void {
  const view = EditorView.findFromDOM(host);
  if (!view) return;
  const place = locate(view.state, point);
  const pass = (left: number) => {
    if (!view.dom.isConnected) return;
    scrollToTop(view, (v) => topOfPoint(v, place), () => {
      if (left > 0) requestAnimationFrame(() => pass(left - 1));
    });
  };
  pass(2);
}
