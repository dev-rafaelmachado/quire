// Zoom of the app (T31, part of B7; ZOM-01..ZOM-05). The app's own shortcuts, not Tauri's
// `zoomHotkeysEnabled` (a polyfill of 20% per step on Linux and macOS, WebView2's native zoom on
// Windows): `Ctrl+=` and `Ctrl++` zoom in, `Ctrl+-` zooms out and `Ctrl+0` goes back to 100%,
// numpad keys included. The value is an integer percent, so steps of 10 never drift, applied with
// `getCurrentWebview().setZoom()` (permission `core:webview:allow-set-webview-zoom`) and kept in
// `navigation.json` next to the layout (`zoom`). The limits of the adaptive layout keep reading
// `window.innerWidth`, which the webview already reports in zoomed CSS pixels (ZOM-06): nothing
// here touches `columns.ts`.
import { create } from "zustand";
import { ariaKeys, keysText } from "../features/shortcuts/catalog";
import { commands } from "../lib/ipc";

/** Range and step, in percent; the same as `quire_core::userstate::navigation` (ZOM-02). */
export const ZOOM_MIN = 80;
export const ZOOM_MAX = 200;
export const ZOOM_STEP = 10;
export const ZOOM_DEFAULT = 100;
/** How long the status bar notice stays (ZOM-05). */
export const NOTICE_MS = 2000;

/** What a zoom shortcut asks for. */
export type ZoomStep = "in" | "out" | "reset";

/** Keys shown in tooltips and `aria-keyshortcuts`, from the shortcut catalog. */
export const ZOOM_SHORTCUTS: Readonly<Record<ZoomStep, { keys: string; aria: string }>> = {
  in: { keys: keysText("zoomIn"), aria: ariaKeys("zoomIn") },
  out: { keys: keysText("zoomOut"), aria: ariaKeys("zoomOut") },
  reset: { keys: keysText("zoomReset"), aria: ariaKeys("zoomReset") },
};

/** `percent` when it is a zoom the app offers (in range and on a step), else 100%. */
export function validZoom(percent: unknown): number {
  return typeof percent === "number" && Number.isInteger(percent) && percent >= ZOOM_MIN && percent <= ZOOM_MAX && percent % ZOOM_STEP === 0
    ? percent
    : ZOOM_DEFAULT;
}

type KeyLike = Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">;

/** The zoom step of a key press, or null. Ctrl only: Alt is out because AltGr arrives as Ctrl+Alt
 *  on Windows, Meta because Super+= and Super+- belong to the desktop (the GNOME magnifier).
 *  Zoom in takes Shift, since `+` needs it on many layouts (and `=` on the German one). */
export function zoomStep(e: KeyLike): ZoomStep | null {
  if (!e.ctrlKey || e.altKey || e.metaKey) return null;
  if (e.key === "=" || e.key === "+" || e.code === "NumpadAdd") return "in";
  if (e.shiftKey) return null;
  if (e.key === "-" || e.code === "NumpadSubtract") return "out";
  // Digit0 for layouts where the digit row types another character (AZERTY: `à`).
  if (e.key === "0" || e.code === "Digit0" || e.code === "Numpad0") return "reset";
  return null;
}

/** The zoom one step from `percent`, or null at a limit (ZOM-02: the shortcut does nothing). */
export function nextZoom(percent: number, step: ZoomStep): number | null {
  const next = step === "in" ? percent + ZOOM_STEP : step === "out" ? percent - ZOOM_STEP : ZOOM_DEFAULT;
  return next === percent || next < ZOOM_MIN || next > ZOOM_MAX ? null : next;
}

interface ZoomState {
  /** Zoom of the app, in percent. */
  percent: number;
  /** The zoom just set, shown in the status bar for a moment (ZOM-05); null when hidden. */
  notice: number | null;
}

export const useZoom = create<ZoomState>(() => ({ percent: ZOOM_DEFAULT, notice: null }));

let touched = false;
let loading: Promise<void> | null = null;
let writes: Promise<unknown> = Promise.resolve();
let unsaved = false;
let noticeTimer: ReturnType<typeof setTimeout> | null = null;

