// The shortcut catalog (B4c, KTS-03): every key binding of the app, once. The shortcut sheet
// renders it by area, and tooltips, `aria-keyshortcuts` and the palette's hints read their keys
// from here, so a binding is written in one place. A new shortcut is one more entry; the test
// next to this file refuses two entries with the same keys where both can act (QAC-06).
//
// Keys are tokens, not text: `Ctrl`, `Shift`, `Alt`, `Space`, `Enter`, `Esc`, `Home`, `End`,
// the four arrows (`ArrowUp`…) or the character the key types (`=`, `?`, `V`). A combination is
// the modifiers then the key. The text shown (`Ctrl+=`, `↑`, `Espaço`) and the value of
// `aria-keyshortcuts` (`Control+=`, `ArrowUp`, `Space`) are both derived from the tokens.
import { type MessageKey, t } from "../../lib/i18n";

export type Combo = readonly string[];

/** Where the sheet lists an entry, in this order. */
export const AREAS = ["general", "zoom", "sidebar", "queue", "tasks", "tabs", "editor", "palette"] as const;
export type ShortcutArea = (typeof AREAS)[number];

/** Where a binding acts. `global` acts in the whole window, so it may not share keys with any
 *  other entry; the others act only with the focus (or the screen) of their component, so the
 *  same keys may mean different things in two of them, never twice in the same one. */
export type ShortcutScope = "global" | "tabs" | "tablist" | "editor" | "sidebar" | "queue" | "tasks" | "palette";

export interface ShortcutEntry {
  readonly id: string;
  readonly area: ShortcutArea;
  readonly scope: ShortcutScope;
  /** Every combination that runs the action; the first is the one tooltips show. */
  readonly combos: readonly Combo[];
  /** What it does, in the sheet. */
  readonly action: MessageKey;
  /** The combos are a run (`Ctrl+1` … `Ctrl+5`), shown as `Ctrl+1…5`. */
  readonly range?: boolean;
}

const ctrl = (key: string): Combo => ["Ctrl", key];

export const CATALOG = [
  // General: anywhere in the window.
  { id: "palette", area: "general", scope: "global", combos: [ctrl("K")], action: "shortcuts.action.palette" },
  { id: "fullSearch", area: "general", scope: "global", combos: [["Ctrl", "Shift", "F"]], action: "shortcuts.action.fullSearch" },
  { id: "sheet", area: "general", scope: "global", combos: [["?"]], action: "shortcuts.action.sheet" },
  { id: "back", area: "general", scope: "global", combos: [["Alt", "ArrowLeft"]], action: "shortcuts.action.back" },
  { id: "forward", area: "general", scope: "global", combos: [["Alt", "ArrowRight"]], action: "shortcuts.action.forward" },
  { id: "home", area: "general", scope: "global", combos: [["Alt", "Home"]], action: "shortcuts.action.home" },
  { id: "sidebar", area: "general", scope: "global", combos: [ctrl("B")], action: "shortcuts.action.sidebar" },
  { id: "rightColumn", area: "general", scope: "global", combos: [["Ctrl", "Shift", "B"]], action: "shortcuts.action.rightColumn" },
  { id: "close", area: "general", scope: "global", combos: [["Esc"]], action: "shortcuts.action.close" },
  // Zoom of the app (T31, ZOM-01).
  { id: "zoomIn", area: "zoom", scope: "global", combos: [ctrl("="), ctrl("+")], action: "shortcuts.action.zoomIn" },
  { id: "zoomOut", area: "zoom", scope: "global", combos: [ctrl("-")], action: "shortcuts.action.zoomOut" },
  { id: "zoomReset", area: "zoom", scope: "global", combos: [ctrl("0")], action: "shortcuts.action.zoomReset" },
  // Sidebar list (T20, KSB-01): with the focus on a project or a spec.
  { id: "sidebarMove", area: "sidebar", scope: "sidebar", combos: [["ArrowUp"], ["ArrowDown"]], action: "shortcuts.action.sidebarMove" },
  { id: "sidebarEnds", area: "sidebar", scope: "sidebar", combos: [["Home"], ["End"]], action: "shortcuts.action.sidebarEnds" },
  { id: "sidebarCollapse", area: "sidebar", scope: "sidebar", combos: [["ArrowLeft"]], action: "shortcuts.action.sidebarCollapse" },
  { id: "sidebarExpand", area: "sidebar", scope: "sidebar", combos: [["ArrowRight"]], action: "shortcuts.action.sidebarExpand" },
  { id: "sidebarOpen", area: "sidebar", scope: "sidebar", combos: [["Enter"]], action: "shortcuts.action.sidebarOpen" },
  // "Precisa de mim" (QUE-07; T32, QAC-06): V and P act on the focused row.
  { id: "queueMove", area: "queue", scope: "queue", combos: [["ArrowUp"], ["ArrowDown"]], action: "shortcuts.action.queueMove" },
  { id: "queueEnds", area: "queue", scope: "queue", combos: [["Home"], ["End"]], action: "shortcuts.action.queueEnds" },
  { id: "queueOpen", area: "queue", scope: "queue", combos: [["Enter"]], action: "shortcuts.action.queueOpen" },
  { id: "queueFilter", area: "queue", scope: "queue", combos: [["/"]], action: "shortcuts.action.queueFilter" },
  { id: "queueSeen", area: "queue", scope: "queue", combos: [["V"]], action: "shortcuts.action.queueSeen" },
  { id: "queueSkip", area: "queue", scope: "queue", combos: [["P"]], action: "shortcuts.action.queueSkip" },
  // Task list (B4c, KTS-01, KTS-02): with the focus on a task.
  { id: "tasksMove", area: "tasks", scope: "tasks", combos: [["ArrowUp"], ["ArrowDown"]], action: "shortcuts.action.tasksMove" },
  { id: "tasksEnds", area: "tasks", scope: "tasks", combos: [["Home"], ["End"]], action: "shortcuts.action.tasksEnds" },
  { id: "tasksOpen", area: "tasks", scope: "tasks", combos: [["Enter"]], action: "shortcuts.action.tasksOpen" },
  { id: "tasksNext", area: "tasks", scope: "tasks", combos: [["N"]], action: "shortcuts.action.tasksNext" },
  { id: "tasksToggle", area: "tasks", scope: "tasks", combos: [["Space"]], action: "shortcuts.action.tasksToggle" },
  // Spec tabs (B4a, KBD-01, KBD-02).
  { id: "tabNth", area: "tabs", scope: "tabs", combos: ["1", "2", "3", "4", "5"].map(ctrl), action: "shortcuts.action.tabNth", range: true },
  { id: "tabPrev", area: "tabs", scope: "tabs", combos: [ctrl("[")], action: "shortcuts.action.tabPrev" },
  { id: "tabNext", area: "tabs", scope: "tabs", combos: [ctrl("]")], action: "shortcuts.action.tabNext" },
  { id: "tabArrows", area: "tabs", scope: "tablist", combos: [["ArrowLeft"], ["ArrowRight"]], action: "shortcuts.action.tabArrows" },
  { id: "tabEnds", area: "tabs", scope: "tablist", combos: [["Home"], ["End"]], action: "shortcuts.action.tabEnds" },
  // Editor (EDT-05); CodeMirror's own keys stay with it (KTS-04).
  { id: "save", area: "editor", scope: "editor", combos: [ctrl("S")], action: "shortcuts.action.save" },
  // The marks of the structure lint (LED-01).
  { id: "problemNext", area: "editor", scope: "editor", combos: [["F8"]], action: "shortcuts.action.problemNext" },
  { id: "problemPrev", area: "editor", scope: "editor", combos: [["Shift", "F8"]], action: "shortcuts.action.problemPrev" },
  // Command palette (CMD-01).
  { id: "paletteMove", area: "palette", scope: "palette", combos: [["ArrowUp"], ["ArrowDown"]], action: "shortcuts.action.paletteMove" },
  { id: "paletteRun", area: "palette", scope: "palette", combos: [["Enter"]], action: "shortcuts.action.paletteRun" },
  { id: "paletteContent", area: "palette", scope: "palette", combos: [["/"]], action: "shortcuts.action.paletteContent" },
] as const satisfies readonly ShortcutEntry[];

