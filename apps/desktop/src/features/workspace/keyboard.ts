// Keyboard model of the sidebar list (B4b): the items in screen order, project headers and the
// specs under each open project, and where the focus goes when the focused one disappears.
import type { ProjectSummary, SpecSummary } from "../../lib/ipc";

/** An item of the list: a project header (no parent) or a spec under its project. */
export interface ListEntry {
  id: string;
  parent: string | null;
}

export const projectItem = (project: Pick<ProjectSummary, "key">): string => `p:${project.key}`;
export const specItem = (spec: Pick<SpecSummary, "id">): string => `s:${spec.id}`;

/** The items ↑/↓, Home and End go through: each project header, then its specs unless it is
 *  collapsed (KSB-01). */
export function listEntries(projects: readonly ProjectSummary[], collapsed: Readonly<Record<string, true>>): ListEntry[] {
  const out: ListEntry[] = [];
  for (const p of projects) {
    const id = projectItem(p);
    out.push({ id, parent: null });
    if (!collapsed[p.key]) for (const s of p.specs) out.push({ id: specItem(s), parent: id });
  }
  return out;
}

/** Where the focus goes when `removed`, the focused item of `before`, is not in the list any more
 *  (KSB-02): the next visible sibling, else the previous one, else its project, else the nearest
 *  item after or before it. Null when nothing of `before` is left: the caller then focuses the
 *  first item, or the control of the empty list. */
export function focusAfterRemoval(before: readonly ListEntry[], removed: string, now: ReadonlySet<string>): string | null {
  if (now.has(removed)) return removed;
  const at = before.findIndex((e) => e.id === removed);
  if (at < 0) return null;
  const parent = before[at]?.parent ?? null;
  const after = before.slice(at + 1).filter((e) => now.has(e.id));
  const ahead = before.slice(0, at).reverse().filter((e) => now.has(e.id));
  const sibling = (e: ListEntry) => e.parent === parent;
  return (
    after.find(sibling)?.id ??
    ahead.find(sibling)?.id ??
    (parent !== null && now.has(parent) ? parent : null) ??
    after[0]?.id ??
    ahead[0]?.id ??
    null
  );
}
