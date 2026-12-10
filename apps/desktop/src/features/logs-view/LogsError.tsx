import { t } from "../../lib/i18n";
import { errorText } from "../../lib/i18n/errors";
import type { CmdError } from "../../lib/ipc";
import { ErrorDetail } from "../../ui";

/** A log file that exists but cannot be read: says so with the reason, which is not the same as
 *  "no gate recorded" (GAT-05). */
export function LogsError({ file, error }: { file: string; error: CmdError }) {
  return (
    <p role="alert" className="m-0 text-warn">
      {file === "gates.jsonl" ? t("logs.unreadable", { reason: errorText(error) }) : errorText(error)}
      <ErrorDetail error={error} />
    </p>
  );
}
