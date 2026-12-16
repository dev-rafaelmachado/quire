import { Lock, Save, TriangleAlert } from "lucide-react";
import { useLayoutEffect, useRef } from "react";
import { SHORT_HEIGHT, useWindowHeight } from "../../app/viewport";
import { t } from "../../lib/i18n";
import { errorText } from "../../lib/i18n/errors";
import { Button, Chip, cx, SaveFailure, Segmented, tooltipProps } from "../../ui";
import { useConflict } from "../conflict/store";
import { LintCounter } from "../problems/LintCounter";
import { keysText } from "../shortcuts/catalog";
import { confirmLeave } from "../unsaved/store";
import { displayed, worktreeName } from "../spec-view/labels";
import { useSpecView } from "../spec-view/store";
import { type EditMode, useEditor } from "./store";

/** Whether the bar would hold only Ler / Editar / Dividir: reading a file that can be edited,
 *  with nothing to report. A short window then puts the switch next to the tabs (T16 review). */
export function useModesOnly(): boolean {
  return useEditor((s) => s.buffer !== null && s.buffer.locked === null && s.mode === "read" && s.error === null && !s.confirmingMixed);
}

// The switch moves between its own line and the tab row when the window's height crosses a limit,
// or when a mode is picked there: the copy that leaves hands its focus to the one that arrives in
// the same commit, so the keyboard stays on the switch (KBD-03). A copy that arrives hidden (under
// a closed "Estado e ações") leaves the hand-off to the view, which opens it first (`takeModesFocus`).
let handOff = false;

/** Whether the switch had the focus when it left the document in this commit; clears it. */
export function takeModesFocus(): boolean {
  const had = handOff;
  handOff = false;
  return had;
}

function useFocusHandOff() {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const active = document.activeElement;
    const node = ref.current;
    if (handOff && node && !node.closest("[hidden]") && (active === null || active === document.body)) {
      node.querySelector<HTMLElement>('[role="radio"][tabindex="0"]')?.focus({ preventScroll: true });
      handOff = false;
    }
    return () => {
      // Runs before the node leaves the document, while it may still hold the focus.
      if (!ref.current?.contains(document.activeElement)) return;
      handOff = true;
      queueMicrotask(() => {
        handOff = false;
      });
    };
  }, []);
  return ref;
}

/** Ler / Editar / Dividir, Save, and the state of the buffer (EDT-01, EDT-05, EDT-06, EDT-08,
 *  SAV-03, SAV-04). `inline` draws only the switch, for the tab row of a short window. */
