// @vitest-environment jsdom
// Zoom of the app (T31, ZOM-01..ZOM-05): the app's own shortcuts, the 80–200% range in steps of
// 10, the value kept in navigation.json, the Preferences control and the status bar notice.
// The webview is mocked: what reaches `setZoom` is checked, not WebKitGTK's rendering.
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Navigation, NavigationPatch } from "../lib/ipc";

const webviewZoom = vi.fn(async (_factor: number) => undefined);
vi.mock("@tauri-apps/api/webview", () => ({ getCurrentWebview: () => ({ setZoom: webviewZoom }) }));

let saved: Partial<Navigation> | null = null;
const updateNavigation = vi.fn(async (_patch: NavigationPatch) => null);
const getNavigation = vi.fn(async () => saved);
vi.mock("../lib/ipc", () => ({
  commands: {
    getNavigation: () => getNavigation(),
    updateNavigation: (patch: NavigationPatch) => updateNavigation(patch),
  },
}));

const zoom = await import("./zoom");
const { installZoomKeys, loadZoom, nextZoom, NOTICE_MS, resetZoom, setZoom, stepZoom, useZoom, validZoom, zoomSettled, zoomStep } = zoom;
const { ZoomControl } = await import("../features/settings/ZoomControl");
const { WorkspaceStatus } = await import("../features/workspace/WorkspaceStatus");
const { setLocale } = await import("../lib/i18n");

/** Tauri's global, so the module talks to the (mocked) webview. */
const tauriWindow = window as unknown as Record<string, unknown>;

let uninstall: () => void = () => undefined;

beforeEach(() => {
  resetZoom();
  saved = null;
  webviewZoom.mockClear();
  updateNavigation.mockClear();
  getNavigation.mockClear();
  tauriWindow.__TAURI_INTERNALS__ = {};
  uninstall = installZoomKeys(window);
});

afterEach(() => {
  uninstall();
  cleanup();
  vi.useRealTimers();
  setLocale("pt-BR");
  delete tauriWindow.__TAURI_INTERNALS__;
});

/** Presses a key with Ctrl on the window; whether the app took it (default prevented). */
function press(key: string, code: string, extra: KeyboardEventInit = {}): boolean {
  const e = new KeyboardEvent("keydown", { key, code, ctrlKey: true, bubbles: true, cancelable: true, ...extra });
  act(() => {
    window.dispatchEvent(e);
  });
  return e.defaultPrevented;
}

const percent = () => useZoom.getState().percent;
/** Lets the dynamic import of the webview module and the queued writes settle. */
const flush = async () => {
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0));
    await zoomSettled();
  });
};

describe("shortcuts (ZOM-01)", () => {
  const key = (k: string, code: string, mods: Partial<KeyboardEvent> = {}) =>
    zoomStep({ key: k, code, ctrlKey: true, altKey: false, shiftKey: false, metaKey: false, ...mods });

  it("Ctrl+= and Ctrl++ zoom in, Ctrl+- zooms out, Ctrl+0 resets, numpad keys included", () => {
    expect(key("=", "Equal")).toBe("in");
    expect(key("+", "Equal", { shiftKey: true })).toBe("in");
    expect(key("+", "NumpadAdd")).toBe("in");
    expect(key("-", "Minus")).toBe("out");
    expect(key("-", "NumpadSubtract")).toBe("out");
    expect(key("0", "Digit0")).toBe("reset");
    expect(key("0", "Numpad0")).toBe("reset");
    // NumLock off: the numpad 0 is Insert, still the same physical key.
    expect(key("Insert", "Numpad0")).toBe("reset");
    // AZERTY types `à` on the 0 key; German types `=` with Shift+0 and has its own `+` key.
    expect(key("à", "Digit0")).toBe("reset");
    expect(key("=", "Digit0", { shiftKey: true })).toBe("in");
    expect(key("+", "BracketRight")).toBe("in");
  });

  it("needs Ctrl alone: no Alt (AltGr), no Super, no Shift on - and 0, nothing without Ctrl", () => {
    expect(key("=", "Equal", { altKey: true })).toBeNull();
    expect(key("=", "Equal", { metaKey: true })).toBeNull();
    expect(key("_", "Minus", { shiftKey: true })).toBeNull();
    expect(key(")", "Digit0", { shiftKey: true })).toBeNull();
    expect(key("=", "Equal", { ctrlKey: false })).toBeNull();
    expect(key("b", "KeyB")).toBeNull();
    expect(key("1", "Digit1")).toBeNull();
  });

  it("the keys on the window change the zoom of the webview, and the key goes no further", async () => {
    expect(press("=", "Equal")).toBe(true);
    expect(percent()).toBe(110);
    expect(press("+", "Equal", { shiftKey: true })).toBe(true);
    expect(press("+", "NumpadAdd")).toBe(true);
    expect(percent()).toBe(130);
    expect(press("-", "NumpadSubtract")).toBe(true);
    expect(percent()).toBe(120);
    expect(press("0", "Digit0")).toBe(true);
    expect(percent()).toBe(100);
    await flush();
    expect(webviewZoom.mock.calls.map(([f]) => f)).toEqual([1.1, 1.2, 1.3, 1.2, 1]);
  });

  it("a key typed with AltGr is left to the page", () => {
    expect(press("=", "Equal", { altKey: true })).toBe(false);
    expect(percent()).toBe(100);
  });
});

