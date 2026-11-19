// The tab of a primary file the copy lacks (NEW-01): what is missing and the explicit action to
// create it from the preset's template. The click is the only write; a blocked file system class
// disables it with the reason (NEW-02, TD-22). Created, the file opens in Editar (NEW-04).
import { FilePlus, FileX } from "lucide-react";
import { useEffect, useState } from "react";
import { t } from "../../lib/i18n";
import { errorText } from "../../lib/i18n/errors";
import { asCmdError, type CmdError, commands } from "../../lib/ipc";
import { Button, ErrorText } from "../../ui";
import { useEditor } from "../editor/store";
import { useSpecView } from "./store";

export function MissingFile({ instanceId, name }: { instanceId: number; name: string }) {
  // `undefined` while the backend is asked; `null` when the action is available.
  const [lock, setLock] = useState<CmdError | null | undefined>(undefined);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<CmdError | null>(null);

  useEffect(() => {
    let live = true;
    setLock(undefined);
    setError(null);
    commands
      .createLock(instanceId)
      .then((l) => live && setLock(l ?? null))
      .catch((e: unknown) => live && setLock(asCmdError(e)));
    return () => {
      live = false;
    };
  }, [instanceId, name]);

  const create = async () => {
    setBusy(true);
    setError(null);
    try {
      const file = await commands.createSpecFile(instanceId, name);
      useEditor.getState().seed(instanceId, file);
      useSpecView.getState().created(file);
    } catch (e) {
      const err = asCmdError(e);
      setBusy(false);
      // Someone created it meanwhile: nothing was written; show theirs (NEW-02).
      if (err.code === "write_conflict") await useSpecView.getState().appeared(name, t("create.appeared", { file: name }));
      else setError(err);
    }
  };

  return (
    <div className="px-10 pt-9 pb-24">
      <section
        aria-labelledby="missing-file-title"
        className="flex max-w-[620px] flex-col gap-3 rounded-[var(--radius-lg)] border border-dashed border-line px-6 py-5"
      >
        <h2 id="missing-file-title" className="m-0 flex items-center gap-2 text-[15px] font-semibold">
          <FileX aria-hidden="true" className="size-4 flex-none text-muted" />
          {t("create.missing")}
        </h2>
        <p className="m-0 text-[13px] text-muted">{t("create.hint", { file: name })}</p>
        {lock ? (
          <p role="note" className="m-0 text-[12.5px] text-warn">
            {t("create.locked", { reason: errorText(lock) })}
          </p>
        ) : null}
        <div>
          <Button icon={<FilePlus aria-hidden="true" className="size-4" />} disabled={busy || lock !== null} onClick={() => void create()}>
            {busy ? t("create.creating") : t("create.action", { file: name })}
          </Button>
        </div>
        {error ? (
          <p role="alert" className="m-0 text-[12.5px] text-warn">
            <ErrorText error={error} />
          </p>
        ) : null}
      </section>
    </div>
  );
}
