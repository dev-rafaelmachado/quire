import type { CmdError } from "../ipc";
import { type MessageKey, t } from "./index";
import { ptBR } from "./pt-BR";

/** The history refused for the version of `git`: the message ends with the one that was found. */
const NEEDS_GIT = new Set(["partial_clone_old_git", "clone_not_checked"]);
const GIT_FOUND = /, found (.+)$/;

/** Translates a backend error by its stable code (DEB-02). The backend text, in English, is
 *  never the message; it is only offered as detail. */
export function errorText(error: Pick<CmdError, "code"> & Partial<Pick<CmdError, "message">>): string {
  const key = `errors.${error.code}`;
  const text = error.code in ptBR.errors ? t(key as MessageKey) : t("errors.unknown");
  const found = NEEDS_GIT.has(error.code) ? GIT_FOUND.exec(error.message ?? "")?.[1] : undefined;
  return found === undefined ? text : t("errors.gitFound", { reason: text, found });
}

/** Why a file was not read, as the queue and the status of a spec say it: the translation of the
 *  code when Quire refused it (MSG-04), else the words of the system as they came. */
export function failureReason(reason: string): string {
  return reason in ptBR.errors ? errorText({ code: reason }) : reason;
}

const USER_STATE = /^local state: cannot (read|write) (\S+?)(?: for (.+))?: (disk full|no permission|not private|not on a local disk|reached through a link|shared with other users|write failed|read failed)$/;
const REASON = {
  "disk full": "errors.userStateReasonFull",
  "no permission": "errors.userStateReasonDenied",
  "not private": "errors.userStateReasonPrivate",
  "not on a local disk": "errors.userStateReasonNotLocal",
  "reached through a link": "errors.userStateReasonLink",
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

/** Why the local state could not be read or written, in the app's language. `null` for any other
 *  error or a message it cannot read. */
export function userStateReason(error: Pick<CmdError, "code" | "message">): string | null {
  const reason = error.code.startsWith("user_state_") ? USER_STATE.exec(error.message)?.[4] : undefined;
  return reason === undefined ? null : t(REASON[reason as keyof typeof REASON]);
}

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
