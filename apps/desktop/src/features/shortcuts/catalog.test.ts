import { afterEach, describe, expect, it } from "vitest";
import { shortcutColumn } from "../../app/columns";
import { zoomStep } from "../../app/zoom";
import { setLocale } from "../../lib/i18n";
import { en } from "../../lib/i18n/en";
import { ptBR } from "../../lib/i18n/pt-BR";
import { tabCommand } from "../../ui/shortcuts";
import { SEEN_KEY, SKIP_KEY } from "../queue/actions";
import { isHomeKey } from "../queue/home";
import { AREAS, ariaKeys, byArea, CATALOG, type Combo, collisions, comboText, keysText, type ShortcutEntry, shortcut } from "./catalog";

afterEach(() => setLocale("pt-BR"));

/** The key event a combination stands for, as a browser on a US layout reports it. */
function press(combo: Combo) {
  const key = combo.at(-1) ?? "";
  const named: Record<string, string> = { Space: " ", Esc: "Escape" };
  const k = named[key] ?? (key.length === 1 ? key.toLowerCase() : key);
  const code = /^[0-9]$/.test(key) ? `Digit${key}` : "";
  return {
    key: combo.includes("Shift") && key.length === 1 ? key.toUpperCase() : k,
    code,
    ctrlKey: combo.includes("Ctrl"),
    altKey: combo.includes("Alt"),
    shiftKey: combo.includes("Shift"),
    metaKey: false,
  };
}

describe("shortcut catalog (QAC-06)", () => {
  it("has no two entries answering the same keys in the same scope, nor a global one reused anywhere", () => {
    expect(collisions()).toEqual([]);
  });

  it("detects a collision (self-test)", () => {
    const a: ShortcutEntry = { id: "a", area: "queue", scope: "queue", combos: [["V"]], action: "shortcuts.action.queueSeen" };
    const b: ShortcutEntry = { id: "b", area: "queue", scope: "queue", combos: [["v"]], action: "shortcuts.action.queueSkip" };
    const c: ShortcutEntry = { id: "c", area: "tasks", scope: "tasks", combos: [["V"]], action: "shortcuts.action.tasksNext" };
    const g: ShortcutEntry = { id: "g", area: "zoom", scope: "global", combos: [["Ctrl", "0"]], action: "shortcuts.action.zoomReset" };
    const h: ShortcutEntry = { id: "h", area: "tabs", scope: "tabs", combos: [["Ctrl", "0"]], action: "shortcuts.action.tabNth" };
    expect(collisions([a, b])).toEqual(["a / b: V"]);
    expect(collisions([a, c])).toEqual([]);
    expect(collisions([g, h])).toEqual(["g / h: Ctrl+0"]);
  });

  it("keeps the queue's V and P apart from B4, the zoom and every global key, and lists them", () => {
    const queueKeys = new Set(["V", "P"]);
    for (const e of CATALOG as readonly ShortcutEntry[]) {
      if (e.id === "queueSeen" || e.id === "queueSkip") continue;
      const overlap = e.scope === "global" || e.scope === "queue" || e.area === "tabs" || e.area === "zoom";
      if (!overlap) continue;
      for (const c of e.combos) expect(c.length === 1 && queueKeys.has(c[0] ?? "")).toBe(false);
    }
    expect(SEEN_KEY).toBe("V");
    expect(SKIP_KEY).toBe("P");
  });

  it("ids are unique and every area has entries", () => {
    expect(new Set(CATALOG.map((e) => e.id)).size).toBe(CATALOG.length);
    for (const { area, entries } of byArea()) expect(entries.length, area).toBeGreaterThan(0);
    expect(byArea().map((a) => a.area)).toEqual([...AREAS]);
  });
});

describe("the catalog matches the handlers", () => {
  it("zoom", () => {
    for (const c of shortcut("zoomIn").combos) expect(zoomStep(press(c))).toBe("in");
    for (const c of shortcut("zoomOut").combos) expect(zoomStep(press(c))).toBe("out");
    for (const c of shortcut("zoomReset").combos) expect(zoomStep(press(c))).toBe("reset");
  });

  it("columns, home and tabs", () => {
    expect(shortcutColumn(press(shortcut("sidebar").combos[0] ?? []))).toBe("side");
    expect(shortcutColumn(press(shortcut("rightColumn").combos[0] ?? []))).toBe("right");
    expect(isHomeKey(press(shortcut("home").combos[0] ?? []))).toBe(true);
    expect(shortcut("tabNth").combos.map((c) => tabCommand(press(c)))).toEqual([0, 1, 2, 3, 4].map((index) => ({ kind: "nth", index })));
    expect(tabCommand(press(shortcut("tabPrev").combos[0] ?? []))).toEqual({ kind: "prev" });
    expect(tabCommand(press(shortcut("tabNext").combos[0] ?? []))).toEqual({ kind: "next" });
  });
});

describe("keys as text", () => {
  it("writes tooltips, aria-keyshortcuts and runs", () => {
    expect(keysText("zoomIn")).toBe("Ctrl+=");
    expect(ariaKeys("zoomIn")).toBe("Control+= Control+Plus");
    expect(keysText("rightColumn")).toBe("Ctrl+Shift+B");
    expect(ariaKeys("rightColumn")).toBe("Control+Shift+B");
    expect(keysText("back")).toBe("Alt+←");
    expect(ariaKeys("back")).toBe("Alt+ArrowLeft");
    expect(keysText("tabNth")).toBe("Ctrl+1…5");
    expect(ariaKeys("close")).toBe("Escape");
    expect(ariaKeys("tasksToggle")).toBe("Space");
  });

  it("names Space in the language in use", () => {
    expect(comboText(["Space"])).toBe("Espaço");
    setLocale("en");
    expect(comboText(["Space"])).toBe("Space");
  });

  it("no string of the catalog writes a binding by hand (they come from here)", () => {
    const strings = (node: unknown): string[] =>
      typeof node === "string" ? [node] : typeof node === "object" && node !== null ? Object.values(node).flatMap(strings) : [];
    for (const catalog of [ptBR, en]) {
      const bad = strings(catalog).filter((s) => /\bCtrl\b|\bAlt\+|\((?:V|P)\)/.test(s));
      expect(bad).toEqual([]);
    }
  });
});
