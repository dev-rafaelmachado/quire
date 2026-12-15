// What the "Precisa de mim" screen draws (A2b): rows built from the queue the core computed
// (A2a). The order, the weights and what counts as a reason are the core's; here a group only
// becomes rows (one per copy and kind of reason) and an origin becomes a file and a line.
import { t } from "../../lib/i18n";
import { failureReason } from "../../lib/i18n/errors";
import type { CopyRef, DivergenceView, Origin, QueueCopy, QueueFilter, QueueGroupView, QueueReason, SignalKind, WaitingView } from "../../lib/ipc";
import { worktreeName } from "../spec-view/labels";

/** Same weights as the core (A2a): the lower, the more urgent. */
export const WEIGHT: Readonly<Record<SignalKind, number>> = {
  "gate-failed": 1,
  unreadable: 1,
  "lint-error": 2,
  blocked: 3,
  "awaiting-review": 4,
  diverged: 5,
  "done-without-gate": 6,
  changed: 7,
};

export const KINDS = Object.keys(WEIGHT) as SignalKind[];

/** One reason of one copy, or several of the same kind (three lint errors are one row). */
export interface ReasonRow {
  type: "reason";
  id: string;
  group: QueueGroupView;
  copy: CopyRef;
  kind: SignalKind;
  reasons: QueueReason[];
  at: number | null;
}

/** The one divergence reason of a group (TRG-05). */
export interface DivergenceRow {
  type: "diverged";
  id: string;
  group: QueueGroupView;
  divergence: DivergenceView;
  at: number | null;
}

/** A task waiting for something else (a `ci` note): not a reason, listed apart. */
export interface WaitingRow {
  type: "waiting";
  id: string;
  item: WaitingView;
}

export type Row = ReasonRow | DivergenceRow | WaitingRow;
export type GroupRow = ReasonRow | DivergenceRow;

const SEP = "\u0000";

export function groupId(g: Pick<QueueGroupView, "project" | "spec">): string {
  return `${g.project}${SEP}${g.spec}`;
}

function latest(reasons: QueueReason[]): number | null {
  const dates = reasons.map((r) => r.signal.at).filter((v): v is number => v !== null);
  return dates.length > 0 ? Math.max(...dates) : null;
}

function reasonRows(group: QueueGroupView, copy: QueueCopy): ReasonRow[] {
  const byKind = new Map<SignalKind, QueueReason[]>();
  for (const r of copy.reasons) byKind.set(r.signal.kind, [...(byKind.get(r.signal.kind) ?? []), r]);
  return [...byKind].map(([kind, reasons]) => ({
    type: "reason",
    id: `${groupId(group)}${SEP}${copy.copy.identity.copy}${SEP}${kind}`,
    group,
    copy: copy.copy,
    kind,
    reasons,
    at: latest(reasons),
  }));
}

/** Rows of a group, most urgent first; the divergence reason takes its weight's place. */
export function rowsOf(group: QueueGroupView): GroupRow[] {
  const rows: GroupRow[] = group.copies.flatMap((c) => reasonRows(group, c));
  if (group.divergence) {
    rows.push({ type: "diverged", id: `${groupId(group)}${SEP}diverged`, group, divergence: group.divergence, at: group.divergence.at });
  }
  const weight = (r: GroupRow) => WEIGHT[r.type === "diverged" ? "diverged" : r.kind];
  // Stable: rows of equal weight keep the core's copy order.
  return rows.map((r, i) => [r, i] as const).sort(([a, i], [b, j]) => weight(a) - weight(b) || i - j).map(([r]) => r);
}

/** A waiting row is named by its copy and task, never by its line: a line added above the task
 *  keeps the same row, so the focus stays on it and comes back to it with Alt+← (119d). The
 *  same task listed twice (an id in two places) numbers the later ones. */
export function waitingRows(items: readonly WaitingView[]): WaitingRow[] {
  const seen = new Map<string, number>();
  return items.map((item) => {
    const base = `waiting${SEP}${item.copy.identity.copy}${SEP}${item.task}`;
    const n = seen.get(base) ?? 0;
    seen.set(base, n + 1);
    return { type: "waiting", id: n === 0 ? base : `${base}${SEP}${n}`, item };
  });
}