describe("range and steps (ZOM-02)", () => {
  it("goes from 80% to 200% in steps of 10, and at a limit the shortcut does nothing", async () => {
    for (let i = 0; i < 12; i++) press("=", "Equal");
    expect(percent()).toBe(200);
    await flush();
    expect(webviewZoom.mock.calls.map(([f]) => f)).toEqual([1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7, 1.8, 1.9, 2]);
    const writes = updateNavigation.mock.calls.length;
    act(() => useZoom.setState({ notice: null }));
    // At 200%: taken (so the webview never zooms on its own), but nothing happens.
    expect(press("=", "Equal")).toBe(true);
    expect(press("+", "NumpadAdd")).toBe(true);
    expect(percent()).toBe(200);
    expect(useZoom.getState().notice).toBeNull();
    await flush();
    expect(webviewZoom).toHaveBeenCalledTimes(10);
    expect(updateNavigation).toHaveBeenCalledTimes(writes);

    for (let i = 0; i < 20; i++) press("-", "Minus");
    expect(percent()).toBe(80);
    expect(press("-", "Minus")).toBe(true);
    expect(stepZoom("out")).toBe(false);
    // Integer percents: back and forth many times, it lands on 100% exactly (factor 1).
    for (let round = 0; round < 5; round++) {
      for (let i = 0; i < 12; i++) press("=", "Equal");
      for (let i = 0; i < 12; i++) press("-", "Minus");
    }
    for (let i = 0; i < 2; i++) press("=", "Equal");
    expect(percent()).toBe(100);
    expect(stepZoom("reset")).toBe(false);
    await flush();
    expect(webviewZoom.mock.calls.at(-1)?.[0]).toBe(1);
  });

  it("names every step and refuses what the app does not offer", () => {
    expect(nextZoom(190, "in")).toBe(200);
    expect(nextZoom(200, "in")).toBeNull();
    expect(nextZoom(90, "out")).toBe(80);
    expect(nextZoom(80, "out")).toBeNull();
    expect(nextZoom(150, "reset")).toBe(100);
    expect(nextZoom(100, "reset")).toBeNull();
    for (const v of [70, 210, 115, 1.5, -10, "150", null, undefined, Number.NaN]) expect(validZoom(v)).toBe(100);
    for (const v of [80, 90, 150, 200]) expect(validZoom(v)).toBe(v);
  });
});

describe("kept in navigation.json (ZOM-03)", () => {
  it("a change writes only the zoom, and a burst of steps ends in the last value", async () => {
    press("=", "Equal");
    press("=", "Equal");
    press("=", "Equal");
    await flush();
    expect(updateNavigation.mock.calls.at(-1)?.[0]).toEqual({ zoom: 130 });
    // Nothing else of the navigation is in the patch (the layout, the recents…).
    for (const [patch] of updateNavigation.mock.calls) expect(Object.keys(patch)).toEqual(["zoom"]);
    expect(updateNavigation.mock.calls.length).toBeLessThanOrEqual(2);
  });

  it("the saved zoom comes back on start, applied and shown with no write", async () => {
    saved = { zoom: 150 };
    await act(() => loadZoom());
    expect(percent()).toBe(150);
    expect(webviewZoom).toHaveBeenCalledWith(1.5);
    expect(useZoom.getState().notice).toBe(150);
    await flush();
    expect(updateNavigation).not.toHaveBeenCalled();
  });

  it.each([[{ zoom: 250 }], [{ zoom: 115 }], [{ zoom: 70 }], [{}], [null]])("a saved %j opens at 100%", async (nav) => {
    saved = nav;
    await act(() => loadZoom());
    expect(percent()).toBe(100);
    expect(webviewZoom).not.toHaveBeenCalled();
  });

  it("a zoom chosen before the saved one arrives wins", async () => {
    saved = { zoom: 150 };
    let answer: (v: Partial<Navigation>) => void = () => undefined;
    getNavigation.mockImplementationOnce(() => new Promise((r) => (answer = r)));
    const loading = loadZoom();
    press("=", "Equal");
    answer({ zoom: 150 });
    await act(() => loading);
    expect(percent()).toBe(110);
  });

  it("an unreadable state opens at 100%", async () => {
    getNavigation.mockRejectedValueOnce(new Error("denied"));
    await act(() => loadZoom());
    expect(percent()).toBe(100);
  });

  it("outside Tauri nothing reaches a webview, and the zoom still moves", async () => {
    delete tauriWindow.__TAURI_INTERNALS__;
    press("=", "Equal");
    await flush();
    expect(percent()).toBe(110);
    expect(webviewZoom).not.toHaveBeenCalled();
  });
});

