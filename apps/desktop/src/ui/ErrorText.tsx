import { CircleX } from "lucide-react";
import type { ReactNode } from "react";
import { errorDetail, errorText } from "../lib/i18n/errors";
import { cx } from "./cx";
import { t } from "../lib/i18n";
import type { CmdError } from "../lib/ipc";

/** The backend text of an error, folded away: it is detail, never the message. English, except
 *  where `errorDetail` reads it in the app's language. */
export function ErrorDetail({ error }: { error: CmdError }) {
  if (!error.message) return null;
  return (
    <details className="inline-block align-top">
      <summary className="ml-1 cursor-pointer text-faint underline decoration-dotted">{t("errors.details")}</summary>
      <span className="block font-code text-xs break-all text-faint">{errorDetail(error)}</span>
    </details>
  );
}

/** A translated backend error with the backend detail folded away (DEB-02). */
export function ErrorText({ error, className }: { error: CmdError; className?: string }) {
  return (
    <span className={className}>
      {errorText(error)}
      <ErrorDetail error={error} />
    </span>
  );
}

/** A failed save: the failure colour with an ✕ and a word, never colour alone (ERR-02). */
export function SaveFailure({ error, className, children }: { error: CmdError; className?: string; children?: ReactNode }) {
  return (
    <p role="alert" className={cx("m-0 flex flex-wrap items-center gap-x-3 gap-y-1 bg-err-bg text-[12.5px] text-err", className)}>
      <span className="inline-flex flex-none items-center gap-1.5 font-semibold">
        <CircleX aria-hidden="true" className="size-4 flex-none" />
        {t("editor.saveFailed")}
      </span>
      <ErrorText error={error} className="min-w-0 flex-1 text-text" />
      {children}
    </p>
  );
}
