import { TriangleAlert } from "lucide-react";
import { t } from "../../lib/i18n";
import { Button } from "../../ui";
import { useEditor } from "../editor/store";
import { useConflict } from "./store";

/** Fixed notice over the editor when the file changed or was deleted on disk while the buffer
 *  has unsaved changes. It never blocks the editing (CNF-05, CNF-07). Once the changes are undone
 *  it stops talking of them and offers the disk text (AJU-06). It is not loaded on its own: that
 *  would drop the redo, the only place the undone changes still are. */
export function DiskNotice() {
  const notice = useConflict((s) => s.notice);
  const openDialog = useConflict((s) => s.openDialog);
  const reload = useConflict((s) => s.reload);
  const busy = useConflict((s) => s.busy);
  const dirty = useEditor((s) => s.dirty);
  if (!notice) return null;
  const deleted = notice === "deleted";
  const text = dirty
    ? t(deleted ? "conflict.noticeDeleted" : "conflict.noticeChanged")
    : t(deleted ? "conflict.noticeDeletedClean" : "conflict.noticeChangedClean");
  return (
    <div role="status" className="flex flex-none flex-wrap items-center gap-2 border-b border-line bg-warn-bg px-6 py-1.5 text-[12.5px] text-warn">
      <TriangleAlert aria-hidden="true" className="size-4 flex-none" />
      <span className="min-w-0 flex-1">{text}</span>
      {dirty || deleted ? (
        <Button onClick={() => void openDialog()}>{t("conflict.options")}</Button>
      ) : (
        <Button disabled={busy} onClick={() => void reload()}>
          {t("conflict.reload")}
        </Button>
      )}
    </div>
  );
}
