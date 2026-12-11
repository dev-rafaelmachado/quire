import { useEffect, useRef } from "react";

/** Ctrl+1…5 picks a tab by position; Ctrl+[ and Ctrl+] step back and ahead (KBD-02). */
export type TabCommand = { kind: "nth"; index: number } | { kind: "prev" } | { kind: "next" };

type KeyLike = Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">;

/** The tab command of a key press, or null. Ctrl alone: Alt is out because AltGr arrives as
 *  Ctrl+Alt on Windows (typing `[` on many layouts), Shift and Meta because Super+digit and
 *  Ctrl+Shift belong to the system and the app (KBD-04). The physical digit row counts too,
 *  for layouts that need Shift for digits. */
export function tabCommand(e: KeyLike): TabCommand | null {
  if (!e.ctrlKey || e.altKey || e.shiftKey || e.metaKey) return null;
  if (e.key === "[") return { kind: "prev" };
  if (e.key === "]") return { kind: "next" };
  const digit = /^[1-5]$/.test(e.key) ? Number(e.key) : /^Digit[1-5]$/.test(e.code) ? Number(e.code.slice(5)) : 0;
  return digit > 0 ? { kind: "nth", index: digit - 1 } : null;
}

/** Text fields and the editor keep their keys: Ctrl+[ and Ctrl+] (CodeMirror indents with
 *  them), and the plain keys of B4c (`?`, `n`, Space, KTS-04). */
export function editable(node: EventTarget | null): boolean {
  if (!(node instanceof HTMLElement)) return false;
  return node.isContentEditable || node.matches("input, textarea, select") || node.closest(".cm-editor") !== null;
}

interface Scope {
  /** Whether focus at `node` belongs to this component. */
  contains: (node: Node) => boolean;
  /** Runs the command; false when it did nothing (the key then stays with the page). */
  run: (cmd: TabCommand) => boolean;
  /** Last time focus entered the component, to pick between several. */
  order: number;
}

const scopes = new Set<Scope>();
let clock = 0;
let installed = false;

/** The component that gets the shortcut: the one holding focus, else the one focused last (or
 *  mounted last); nobody while a modal dialog is open (KBD-02). */
export function activeScope(focused: Element | null): Scope | null {
  if (document.querySelector('[aria-modal="true"]')) return null;
  if (focused?.closest('[role="dialog"], [role="alertdialog"], [role="menu"]')) return null;
  let best: Scope | null = null;
  for (const s of scopes) if (focused && s.contains(focused) && (!best || s.order > best.order)) best = s;
  if (best) return best;
  for (const s of scopes) if (!best || s.order > best.order) best = s;
  return best;
}

function onKeyDown(e: KeyboardEvent) {
  if (e.defaultPrevented) return;
  const cmd = tabCommand(e);
  if (!cmd) return;
  if (cmd.kind !== "nth" && editable(e.target)) return;
  const scope = activeScope(document.activeElement);
  if (scope?.run(cmd)) e.preventDefault();
}

function onFocusIn(e: FocusEvent) {
  if (!(e.target instanceof Node)) return;
  for (const s of scopes) if (s.contains(e.target)) s.order = ++clock;
}

function register(scope: Scope): () => void {
  scopes.add(scope);
  if (!installed) {
    window.addEventListener("keydown", onKeyDown);
    document.addEventListener("focusin", onFocusIn);
    installed = true;
  }
  return () => {
    scopes.delete(scope);
    if (scopes.size === 0 && installed) {
      window.removeEventListener("keydown", onKeyDown);
      document.removeEventListener("focusin", onFocusIn);
      installed = false;
    }
  };
}

/** Registers a component for the tab shortcuts; only the active one receives them (KBD-02). */
export function useTabShortcuts(contains: (node: Node) => boolean, run: (cmd: TabCommand) => boolean, enabled = true): void {
  const latest = useRef({ contains, run });
  latest.current = { contains, run };
  useEffect(() => {
    if (!enabled) return;
    return register({ contains: (n) => latest.current.contains(n), run: (c) => latest.current.run(c), order: ++clock });
  }, [enabled]);
}
