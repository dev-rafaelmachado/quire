// The preview of "Copiar contexto" (SKI-44, CTX-01..CTX-09): the exact text that goes to the
// clipboard, what was hidden from it, and the only button that writes it.
import { Check, TriangleAlert } from "lucide-react";
import { type KeyboardEvent, useEffect, useLayoutEffect, useRef } from "react";
import { t } from "../../lib/i18n";
import { events, type HiddenKind } from "../../lib/ipc";
import { Button, ErrorText } from "../../ui";
import { useEditor } from "../editor/store";
import { comboText } from "../shortcuts/catalog";
import { useCopyContext } from "./store";

const HIDDEN_LABEL = {
  secret: "copyContext.hiddenSecret",
  localPath: "copyContext.hiddenLocalPath",
  remoteUrl: "copyContext.hiddenRemoteUrl",
} as const satisfies Record<HiddenKind, string>;

const TABBABLE = "button:not(:disabled), input:not(:disabled), textarea, summary";

export function CopyContextDialog() {
  const open = useCopyContext((s) => s.request !== null);
  return open ? <Preview /> : null;
}

function Preview() {
  const { request, phase, preview, stale, absolutePath, error, setAbsolutePath, refresh, verify, copy, close } = useCopyContext();
  const dirty = useEditor((s) => s.dirty);
  const box = useRef<HTMLDivElement>(null);
  const text = useRef<HTMLTextAreaElement>(null);
  const status = useRef<HTMLDivElement>(null);
  const closeButton = useRef<HTMLButtonElement>(null);

  // The focus goes back to the button that opened the preview.
  useLayoutEffect(() => {
    const opener = document.activeElement;
    const kind = useCopyContext.getState().request?.target.kind;
    return () => {
      const button = opener instanceof HTMLElement && opener !== document.body && opener.isConnected ? opener : document.querySelector<HTMLElement>(`[data-copy-context="${kind ?? ""}"]`);
      button?.focus({ preventScroll: true });
    };
  }, []);

  // CTX-05: anything that changes on disk may change the text; the core says whether it did. The
  // window coming back covers what the watcher does not follow (a branch switched in a terminal).
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | null = null;
    const check = () => void verify();
    void events.specChanged.listen(check).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    window.addEventListener("focus", check);
    return () => {
      cancelled = true;
      unlisten?.();
      window.removeEventListener("focus", check);
    };
  }, [verify]);

  // Where the focus belongs in each state: the text to review, "Atualizar prévia" or "Tentar de
  // novo" when the text cannot be used, "Fechar" once copied. The path checkbox keeps it.
  const state = stale ? "stale" : phase;
  useLayoutEffect(() => {
    if (state === "copying") return;
    const field = text.current;
    if (state === "refused" && field) {
      field.focus();
      field.select();
      return;
    }
    const active = document.activeElement;
    const usable = active instanceof HTMLElement && box.current !== active && box.current?.contains(active) && !active.matches(":disabled");
    if (state === "copied") closeButton.current?.focus();
    else if (usable) return;
    else if (state === "stale" || state === "failed") status.current?.querySelector("button")?.focus();
    else if (field) {
      field.focus();
      field.setSelectionRange(0, 0);
      field.scrollTop = 0;
    }
  }, [state]);

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      close();
      return;
    }
    if (e.key !== "Tab") return;
    const controls = [...e.currentTarget.querySelectorAll<HTMLElement>(TABBABLE)];
    const first = controls[0];
    const last = controls.at(-1);
    const active = document.activeElement;
    if (e.shiftKey && (active === first || active === box.current)) {
      e.preventDefault();
      last?.focus();
    } else if (!e.shiftKey && active === last) {
      e.preventDefault();
      first?.focus();
    }
  };

  if (!request) return null;
  const ready = preview !== null && !stale && (phase === "ready" || phase === "refused" || phase === "copying");
  const hidden = (preview?.hidden ?? []).filter((h) => h.count > 0).map((h) => t(HIDDEN_LABEL[h.kind], { n: h.count }));
  return (
    // A click outside the controls must not take the focus out of the dialog.
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4" onKeyDown={onKeyDown} onMouseDown={(e) => e.target === e.currentTarget && e.preventDefault()}>
      <div
        ref={box}
        role="dialog"
        aria-modal="true"
        aria-labelledby="copy-context-title"
        aria-describedby="copy-context-intro"
        tabIndex={-1}
        data-copy-context-dialog={state}
        className="flex max-h-[90vh] w-full max-w-[640px] flex-col gap-3 rounded-[var(--radius-lg)] border border-line bg-panel p-5 text-[13px] shadow-xl outline-none"
      >
        <h2 id="copy-context-title" className="m-0 flex-none text-[15px] font-semibold [overflow-wrap:anywhere]">
          {t("copyContext.title", { id: request.name })}
        </h2>
        <div className="-mx-1 flex min-h-0 flex-col gap-3 overflow-y-auto px-1 pb-1">
          <p id="copy-context-intro" className="m-0">
            {t("copyContext.intro")}
          </p>
          <label className="flex items-center gap-2 self-start">
            <input type="checkbox" checked={absolutePath} disabled={phase === "copied" || phase === "copying"} onChange={(e) => setAbsolutePath(e.target.checked)} className="accent-[var(--acc)]" />
            {t("copyContext.absolutePath")}
          </label>
          {phase === "failed" ? null : (
            <textarea
              ref={text}
              readOnly
              spellCheck={false}
              aria-label={t("copyContext.text")}
              aria-busy={phase === "building"}
              value={preview?.text ?? ""}
              className="h-[clamp(6rem,60vh_-_8rem,320px)] w-full flex-none resize-none rounded-[var(--radius-md)] border border-line bg-bg px-3 py-2 font-code text-[12.5px] leading-relaxed text-text [overflow-wrap:anywhere]"
            />
          )}
          {hidden.length > 0 ? (
            <p data-hidden className="m-0 flex items-start gap-1.5 text-warn">
              <TriangleAlert aria-hidden="true" className="mt-0.5 size-3.5 flex-none" />
              {t("copyContext.hidden", { list: hidden.join(", ") })}
            </p>
          ) : null}
          {preview && preview.unread.length > 0 ? <p className="m-0 text-warn">{t("copyContext.unread", { list: preview.unread.map((f) => f.path).join(", ") })}</p> : null}
          {preview && preview.outsideReferences > 0 ? <p className="m-0 text-muted">{t("copyContext.outside", { n: preview.outsideReferences })}</p> : null}
          {dirty ? <p className="m-0 text-warn">{t("copyContext.unsaved")}</p> : null}
          <p className="m-0 text-[12px] text-muted">{t("copyContext.privacy")}</p>
        </div>
        <div ref={status} className="flex-none empty:hidden">
          {phase === "building" ? (
            <p role="status" className="m-0 text-muted">
              {t("copyContext.building")}
            </p>
          ) : phase === "failed" && error ? (
            <div role="alert" className="flex flex-wrap items-center gap-x-3 gap-y-2 rounded-[var(--radius-md)] bg-warn-bg px-3 py-2 text-warn">
              <span className="min-w-0 flex-1 basis-60">
                {t("copyContext.failed")} <ErrorText error={error} />
              </span>
              <Button onClick={() => void refresh()}>{t("copyContext.retry")}</Button>
            </div>
          ) : stale ? (
            <div role="alert" className="flex flex-wrap items-center gap-x-3 gap-y-2 rounded-[var(--radius-md)] bg-warn-bg px-3 py-2 text-warn">
              <span className="min-w-0 flex-1 basis-60">{t("copyContext.stale")}</span>
              <Button onClick={() => void refresh()}>{t("copyContext.refresh")}</Button>
            </div>
          ) : phase === "refused" ? (
            <p role="alert" className="m-0 rounded-[var(--radius-md)] bg-warn-bg px-3 py-2 text-warn">
              {t("copyContext.refused", { keys: comboText(["Ctrl", "C"]) })}
            </p>
          ) : null}
        </div>
        {phase === "copied" ? (
          <div className="flex flex-none flex-wrap items-center justify-end gap-3">
            <p role="status" className="m-0 mr-auto flex items-center gap-1.5 text-ok">
              <Check aria-hidden="true" className="size-4 flex-none" />
              {t("copyContext.copied")}
            </p>
            <Button ref={closeButton} onClick={close}>
              {t("copyContext.close")}
            </Button>
          </div>
        ) : (
          <div className="flex flex-none justify-end gap-2">
            <Button variant="ghost" onClick={close}>
              {t("copyContext.cancel")}
            </Button>
            <Button onClick={() => void copy()} disabled={!ready}>
              {t("copyContext.copy")}
            </Button>
          </div>
        )}
      </div>
    </div>
  );
}
