// Keyboard of the task list (B4c, KTS-01, KTS-02), on the generic roving focus of B4a (KBD-05):
// one tab stop for the list, ↑/↓, Home and End between the task rows of the open phases, Enter
// for the detail, `n` for the next pending task (R1) and Space for the checkbox. The keys are
// read on the rows (and `n` on the list), so nothing fires while typing in a field or in the
// editor, whose keys stay its own (KTS-04).
import type { FocusEvent as ReactFocusEvent } from "react";
import { create } from "zustand";
import { columnMode, useColumns } from "../../app/columns";
import { t } from "../../lib/i18n";
import type { PhaseView, Task } from "../../lib/ipc";
import type { ItemProps } from "../../ui/roving";
import { editable } from "../../ui/shortcuts";
import { useEditor } from "../editor/store";
import type { ListEntry } from "../workspace/keyboard";
import { phaseKey } from "./model";
import { type TaskFilter, useTasks } from "./store";

/** The roving value of a task row: id and line, since a task id may repeat in a broken file. */
export const taskItem = (task: Pick<Task, "id" | "line">): string => `${task.id}@${task.line}`;

/** Keyboard props of a task row, from the list: the roving ones, and focus tracking so the
 *  focus survives its row leaving. */
export type RowKeys = (task: Task) => Omit<ItemProps, "onFocus"> & {
  onFocus: (e: ReactFocusEvent<HTMLElement>) => void;
  onBlur: (e: ReactFocusEvent<HTMLElement>) => void;
};

/** The rows ↑/↓, Home and End go through, in screen order: the tasks of each open phase the
 *  filter shows. The phase is the parent, for where the focus goes when a row leaves (KSB-02). */
export function taskEntries(phases: readonly PhaseView[], expanded: ReadonlySet<string>, filter: TaskFilter): ListEntry[] {
  const out: ListEntry[] = [];
  phases.forEach((phase, index) => {
    const key = phaseKey(phase, index);
    if (!expanded.has(key)) return;
    for (const task of phase.tasks) if (filter === "all" || !task.done) out.push({ id: taskItem(task), parent: key });
  });
  return out;
}

interface LiveState {
  /** What the list's live region says now; `seq` makes the same sentence said twice heard twice. */
  message: { text: string; seq: number } | null;
}

/** The task list's polite live region (the queue and the sidebar do the same). */
export const useTasksLive = create<LiveState>(() => ({ message: null }));
let liveSeq = 0;

export function announce(text: string): void {
  useTasksLive.setState({ message: { text, seq: ++liveSeq } });
}

/** Why Space on a row writes nothing now, or null when it may write (KTS-02). A modal dialog
 *  that is not around the row (the palette, the shortcut sheet, unsaved changes) keeps the key;
 *  so do the opt-in off, the file locked or being written, and `tasks.md` dirty in the editor. */
export function toggleBlock(row: Element): string | null {
  const modal = [...document.querySelectorAll('[aria-modal="true"], [role="alertdialog"]')].some((m) => !m.contains(row));
  if (modal) return "modal";
  const { view, toggling } = useTasks.getState();
  if (!view?.checkbox) return t("shortcuts.tasks.off");
  const editor = useEditor.getState();
  if (view.locked || toggling !== null || (editor.dirty && editor.buffer?.name === "tasks.md")) return t("shortcuts.tasks.blocked");
  return null;
}

/** Space on a task row: exactly what a click on its checkbox does (`toggle`, with the same
 *  fingerprint and the same handling of a file that changed underneath, CHK-03), only when
 *  `toggleBlock` lets it. Says what happened in the list's live region. */
export async function toggleFromKey(task: Task, row: Element): Promise<void> {
  const block = toggleBlock(row);
  if (block === "modal") return;
  if (block !== null) {
    announce(block);
    return;
  }
  await useTasks.getState().toggle(task);
  const s = useTasks.getState();
  // A file that changed underneath, or a failed write, already shows in the bar (role=status).
  if (s.changedNotice || s.toggleError) return;
  const now = s.view?.phases.flatMap((p) => p.tasks).find((x) => x.id === task.id && x.line === task.line);
  if (now && now.done !== task.done) announce(t(now.done ? "shortcuts.tasks.done" : "shortcuts.tasks.undone", { id: task.id }));
}

/** `n` in the list: the next pending task (R1, from the core), selected, its phase opened and
 *  its row focused; with none, the live region says so. */
export function goNext(): void {
  const next = useTasks.getState().view?.next;
  if (next) useTasks.getState().revealTask(next);
  else announce(t("shortcuts.tasks.noNext"));
}

/** Whether a key press in the list is `n`: no modifier (Shift is a capital N, still the key),
 *  not typed into a field. */
export function isNextKey(e: Pick<KeyboardEvent, "key" | "ctrlKey" | "altKey" | "metaKey" | "target">): boolean {
  return e.key.toLowerCase() === "n" && !e.ctrlKey && !e.altKey && !e.metaKey && !editable(e.target);
}

/** Opening a task shows its detail: the right column already does when docked; a narrow window
 *  opens it as a panel over the list (it gives the focus back to the row when it closes). */
export function openDetail(): void {
  const columns = useColumns.getState();
  if (columnMode("right", window.innerWidth, columns.collapsed.right, columns.open) === "closed") columns.setOpen("right");
}
