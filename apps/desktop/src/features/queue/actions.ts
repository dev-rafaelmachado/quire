// "Marcar como visto" and "Pular por agora" straight from the queue (T32, QAC-01..QAC-06).
//
// Seeing uses the T14 mark (`useSeen.markFiles`, undone by `undo_seen`), and only rows whose
// every reason the core says seeing clears (`clearedBySeen`, R1: from the triage data, never from
// the text) offer it. Skipping lives in this session's memory only: a skip keeps the row's
// fingerprint, and the row stays out of the queue while the core still gives it the same one.
import { create } from "zustand";
import { t } from "../../lib/i18n";
import type { QueueView, SignalKind } from "../../lib/ipc";
import { useSeen } from "../seen/store";
import { ariaKeys } from "../shortcuts/catalog";
import { type GroupRow, kindLabel, reasonText, rowsOf, specName } from "./model";
import { useQueue } from "./store";

/** The keys of the focused row, as written for `aria-keyshortcuts` (QAC-06). Plain letters, so
 *  they never meet ↑/↓, Enter, `/`, Alt+←, Alt+Home, Ctrl+1…5, Ctrl+[ ], Ctrl+B, Ctrl+Shift+B,
 *  Ctrl+K or the zoom keys; they only act on a focused row, never while typing. */
export const SEEN_KEY = ariaKeys("queueSeen");
export const SKIP_KEY = ariaKeys("queueSkip");

/** What a skip remembers of a row: every signal it had, as the core keyed it. A reason's key
 *  hashes all the signal says (kind, copy, origin, detail and date: the gate record, the file's
 *  modification time), so any new or changed signal gives the row another fingerprint. A
 *  divergence has no keys: its versions (which copies share a content) and its date stand in. */
export function rowFingerprint(row: GroupRow): string {
  if (row.type === "reason") return [...row.reasons.map((r) => r.key)].sort().join("|");
  const versions = row.divergence.versions.map((v) => v.map((c) => c.identity.copy).sort().join(",")).sort();
  return `diverged|${versions.join(";")}|${row.divergence.at ?? ""}`;
}

/** The kind that keeps "Marcar como visto" off a row: the first of its reasons that seeing does
 *  not clear, or `null` when seeing clears every one (QAC-04). A divergence never goes by seeing. */
export function notSeeable(row: GroupRow): SignalKind | null {
  if (row.type === "diverged") return "diverged";
  if (row.reasons.length === 0) return row.kind;
  return row.reasons.find((r) => !r.clearedBySeen)?.signal.kind ?? null;
}

/** The files a seeable row lists ("alterada" reasons), once each. */
export function seenFiles(row: GroupRow): string[] {
  if (row.type !== "reason") return [];
  return [...new Set(row.reasons.flatMap((r) => (r.signal.origin.kind === "changed" ? [r.signal.origin.file] : [])))];
}

/** How the announcements name a row: "spec.md em ACME-310 …", "Gate falhou em ACME-101 …". */
export function rowSubject(row: GroupRow): string {
  const what = row.type === "reason" && row.kind === "changed" ? reasonText(row) : kindLabel(row.type === "diverged" ? "diverged" : row.kind);
  return t("queue.actions.subject", { what, spec: specName(row.group) });
}

/** The rows the screen shows, split: the queue proper (groups with what is left in them) and
 *  "Pulados". A row whose fingerprint moved is no longer skipped; a row being marked as seen is
 *  left out of both until the core answers. */
export interface Split {
  groups: { group: QueueView["groups"][number]; rows: GroupRow[] }[];
  skipped: GroupRow[];
}

export function splitRows(view: QueueView, skips: Readonly<Record<string, string>>, pending: Readonly<Record<string, true>>): Split {
  const groups: Split["groups"] = [];
  const skipped: GroupRow[] = [];
  for (const group of view.groups) {
    const rows: GroupRow[] = [];
    for (const row of rowsOf(group)) {
      if (pending[row.id]) continue;
      if (skips[row.id] === rowFingerprint(row)) skipped.push(row);
      else rows.push(row);
    }
    if (rows.length > 0) groups.push({ group, rows });
  }
  return { groups, skipped };
}

/** Where the focus goes once a row leaves: the rows after it, then the ones before it, nearest
 *  first; with none left, the empty state's heading (QAC-05). */
