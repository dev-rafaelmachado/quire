import type { CmdError } from "../ipc";
import { type MessageKey, t } from "./index";
import { ptBR } from "./pt-BR";

/** Translates a backend error by its stable code (DEB-02). The backend text, in English, is
 *  never the message; it is only offered as detail. */
export function errorText(error: Pick<CmdError, "code">): string {
  const key = `errors.${error.code}`;
  return error.code in ptBR.errors ? t(key as MessageKey) : t("errors.unknown");
}

const USER_STATE = /^local state: cannot write (\S+?)(?: for (.+))?: (disk full|no permission|write failed)$/;
const REASON = { "disk full": "errors.userStateReasonFull", "no permission": "errors.userStateReasonDenied", "write failed": "errors.userStateReasonOther" } as const;

/** The detail of a backend error, folded under "Detalhes". Local state failures are read in the
 *  app's language and name the spec file by its path in the spec (`<spec>/<file>`), not by the
 *  copy's full path (Iris, T14); any other detail stays the backend text. */
export function errorDetail(error: Pick<CmdError, "code" | "message">): string {
  if (!error.code.startsWith("user_state_")) return error.message;
  const m = USER_STATE.exec(error.message);
  if (!m) return error.message;
  const [, file = "", identity, reason = "write failed"] = m;
  const params = { file, reason: t(REASON[reason as keyof typeof REASON]) };
  if (identity === undefined) return t("errors.userStateDetailNoTarget", params);
  // `<copy>::<spec>/<file>`: the copy is already on screen, the spec path says which file.
  const target = identity.includes("::") ? identity.slice(identity.lastIndexOf("::") + 2) : identity.split("/").slice(-2).join("/");
  return t("errors.userStateDetail", { ...params, target });
}
