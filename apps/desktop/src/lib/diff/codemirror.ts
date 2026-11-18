// The line diff of the app (TD-32): conflict (CNF-09), history (HIS-03, HIS-04) and instances
// (HIS-07) show the same view. Loaded on demand next to the editor chunk.
import { unifiedMergeView } from "@codemirror/merge";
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

/** A read-only view of `after` with the lines that differ from `before` marked. */
export function createDiff(parent: HTMLElement, after: string, before: string, label: string): () => void {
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
  return () => view.destroy();
}