export function EditBar({ inline = false }: { inline?: boolean }) {
  const ref = useFocusHandOff();
  const mode = useEditor((s) => s.mode);
  const buffer = useEditor((s) => s.buffer);
  const dirty = useEditor((s) => s.dirty);
  const saving = useEditor((s) => s.saving);
  const error = useEditor((s) => s.error);
  const confirming = useEditor((s) => s.confirmingMixed);
  const setMode = useEditor((s) => s.setMode);
  const save = useEditor((s) => s.save);
  const cancelMixed = useEditor((s) => s.cancelMixed);
  const detail = useSpecView((s) => s.detail);
  // In a short window (960x700 at 150% and up) the bar keeps to two short lines, so the editor
  // keeps the height (T23): Save stays on the line of the switch, the copy that receives the save
  // takes one line of its own, cut with an ellipsis (whole in its tooltip), and the note about
  // the other copies uses its short text.
  const short = useWindowHeight() < SHORT_HEIGHT;
  if (!buffer) return null;
  const target = detail ? displayed(detail) : undefined;
  // The copies, when they are not all the same: the note says how many there are (INS-02).
  const copies = detail && detail.spec.versionsBadge !== null ? detail.spec.instances.length : null;
  const locked = buffer.locked;
  const editing = mode !== "read";
  const targetText = target ? t("editor.target", { branch: target.branch ?? t("specView.detached"), worktree: worktreeName(target) }) : null;
  const eol = buffer.format?.eol === "crlf" ? t("editor.eolCrlf") : t("editor.eolLf");
  const modes = (
    <Segmented<EditMode>
      label={t("editor.modeLabel")}
      value={mode}
      // Leaving Editar/Dividir for Ler drops the editor: same guard as any navigation (SAV-06);
      // cancelling puts the focus back on the current mode (KBD-03).
      onChange={(next) => (next === "read" ? confirmLeave(() => setMode(next)) : setMode(next))}
      options={[
        { value: "read", label: t("editor.read") },
        { value: "edit", label: t("editor.edit"), disabled: locked !== null },
        { value: "split", label: t("editor.split"), disabled: locked !== null },
      ]}
    />
  );
  if (inline) {
    return (
      <div ref={ref} className="flex flex-none items-center">
        {modes}
      </div>
    );
  }
  return (
    <div ref={ref} className="flex flex-none flex-col border-b border-line">
      <div data-edit-line="" className="flex min-h-11 flex-wrap items-center gap-2 px-6 py-1.5">
        {modes}
        {locked ? (
          <span className="flex min-w-0 items-center gap-1.5 text-[12px] text-muted">
            <Lock aria-hidden="true" className="size-3.5 flex-none" />
            <span className="min-w-0">{t("editor.locked", { reason: errorText(locked) })}</span>
          </span>
        ) : null}
        {editing && dirty ? (
          <Chip tone="warn">{t("editor.dirty")}</Chip>
        ) : null}
        {editing && buffer.format?.mixed ? (
          <Chip tone="warn" icon={<TriangleAlert aria-hidden="true" className="size-3" />}>
            {t("editor.mixed")}
          </Chip>
        ) : null}
        {editing && buffer.readOnly ? <Chip>{t("editor.readOnly")}</Chip> : null}
        {editing && targetText && !short ? (
          // Which copy receives the save (INS-01).
          <span className="font-code text-xs text-muted">{targetText}</span>
        ) : null}
        {editing ? (
          <div className="ml-auto flex flex-none items-center gap-2">
            <LintCounter />
            {/* The tooltip sits on a wrapper: a disabled button gets no pointer events. */}
            <span className="inline-flex" {...tooltipProps(t("editor.saveShortcut", { keys: keysText("save") }))}>
              <Button
                onClick={() => void save()}
                disabled={!dirty || saving}
                className="disabled:pointer-events-none"
                icon={<Save aria-hidden="true" className="size-3.5" />}
              >
                {saving ? t("editor.saving") : t("editor.save")}
              </Button>
            </span>
          </div>
        ) : null}
      </div>
      {editing && targetText && short ? (
        <p data-edit-target="" className="m-0 -mt-0.5 truncate px-6 pb-1.5 font-code text-xs text-muted" {...tooltipProps(targetText)}>
          {targetText}
        </p>
      ) : null}
      {editing && copies !== null ? (
        // Other copies differ; this edit stays in this one (INS-02).
        <p role="note" className={cx("m-0 flex items-center gap-2 bg-acc-bg px-6 text-[12.5px] text-acc", short ? "py-1" : "py-1.5")}>
          <TriangleAlert aria-hidden="true" className="size-3.5 flex-none" />
          {t(short ? "editor.otherVersionsShort" : "editor.otherVersions", { n: copies })}
        </p>
      ) : null}
      {confirming ? (
        <div role="alertdialog" aria-label={t("editor.mixed")} className="flex flex-wrap items-center gap-3 bg-warn-bg px-6 py-2 text-[12.5px] text-warn">
          <span className="min-w-0 flex-1">{t("editor.mixedConfirm", { eol })}</span>
          <Button onClick={() => void save({ confirmMixed: true })}>{t("editor.mixedSave")}</Button>
          <Button variant="ghost" onClick={cancelMixed}>
            {t("editor.cancel")}
          </Button>
        </div>
      ) : null}
      {error ? (
        <SaveFailure error={error} className="px-6 py-2">
          {/* A read-only or foreign file is never overwritten: offer a copy (SAV-04). */}
          {error.code === "write_read_only" || error.code === "write_foreign_owner" ? (
            <Button onClick={() => void useConflict.getState().saveCopy()}>{t("conflict.saveCopy")}</Button>
          ) : null}
        </SaveFailure>
      ) : null}
    </div>
  );
}
