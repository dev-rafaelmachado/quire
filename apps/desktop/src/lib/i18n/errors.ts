import type { CmdError } from "../ipc";
import { type MessageKey, t } from "./index";
import { ptBR } from "./pt-BR";

/** Translates a backend error by its stable code (DEB-02). The backend text, in English, is
 *  never the message; it is only offered as detail. */
export function errorText(error: Pick<CmdError, "code">): string {
  const key = `errors.${error.code}`;
  return error.code in ptBR.errors ? t(key as MessageKey) : t("errors.unknown");
}

const USER_STATE = /^local state: cannot (read|write) (\S+?)(?: for (.+))?: (disk full|no permission|not private|shared with other users|write failed|read failed)$/;
const REASON = {
  "disk full": "errors.userStateReasonFull",
  "no permission": "errors.userStateReasonDenied",
  "not private": "errors.userStateReasonPrivate",
  "shared with other users": "errors.userStateReasonShared",
  "write failed": "errors.userStateReasonWrite",
  "read failed": "errors.userStateReasonRead",
} as const;
/** What each file of the local state keeps, in words: the user never sees the file name (T15). */
const WHAT: Record<string, MessageKey> = {
  "seen.sqlite": "errors.userStateWhatSeen",
  "navigation.json": "errors.userStateWhatNavigation",
  "user-state": "errors.userStateWhatFolder",
};

/** A local state failure as a clause in the app's language, to follow "Não deu para …:":
 *  what the app could not read or write, said by what it keeps, and why. `null` for any other
 *  error or a message it cannot read. */
export function errorCause(error: Pick<CmdError, "code" | "message">): string | null {
  if (!error.code.startsWith("user_state_")) return null;
  const m = USER_STATE.exec(error.message);
  if (!m) return null;
  const [, op = "write", file = "", identity, reason = "write failed"] = m;
  const params = {
    verb: t(op === "read" ? "errors.userStateRead" : "errors.userStateWrite"),
    what: t(WHAT[file] ?? "errors.userStateWhatOther"),
    reason: t(REASON[reason as keyof typeof REASON]),
  };
  if (identity === undefined) return t("errors.userStateCause", params);
  // `<copy>::<spec>/<file>`: the copy is already on screen, the spec path says which file.
  const target = identity.includes("::") ? identity.slice(identity.lastIndexOf("::") + 2) : identity.split("/").slice(-2).join("/");
  return t("errors.userStateCauseFor", { ...params, target });
}

/** The detail of a backend error, folded under "Detalhes". A local state failure is one
 *  sentence in the app's language that names the spec file by its path in the spec, not by the
 *  copy's full path (Iris, T14); any other detail stays the backend text. */
export function errorDetail(error: Pick<CmdError, "code" | "message">): string {
  const cause = errorCause(error);
  return cause === null ? error.message : `${cause.charAt(0).toUpperCase()}${cause.slice(1)}.`;
}