/** "branch · worktree", or the worktree alone without a branch. */
export function copyLabel(copy: CopyRef): string {
  const worktree = worktreeName(copy);
  return copy.branch ? t("queue.copy", { branch: copy.branch, worktree }) : worktree;
}

/** The spec folder of a copy, the part of its path that names it ("ACME-101-invoice-retry"). */
export function specFolder(copy: CopyRef): string {
  return copy.relPath.split("/").filter(Boolean).pop() ?? copy.identity.spec;
}

export function kindLabel(kind: SignalKind): string {
  return t(`queue.kinds.${kind}`);
}

/** The spec as the queue names it: the title, else the folder. */
export function specName(g: { title: string | null; spec: string }): string {
  return g.title ?? g.spec;
}

/** Longest note shown on a row; the rest is in the task itself. */
export const NOTE_MAX = 60;

/** The notes of the tasks as written (the core's `detail`), once each, cut at the end. */
export function taskNote(reasons: readonly QueueReason[]): string | null {
  const notes = [...new Set(reasons.map((r) => r.signal.detail?.trim() ?? "").filter((n) => n !== ""))];
  if (notes.length === 0) return null;
  const text = notes.join("; ");
  return text.length > NOTE_MAX ? `${text.slice(0, NOTE_MAX - 1).trimEnd()}…` : text;
}

/** What a row says besides its kind: the line, the file, the text of the blocker. */
export function reasonText(row: GroupRow): string {
  if (row.type === "diverged") {
    const copies = row.divergence.versions.reduce((n, v) => n + v.length, 0);
    return t("queue.detail.versions", { n: row.divergence.versions.length, copies: t("queue.detail.copies", { n: copies }) });
  }
  const first = row.reasons[0];
  if (!first) return "";
  const o = first.signal.origin;
  const n = row.reasons.length;
  switch (o.kind) {
    case "gate":
      return o.level ? t("queue.detail.gateLevel", { level: o.level, line: o.line }) : t("queue.detail.gate", { line: o.line });
    case "file":
      return t("queue.detail.file", { file: o.file, reason: failureReason(o.reason) });
    case "lint":
      return n > 1 ? t("queue.detail.lintMany", { n }) : t("queue.detail.lint", { rule: o.rule, file: o.file, line: o.line });
    case "blockers":
      return t("queue.detail.blockers", { text: o.text });
    case "task": {
      const ids = row.reasons.map((r) => (r.signal.origin.kind === "task" ? r.signal.origin.id : "")).filter(Boolean);
      const tasks = t("queue.detail.tasks", { n: ids.length, ids: ids.join(", ") });
      // "Aguardando você" covers review and manual tests alike: the note says which.
      const note = row.kind === "awaiting-review" ? taskNote(row.reasons) : null;
      return note ? t("queue.detail.tasksNote", { tasks, note }) : tasks;
    }
    case "changed": {
      // The file itself, never a count alone: "design.md", "design.md e mais 2".
      const files = [...new Set(row.reasons.map((r) => (r.signal.origin.kind === "changed" ? r.signal.origin.file : "")).filter(Boolean))];
      const [file = o.file] = files;
      return files.length > 1 ? t("queue.detail.changedMore", { file, n: files.length - 1 }) : file;
    }
    case "compare":
      return "";
  }
}

/** The file and line a reason opens; `null` file keeps the spec's default tab. */
export function originTarget(o: Origin): { file: string | null; line: number | null } {
  switch (o.kind) {
    case "gate":
      return { file: "gates.jsonl", line: o.line };
    case "file":
      return { file: o.file, line: null };
    case "lint":
      return { file: o.file, line: o.line };
    case "blockers":
      return { file: "summary.md", line: o.line };
    case "task":
      return { file: "tasks.md", line: o.line };
    case "changed":
      return { file: o.file, line: null };
    case "compare":
      return { file: null, line: null };
  }
}

export const NO_FILTER: QueueFilter = { projects: [], kinds: [] };

export function sameFilter(a: QueueFilter, b: QueueFilter): boolean {
  const same = <T,>(x: readonly T[], y: readonly T[]) => x.length === y.length && x.every((v) => y.includes(v));
  return same(a.projects, b.projects) && same(a.kinds, b.kinds);
}

export function isFiltered(f: QueueFilter): boolean {
  return f.projects.length > 0 || f.kinds.length > 0;
}
