import { useEffect, useRef, useState } from "react";
import { t } from "../../lib/i18n";
import { ofFile, useLint } from "../problems/analysed";
import { useProblems } from "../problems/store";
import { useSpecView } from "../spec-view/store";
import type { EditorHandle } from "./codemirror";
import { useEditor } from "./store";

let current: EditorHandle | null = null;

/** The mounted editor, if any (reload from disk and scroll sync use it). */
export function currentEditor(): EditorHandle | null {
  return current;
}

/** CodeMirror for the buffer of the center column, loaded on first use (EDT-02). One editor
 *  per file: switching files mounts a new one with its own in-memory history (EDT-07). */
export function EditorPane({ onChange, onReady }: { onChange?: () => void; onReady?: (h: EditorHandle | null) => void }) {
  const buffer = useEditor((s) => s.buffer);
  const savedVersion = useEditor((s) => s.savedVersion);
  const host = useRef<HTMLDivElement>(null);
  const handle = useRef<EditorHandle | null>(null);
  const [ready, setReady] = useState(false);
  const loaded = buffer !== null && buffer.format !== null && buffer.locked === null;
  const key = buffer ? `${buffer.instanceId}\u0000${buffer.name}` : "";
  const changeRef = useRef(onChange);
  changeRef.current = onChange;
  const readyRef = useRef(onReady);
  readyRef.current = onReady;

  useEffect(() => {
    const el = host.current;
    const b = useEditor.getState().buffer;
    if (!el || !loaded || !b) return;
    let cancelled = false;
    const mountedAt = performance.now();
    void import("./codemirror").then(({ createEditor }) => {
      // Read now, not before the import: the file may have been reloaded from disk meanwhile.
      const start = cancelled ? null : useEditor.getState().startText();
      if (!start) return;
      const h = createEditor(el, {
        ...start,
        label: t("editor.textOf", { name: b.name }),
        onDirty: (dirty) => useEditor.getState().setDirty(dirty),
        onChange: () => changeRef.current?.(),
        onSave: () => void useEditor.getState().save(),
        onLines: (lines) => useProblems.getState().setLines(lines),
      });
      handle.current = h;
      current = h;
      useEditor.getState().setGetText(h.getText);
      setReady(true);
      readyRef.current?.(h);
      h.focus();
      // Screenshot demos and measurements: development builds only (removed from production).
      if (import.meta.env.DEV) void import("../../app/devHooks").then((d) => d.onEditorReady(h, mountedAt));
    });
    return () => {
      cancelled = true;
      readyRef.current?.(null);
      handle.current?.destroy();
      if (current === handle.current) current = null;
      handle.current = null;
      useEditor.getState().setGetText(null);
      useProblems.getState().setLines(new Map());
      setReady(false);
    };
  }, [key, loaded]);

  // After a save (or a reload), "clean" means the new saved text.
  useEffect(() => {
    const b = useEditor.getState().buffer;
    if (b && handle.current) handle.current.markSaved(b.savedText);
  }, [savedVersion]);

  // The problems go in with the text the lint read. While its version is not the one this text
  // came from (a save not linted yet, the other side of a conflict), the earlier marks stay,
  // without colour (LED-02, LED-03).
  const { report, version, muted } = useLint();
  const base = buffer?.base ?? null;
  const name = buffer?.name;
  useEffect(() => {
    const b = useEditor.getState().buffer;
    if (!ready || !b || !handle.current) return;
    if (report === null) handle.current.setProblems(null);
    else if (version === undefined || version === b.base) handle.current.setProblems({ analysed: b.savedText, problems: ofFile(report, b.name) });
  }, [ready, report, version, base, name]);
  useEffect(() => {
    if (ready) handle.current?.setMuted(muted);
  }, [ready, muted]);

  // A navigation to a line of this file (a problem, a reference) lands in the editor (LED-04).
  const line = useSpecView((s) => s.flashLine);
  const of = useSpecView((s) => s.positionOf);
  useEffect(() => {
    const b = useEditor.getState().buffer;
    if (!ready || !b || line === null || of?.file !== b.name || (of.instanceId !== null && of.instanceId !== b.instanceId)) return;
    useSpecView.getState().requestPosition({});
    handle.current?.goToSavedLine(line);
  }, [ready, line, of]);

  return (
    <div className="relative isolate h-full min-h-0">
      {!ready ? <p className="absolute top-6 left-10 m-0 text-muted">{t("editor.loading")}</p> : null}
      <div ref={host} className="h-full" data-testid="editor-host" />
    </div>
  );
}
