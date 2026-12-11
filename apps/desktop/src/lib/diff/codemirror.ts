// The line diff of the app (TD-32): conflict (CNF-09), history (HIS-03, HIS-04) and instances
// (HIS-07) show the same view. Loaded on demand next to the editor chunk.
import { getChunks, unifiedMergeView } from "@codemirror/merge";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";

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

/** Scrolls the diff's own scroller, and only it, to the first change with a few lines of context
 *  above. Neither `scrollIntoView` nor CodeMirror's scroll effect: both also scroll the
 *  ancestors, the document included (RL-08). Not `scrollWithin` either: the line may be outside
 *  the lines CodeMirror draws, so its position comes from the editor's height map. */
function revealFirstChange(view: EditorView): void {
  const first = getChunks(view.state)?.chunks[0];
  if (!first) return;
  view.requestMeasure({
    read: (v) => v.lineBlockAt(Math.min(first.fromB, v.state.doc.length)).top - CONTEXT_LINES * v.defaultLineHeight,
    write: (top, v) => {
      v.scrollDOM.scrollTop = Math.max(0, top);
    },
  });
}