export type ShortcutId = (typeof CATALOG)[number]["id"];

const byId = new Map<string, ShortcutEntry>(CATALOG.map((e) => [e.id, e]));

export function shortcut(id: ShortcutId): ShortcutEntry {
  return byId.get(id) as ShortcutEntry;
}

const SHOWN: Readonly<Record<string, string>> = { ArrowUp: "↑", ArrowDown: "↓", ArrowLeft: "←", ArrowRight: "→" };
const ARIA: Readonly<Record<string, string>> = { Ctrl: "Control", "+": "Plus", Esc: "Escape" };

/** A token as the reader sees it: arrows as arrows, Space in the language in use. */
export function keyText(token: string): string {
  if (token === "Space") return t("shortcuts.key.space");
  return SHOWN[token] ?? token;
}

/** `Ctrl+=`, `Alt+←`, `Espaço`. */
export function comboText(combo: Combo): string {
  return combo.map(keyText).join("+");
}

/** The keys of `id` as tooltips and hints write them: its first combination, or the run
 *  (`Ctrl+1…5`). */
export function keysText(id: ShortcutId): string {
  const e = shortcut(id);
  const first = e.combos[0] ?? [];
  if (e.range && e.combos.length > 1) return `${comboText(first)}…${keyText(e.combos.at(-1)?.at(-1) ?? "")}`;
  return comboText(first);
}

/** The value of `aria-keyshortcuts` for `id`: every combination, separated by spaces. */
export function ariaKeys(id: ShortcutId): string {
  return shortcut(id)
    .combos.map((c) => c.map((k) => ARIA[k] ?? k).join("+"))
    .join(" ");
}

/** Whether two entries can both act on the same key press: the same scope, or one of them acts
 *  everywhere. */
export function overlaps(a: Pick<ShortcutEntry, "scope">, b: Pick<ShortcutEntry, "scope">): boolean {
  return a.scope === b.scope || a.scope === "global" || b.scope === "global";
}

/** One combination as a comparable string, whatever the order of its modifiers. */
export function comboKey(combo: Combo): string {
  const mods = ["Ctrl", "Alt", "Shift"].filter((m) => combo.includes(m));
  const rest = combo.filter((k) => !mods.includes(k)).map((k) => (k.length === 1 ? k.toUpperCase() : k));
  return [...mods, ...rest].join("+");
}

/** Pairs of entries that would both answer the same key press (QAC-06); empty when none. */
export function collisions(entries: readonly ShortcutEntry[] = CATALOG): string[] {
  const out: string[] = [];
  entries.forEach((a, i) => {
    for (const b of entries.slice(i + 1)) {
      if (!overlaps(a, b)) continue;
      const theirs = new Set(b.combos.map(comboKey));
      for (const c of a.combos) if (theirs.has(comboKey(c))) out.push(`${a.id} / ${b.id}: ${comboKey(c)}`);
    }
  });
  return out;
}

/** The entries of each area, in the sheet's order. */
export function byArea(): { area: ShortcutArea; entries: ShortcutEntry[] }[] {
  return AREAS.map((area) => ({ area, entries: CATALOG.filter((e) => e.area === area) }));
}