/** Applies `percent` to the webview. Outside Tauri (tests, a plain browser) nothing happens. */
function applyToWebview(percent: number): Promise<void> {
  if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) return Promise.resolve();
  return import("@tauri-apps/api/webview")
    .then(({ getCurrentWebview }) => getCurrentWebview().setZoom(percent / 100))
    .catch(() => {
      // Not fatal: the app stays usable at the zoom it has.
    });
}

/** Writes the zoom; writes run one after the other and a burst of steps ends in one write of the
 *  last value. A failure is shown in the status bar by the backend (USR-08). */
function save(): void {
  unsaved = true;
  writes = writes.then(async () => {
    if (!unsaved) return;
    unsaved = false;
    try {
      await commands.updateNavigation({ zoom: useZoom.getState().percent });
    } catch {
      // Reported by the `user-state://status` event; the zoom stays in memory.
    }
  });
}

function notify(percent: number): void {
  if (noticeTimer !== null) clearTimeout(noticeTimer);
  useZoom.setState({ notice: percent });
  noticeTimer = setTimeout(() => {
    noticeTimer = null;
    useZoom.setState({ notice: null });
  }, NOTICE_MS);
}

interface SetOptions {
  /** Write it to `navigation.json` (default true). */
  save?: boolean;
  /** Show it in the status bar (default true). */
  notice?: boolean;
}

/** Sets the zoom to `percent` (a value the app does not offer is 100%). False when it was
 *  already there: nothing is applied, written or shown. */
export function setZoom(percent: number, { save: keep = true, notice = true }: SetOptions = {}): boolean {
  touched = true;
  const next = validZoom(percent);
  if (next === useZoom.getState().percent) return false;
  useZoom.setState({ percent: next });
  void applyToWebview(next);
  if (keep) save();
  if (notice) notify(next);
  return true;
}

/** One step in, out or back to 100%; false at a limit, where nothing happens (ZOM-02). */
export function stepZoom(step: ZoomStep): boolean {
  const next = nextZoom(useZoom.getState().percent, step);
  return next !== null && setZoom(next);
}

/** Reads the saved zoom once and applies it; a zoom set before the read wins. Called before the
 *  first render, so the window takes its zoom as soon as the UI shows. A zoom other than 100% is
 *  also shown in the status bar, as after a shortcut (ZOM-05): the user sees why the app opened
 *  bigger or smaller. */
export function loadZoom(): Promise<void> {
  loading ??= (async () => {
    try {
      const nav = await commands.getNavigation();
      const percent = validZoom(nav?.zoom);
      if (touched) return;
      touched = true;
      useZoom.setState({ percent });
      if (percent === ZOOM_DEFAULT) return;
      notify(percent);
      await applyToWebview(percent);
    } catch {
      // No saved state (or none readable): 100%.
    }
  })();
  return loading;
}

/** "Esquecer o estado" wrote 100% already: the window follows, without another write. */
export function forgetZoom(): void {
  setZoom(ZOOM_DEFAULT, { save: false });
}

/** Installs the zoom shortcuts on `target`; returns the cleanup (ZOM-01). Read in the capture
 *  phase, so no editor or dialog keeps them: the zoom works wherever the focus is. */
export function installZoomKeys(target: Window): () => void {
  const onKey = (e: KeyboardEvent) => {
    if (e.isComposing) return;
    const step = zoomStep(e);
    if (step === null) return;
    // Always taken, even at a limit: the key never reaches the page or the webview.
    e.preventDefault();
    stepZoom(step);
  };
  target.addEventListener("keydown", onKey, true);
  return () => target.removeEventListener("keydown", onKey, true);
}

/** Waits for pending writes (tests). */
export function zoomSettled(): Promise<unknown> {
  return writes;
}

/** Back to a first start (tests). */
export function resetZoom(): void {
  touched = false;
  loading = null;
  unsaved = false;
  writes = Promise.resolve();
  if (noticeTimer !== null) clearTimeout(noticeTimer);
  noticeTimer = null;
  useZoom.setState({ percent: ZOOM_DEFAULT, notice: null });
}
