// "Exportar" (EXP-01, EXP-02, EXP-08): the Markdown files of the copy, the leak list when the
// content has local paths, and the result. The save dialog itself is the system's, opened by
// the backend.
import { type Ref, useEffect, useRef } from "react";
import { t } from "../../lib/i18n";
import { Button, ErrorText } from "../../ui";
import { useEditor } from "../editor/store";
import type { OmittedImage } from "./build";
import { useExport } from "./store";

/** SCU-03: the images left out of the export, each with its reason in words and an icon. */
function OmittedList({ omitted }: { omitted: OmittedImage[] }) {
  if (omitted.length === 0) return null;
  return (
    <div className="flex flex-col gap-1 text-[13px]">
      <p className="m-0">{t("export.omittedIntro", { n: omitted.length })}</p>
      <ul aria-label={t("export.omittedList")} className="m-0 flex max-h-40 list-none flex-col gap-1 overflow-y-auto p-0">
        {omitted.map((o) => (
          <li key={`${o.file}/${o.image}`} className="flex items-baseline gap-2 rounded-[var(--radius-md)] bg-raise px-3 py-1.5">
            <span aria-hidden="true">{o.reason === "broken" ? "⛓" : "↗"}</span>
            <span className="font-code text-[12px] break-all">{t("export.omittedItem", { image: o.image, file: o.file })}</span>
            <span className="ml-auto shrink-0 text-[11px] font-semibold text-warn">{t(`export.reason.${o.reason}`)}</span>
          </li>
        ))}
      </ul>
      <p className="m-0 text-[12px] text-muted">{t("export.omittedHint")}</p>
    </div>
  );
}

export function ExportDialog() {
  const { open, files, phase, leaks, omitted, saved, error, toggle, close, run, confirm } = useExport();
  const dirty = useEditor((s) => s.dirty);
  const first = useRef<HTMLInputElement | HTMLButtonElement | null>(null);
  const busy = phase === "building" || phase === "saving";
  useEffect(() => {
    if (!open) return;
    first.current?.focus();
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && !useExport.getState().phase.endsWith("ing") && useExport.getState().close();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, phase]);
  if (!open) return null;
  const chosen = files.filter((f) => f.checked).length;
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-6">
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="export-title"
        className="flex max-h-[90vh] w-full max-w-[560px] flex-col gap-4 overflow-y-auto rounded-[var(--radius-lg)] border border-line bg-panel p-5 shadow-xl"
      >
        <h2 id="export-title" className="m-0 text-[15px] font-semibold">
          {t("export.title")}
        </h2>
        {phase === "leaks" ? (
          <div className="flex flex-col gap-2 text-[13px]">
            <p className="m-0">{t("export.leaksIntro", { n: leaks.length })}</p>
            <ul aria-label={t("export.leaksList")} className="m-0 flex max-h-64 list-none flex-col gap-1 overflow-y-auto p-0">
              {leaks.map((l, i) => (
                <li key={i} className="rounded-[var(--radius-md)] bg-warn-bg px-3 py-1.5">
                  <span className="text-[11px] font-semibold text-warn">{t(`export.leak.${l.kind}` as "export.leak.home")}</span>
                  <span className="block font-code text-[12px] break-all">{l.context}</span>
                </li>
              ))}
            </ul>
            <p className="m-0 text-muted">{t("export.leaksHint")}</p>
            <OmittedList omitted={omitted} />
            <div className="flex justify-end gap-2">
              <Button ref={first as Ref<HTMLButtonElement>} variant="ghost" onClick={close}>
                {t("export.cancel")}
              </Button>
              <Button onClick={() => void confirm()}>{t("export.anyway")}</Button>
            </div>
          </div>
        ) : phase === "printed" ? (
          <div className="flex flex-col gap-3 text-[13px]">
            <p role="status" className="m-0 rounded-[var(--radius-md)] bg-ok-bg px-3 py-2 text-ok">
              {t("export.printed")}
            </p>
            <OmittedList omitted={omitted} />
            <div className="flex justify-end">
              <Button ref={first as Ref<HTMLButtonElement>} onClick={close}>
                {t("export.close")}
              </Button>
            </div>
          </div>
        ) : phase === "done" ? (
          <div className="flex flex-col gap-3 text-[13px]">
            <p role="status" className="m-0 rounded-[var(--radius-md)] bg-ok-bg px-3 py-2 text-ok">
              {t("export.saved", { name: saved ?? "" })}
            </p>
            <OmittedList omitted={omitted} />
            <div className="flex justify-end">
              <Button ref={first as Ref<HTMLButtonElement>} onClick={close}>
                {t("export.close")}
              </Button>
            </div>
          </div>
        ) : (
          <>
            <fieldset className="m-0 flex flex-col gap-1 border-0 p-0">
              <legend className="mb-1 p-0 text-[12px] text-muted">{t("export.files")}</legend>
              {files.map((f, i) => (
                <label key={f.name} className="flex items-center gap-2 rounded-[var(--radius-md)] px-2 py-1 font-code text-[13px] hover:bg-raise">
                  <input
                    ref={i === 0 ? (first as Ref<HTMLInputElement>) : undefined}
                    type="checkbox"
                    checked={f.checked}
                    disabled={busy}
                    onChange={() => toggle(f.name)}
                    className="accent-[var(--acc)]"
                  />
                  {f.name}
                </label>
              ))}
            </fieldset>
            <p className="m-0 text-[12px] text-muted">{t("export.note")}</p>
            {dirty ? <p className="m-0 text-[12px] text-warn">{t("export.unsaved")}</p> : null}
            {error ? (
              <p role="alert" className="m-0 rounded-[var(--radius-md)] bg-warn-bg px-3 py-2 text-[12.5px] text-warn">
                <ErrorText error={error} />
              </p>
            ) : null}
            {busy ? (
              <p role="status" className="m-0 text-[12.5px] text-muted">
                {phase === "building" ? t("export.building") : t("export.saving")}
              </p>
            ) : null}
            <div className="flex justify-end gap-2">
              <Button variant="ghost" onClick={close} disabled={busy}>
                {t("export.cancel")}
              </Button>
              <Button onClick={() => void run("pdf")} disabled={busy || chosen === 0}>
                {t("export.pdf")}
              </Button>
              <Button onClick={() => void run("html")} disabled={busy || chosen === 0}>
                {t("export.html")}
              </Button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