describe("Preferences control (ZOM-04)", () => {
  it("−, the value, + and Redefinir are real buttons, named, with the app tooltip and no title", async () => {
    render(<ZoomControl />);
    const group = screen.getByRole("group", { name: "Zoom" });
    const out = screen.getByRole("button", { name: "Diminuir o zoom" });
    const zin = screen.getByRole("button", { name: "Aumentar o zoom" });
    const reset = screen.getByRole("button", { name: "Redefinir o zoom para 100%" });
    expect(group.textContent).toContain("100%");
    for (const b of [out, zin, reset]) {
      expect(b.tagName).toBe("BUTTON");
      expect(b.hasAttribute("title")).toBe(false);
      expect(b.hasAttribute("disabled")).toBe(false);
      expect(b.tabIndex).toBe(0);
    }
    expect(zin.getAttribute("aria-keyshortcuts")).toBe("Control+= Control+Plus");
    expect(out.getAttribute("aria-keyshortcuts")).toBe("Control+-");
    expect(reset.getAttribute("aria-keyshortcuts")).toBe("Control+0");
    // At 100% there is nothing to reset.
    expect(reset.getAttribute("aria-disabled")).toBe("true");

    zin.focus();
    fireEvent.click(zin);
    expect(group.textContent).toContain("110%");
    expect(document.activeElement).toBe(zin);
    expect(reset.getAttribute("aria-disabled")).toBeNull();
    fireEvent.click(reset);
    expect(percent()).toBe(100);
    await flush();
    expect(updateNavigation.mock.calls.at(-1)?.[0]).toEqual({ zoom: 100 });
  });

  it("at a limit its button says so and keeps the focus, and a press does nothing", () => {
    act(() => void setZoom(200));
    render(<ZoomControl />);
    const zin = screen.getByRole("button", { name: "Aumentar o zoom" });
    expect(zin.getAttribute("aria-disabled")).toBe("true");
    zin.focus();
    fireEvent.click(zin);
    expect(percent()).toBe(200);
    expect(document.activeElement).toBe(zin);
    const out = screen.getByRole("button", { name: "Diminuir o zoom" });
    expect(out.getAttribute("aria-disabled")).toBeNull();
    act(() => void setZoom(80));
    expect(out.getAttribute("aria-disabled")).toBe("true");
  });

  it("follows the shortcuts while open, and speaks English too", () => {
    setLocale("en");
    render(<ZoomControl />);
    press("=", "Equal");
    expect(screen.getByRole("group", { name: "Zoom" }).textContent).toContain("110%");
    expect(screen.getByRole("button", { name: "Zoom in" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Zoom out" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Reset the zoom to 100%" }).textContent).toBe("Reset");
  });
});

describe("status bar notice (ZOM-05)", () => {
  it("shows the new zoom for a moment, then goes away by itself", () => {
    vi.useFakeTimers();
    const { container } = render(<WorkspaceStatus />);
    const live = container.querySelector("[data-zoom-notice]");
    expect(live?.getAttribute("aria-live")).toBe("polite");
    expect(live?.textContent).toBe("");
    press("=", "Equal");
    expect(live?.textContent).toBe("Zoom 110%");
    act(() => vi.advanceTimersByTime(NOTICE_MS - 100));
    press("=", "Equal");
    expect(live?.textContent).toBe("Zoom 120%");
    // Each change restarts the time it stays.
    act(() => vi.advanceTimersByTime(NOTICE_MS - 100));
    expect(live?.textContent).toBe("Zoom 120%");
    act(() => vi.advanceTimersByTime(200));
    expect(live?.textContent).toBe("");
    expect(container.textContent).not.toContain("Zoom");
  });

  it("a saved zoom shows on start with no key pressed; 100% shows nothing", async () => {
    vi.useFakeTimers();
    saved = { zoom: 130 };
    const first = render(<WorkspaceStatus />);
    await act(() => loadZoom());
    expect(first.container.querySelector("[data-zoom-notice]")?.textContent).toBe("Zoom 130%");
    act(() => vi.advanceTimersByTime(NOTICE_MS));
    expect(first.container.querySelector("[data-zoom-notice]")?.textContent).toBe("");
    first.unmount();

    resetZoom();
    saved = { zoom: 100 };
    const { container } = render(<WorkspaceStatus />);
    await act(() => loadZoom());
    expect(percent()).toBe(100);
    expect(container.querySelector("[data-zoom-notice]")?.textContent).toBe("");
    expect(container.textContent).not.toContain("Zoom");
  });

  it("a press at a limit shows nothing", () => {
    vi.useFakeTimers();
    act(() => void setZoom(80, { notice: false }));
    const { container } = render(<WorkspaceStatus />);
    press("-", "Minus");
    expect(container.querySelector("[data-zoom-notice]")?.textContent).toBe("");
  });
});
