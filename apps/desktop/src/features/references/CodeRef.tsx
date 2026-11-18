// A `path:line` of the repository outside the spec folder (REF-09): the app does not show code,
// so it offers to open the file in the system's default application or to copy `path:line`.
// The backend opens only an existing file under the repository root.
import { type ReactNode, useEffect, useRef, useState } from "react";
import { t } from "../../lib/i18n";
import { asCmdError, commands } from "../../lib/ipc";
import { useSpecView } from "../spec-view/store";
import { displayed } from "../spec-view/labels";

export function CodeRef({ path, line, children }: { path: string; line: number | null; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const box = useRef<HTMLSpanElement>(null);
  const cited = line !== null ? `${path}:${line}` : path;
  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (box.current && !box.current.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);
  const instance = () => {
    const d = useSpecView.getState().detail;
    return d ? displayed(d)?.id : undefined;
  };
  const openFile = () => {
    const id = instance();
    setOpen(false);
    if (id === undefined) return;
    commands.openInDefaultApp(id, path).catch((e: unknown) => setMessage(asCmdError(e).message));
  };
  const copy = () => {
    setOpen(false);
    void navigator.clipboard
      ?.writeText(cited)
      .then(() => setMessage(t("references.code.copied", { path: cited })))
      .catch(() => undefined);
  };
  return (
    <span ref={box} className="ref-code-box">
      <button type="button" className="ref-link ref-code-link" aria-haspopup="menu" aria-expanded={open} aria-label={t("references.code.menu", { path: cited })} onClick={() => setOpen((o) => !o)}>
        {children}
      </button>
      {open ? (
        <span role="menu" className="ref-menu">
          <button type="button" role="menuitem" onClick={openFile}>
            {t("references.code.open")}
          </button>
          <button type="button" role="menuitem" onClick={copy}>
            {t("references.code.copy", { path: cited })}
          </button>
        </span>
      ) : null}
      {message ? (
        <span role="status" className="sr-only">
          {message}
        </span>
      ) : null}
    </span>
  );
}