export interface FocusAfter {
  ids: string[];
  empty: boolean;
}

export function focusAround(ids: readonly string[], id: string): FocusAfter {
  const i = ids.indexOf(id);
  if (i < 0) return { ids: [], empty: true };
  return { ids: [...ids.slice(i + 1), ...ids.slice(0, i).reverse()], empty: true };
}

/** What the queue's live region says besides the "Visto" bar (QAC-05). */
export type Said =
  | { kind: "skipped"; text: string; rowId: string; subject: string }
  | { kind: "unskipped"; text: string }
  | { kind: "noSeen"; text: string };

interface ActionsState {
  /** Row id → fingerprint at the skip. Memory only: gone when Quire opens again (QAC-02). */
  skips: Readonly<Record<string, string>>;
  skippedOpen: boolean;
  /** Rows being marked as seen: out of the queue at once, back if the core still lists them. */
  pending: Readonly<Record<string, true>>;
  /** The row the last "Marcar como visto" took out, for the focus after "Desfazer". */
  lastSeen: string | null;
  focusAfter: FocusAfter | null;
  said: Said | null;
  setSkippedOpen: (open: boolean) => void;
  skip: (row: GroupRow, focus: FocusAfter) => void;
  unskip: (row: GroupRow, focus: FocusAfter) => void;
  markSeen: (row: GroupRow, focus: FocusAfter) => Promise<void>;
  /** "Marcar como visto" asked of a row seeing does not clear: says why (QAC-04). */
  explain: (row: GroupRow) => void;
  /** Focus is wanted on `ids` (the first one on screen), as after an undo. */
  focusLater: (focus: FocusAfter | null) => void;
  hush: () => void;
  reset: () => void;
}

const INITIAL = { skips: {}, skippedOpen: false, pending: {}, lastSeen: null, focusAfter: null, said: null } as const;

function without<V>(map: Readonly<Record<string, V>>, id: string): Record<string, V> {
  const next = { ...map };
  delete next[id];
  return next;
}

export const useQueueActions = create<ActionsState>((set) => ({
  ...INITIAL,
  setSkippedOpen: (skippedOpen) => set({ skippedOpen }),
  skip: (row, focus) => {
    const subject = rowSubject(row);
    useSeen.getState().dismiss();
    set(({ skips }) => ({
      skips: { ...skips, [row.id]: rowFingerprint(row) },
      focusAfter: focus,
      said: { kind: "skipped", text: t("queue.actions.skipped", { subject }), rowId: row.id, subject },
    }));
  },
  unskip: (row, focus) => {
    useSeen.getState().dismiss();
    set(({ skips }) => ({
      skips: without(skips, row.id),
      focusAfter: focus,
      said: { kind: "unskipped", text: t("queue.actions.unskipped", { subject: rowSubject(row) }) },
    }));
  },
  markSeen: async (row, focus) => {
    const files = seenFiles(row);
    if (notSeeable(row) !== null || files.length === 0 || row.type !== "reason" || useSeen.getState().busy) return;
    set(({ pending }) => ({ pending: { ...pending, [row.id]: true }, focusAfter: focus, said: null, lastSeen: row.id }));
    try {
      await useSeen.getState().markFiles(row.copy.instanceId, files, rowSubject(row));
      // The core is the truth: the row stays out only if the new queue no longer lists it.
      await useQueue.getState().load();
    } finally {
      set(({ pending }) => ({ pending: without(pending, row.id) }));
    }
  },
  explain: (row) => {
    const kind = notSeeable(row);
    if (kind === null) return;
    useSeen.getState().dismiss();
    set({ said: { kind: "noSeen", text: t("queue.actions.noSeen", { subject: rowSubject(row), why: t(`queue.actions.why.${kind}`) }) } });
  },
  focusLater: (focusAfter) => set({ focusAfter }),
  hush: () => set({ said: null }),
  reset: () => set({ ...INITIAL }),
}));

/** Undoes the skip the live region last announced; the row comes back with the focus on it. */
export function undoSkip(view: QueueView | null): void {
  const said = useQueueActions.getState().said;
  if (said?.kind !== "skipped" || !view) return;
  const row = view.groups.flatMap(rowsOf).find((r) => r.id === said.rowId);
  if (row) useQueueActions.getState().unskip(row, { ids: [row.id], empty: false });
  else useQueueActions.getState().hush();
}
