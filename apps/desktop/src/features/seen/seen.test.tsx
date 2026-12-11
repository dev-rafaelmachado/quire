// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Bulk, SpecDetail } from "../../lib/ipc";

const markSeen = vi.fn();
const markSpecUnseen = vi.fn();
const markProjectSeen = vi.fn();
const undoSeen = vi.fn();
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => (typeof e === "object" && e !== null && "code" in e ? e : { code: "x", message: String(e) }),
  commands: {
    markSeen: (...a: unknown[]) => markSeen(...a),
    markSpecUnseen: (...a: unknown[]) => markSpecUnseen(...a),
    markProjectSeen: (...a: unknown[]) => markProjectSeen(...a),
    undoSeen: (...a: unknown[]) => undoSeen(...a),
  },
}));

const { t } = await import("../../lib/i18n");
const { useSeen } = await import("./store");
const { SeenMenu } = await import("./SeenMenu");
const { SeenBar } = await import("./SeenBar");
const { SeenMarker, DWELL_MS } = await import("./marker");
const { useSpecView } = await import("../spec-view/store");
const { useEditor } = await import("../editor/store");
const { useConflict } = await import("../conflict/store");
const { TIP_DELAY, TooltipLayer, hideTooltip, useTooltip } = await import("../../ui");
const { tipOf } = await import("../../ui/tooltip.testing");

const LF = { bom: false, eol: "lf" as const, mixed: false, finalNewline: true };

function detail(): SpecDetail {
  return {
    project: { id: 1, name: "acme_gateway", displayName: "acme_gateway", preset: "exban", issueUrlBase: null },
    spec: {
      id: 1,
      folder: "acme-170-rate-limit",
      issueKey: "ACME-170",
      instances: [
        {
          id: 9,
          path: "/ext/acme-170/acme_gateway/.specs/features/acme-170-rate-limit",
          repoRoot: "/ext/acme-170/acme_gateway",
          branch: "feat/acme-170-rate-limit",
          kind: "worktree",
          mtimeMs: 1,
          sameAsDefault: true,
          contentHash: "h",
          title: null,
          status: null,
          issueUrl: null,
          progress: [2, 3],
        },
      ],
      defaultIndex: 0,
      versionsBadge: null,
    },
    instanceIndex: 0,
    files: [],
    tabs: ["spec.md", "design.md", "tasks.md"],
    others: [],
    excluded: [],
    header: [],
    headerFiles: ["spec.md"],
    missingFiles: [],
    statusTone: "active",
    blockers: { kind: "unknown" },
  };
}

const bulk = (over: Partial<Bulk> = {}): Bulk => ({ action: "unseen", token: 4, changed: 3, unavailable: 0, ...over });

function Screen({ file = "spec.md" }: { file?: string }) {
  return (
    <>
      <SeenMenu detail={detail()} />
      <SeenBar instanceId={9} file={file} />
    </>
  );
}

const menuButton = () => screen.getByRole("button", { name: t("seen.menuLabel") });

beforeEach(() => {
  for (const f of [markSeen, markSpecUnseen, markProjectSeen, undoSeen]) f.mockReset();
  useSeen.setState({ pair: null, newerDismissed: false, message: null, busy: false });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("the Visto menu (SEEN-07)", () => {
  it("opens from the keyboard, moves with the arrows and Esc gives the focus back", () => {
    render(<Screen />);
    fireEvent.keyDown(menuButton(), { key: "ArrowDown" });
    const items = screen.getAllByRole("menuitem");
    expect(items).toHaveLength(2);
    expect(document.activeElement).toBe(items[0]);
    expect(items[0]?.textContent).toContain(t("seen.unseenSpec"));
    expect(items[1]?.textContent).toContain(t("seen.allSeenScope", { project: "acme_gateway" }));
    fireEvent.keyDown(items[0] as HTMLElement, { key: "ArrowDown" });
    expect(document.activeElement).toBe(items[1]);
    fireEvent.keyDown(items[1] as HTMLElement, { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(menuButton());
    expect(menuButton().getAttribute("aria-expanded")).toBe("false");
  });

  it.each([
    ["a click", (b: HTMLElement) => {
      fireEvent.pointerDown(b);
      fireEvent.click(b);
    }],
    ["↓", (b: HTMLElement) => fireEvent.keyDown(b, { key: "ArrowDown" })],
  ] as const)("its tooltip is the app's and is gone once %s opens the menu, never over the first item (T14)", (_how, openIt) => {
    render(
      <>
        <Screen />
        <TooltipLayer />
      </>,
    );
    const button = menuButton();
    expect(tipOf(button)).toBe(t("seen.menuLabel"));
    vi.useFakeTimers();
    fireEvent.pointerEnter(button);
    act(() => vi.advanceTimersByTime(TIP_DELAY + 10));
    expect(document.querySelector("[data-tooltip]")?.textContent).toBe(t("seen.menuLabel"));
    act(() => openIt(button));
    act(() => vi.advanceTimersByTime(5000));
    expect(screen.getByRole("menu")).toBeTruthy();
    expect(useTooltip.getState().tip).toBeNull();
    expect(document.querySelector("[data-tooltip]")).toBeNull();
    hideTooltip();
  });

  it("↑ opens on the last item", () => {
    render(<Screen />);
    fireEvent.keyDown(menuButton(), { key: "ArrowUp" });
    expect(document.activeElement).toBe(screen.getAllByRole("menuitem")[1]);
  });

  it("Marcar como não visto acts on this copy, and Desfazer puts the marks back", async () => {
    markSpecUnseen.mockResolvedValue(bulk());
    undoSeen.mockResolvedValue(true);
    render(<Screen />);
    fireEvent.click(menuButton());
    fireEvent.click(screen.getByRole("menuitem", { name: new RegExp(t("seen.unseenSpec")) }));
    expect(markSpecUnseen).toHaveBeenCalledWith(9);
    const undo = await screen.findByRole("button", { name: t("seen.undo") });
    expect(screen.getByRole("status").textContent).toContain(t("seen.unseenDone", { n: 3 }));
    // The focus lands on the way back.
    expect(document.activeElement).toBe(undo);
    fireEvent.click(undo);
    expect(undoSeen).toHaveBeenCalledWith(4);
    await waitFor(() => expect(screen.getByRole("status").textContent).toContain(t("seen.undone")));
    expect(screen.queryByRole("button", { name: t("seen.undo") })).toBeNull();
    expect(document.activeElement).toBe(menuButton());
  });

  it("Marcar tudo como visto counts the files it could not read", async () => {
    markProjectSeen.mockResolvedValue(bulk({ action: "allSeen", changed: 5, unavailable: 2 }));
    render(<Screen />);
    fireEvent.click(menuButton());
    fireEvent.click(screen.getByRole("menuitem", { name: new RegExp(t("seen.allSeen")) }));
    expect(markProjectSeen).toHaveBeenCalledWith(9);
    await waitFor(() => expect(screen.getByRole("status").textContent).toContain(t("seen.allSeenDone", { n: 5 })));
    expect(screen.getByRole("status").textContent).toContain(t("seen.unavailable", { n: 2 }));
  });

  it("an action that changed nothing offers no undo", async () => {
    markProjectSeen.mockResolvedValue(bulk({ action: "allSeen", changed: 0 }));
    render(<Screen />);
    await act(() => useSeen.getState().markProject(9));
    expect(screen.getByRole("status").textContent).toContain(t("seen.nothingChanged"));
    expect(screen.queryByRole("button", { name: t("seen.undo") })).toBeNull();
  });

  it("an undo that came too late says so", async () => {
    markSpecUnseen.mockResolvedValue(bulk());
    undoSeen.mockResolvedValue(false);
    render(<Screen />);
    await act(() => useSeen.getState().unmarkSpec(9));
    fireEvent.click(screen.getByRole("button", { name: t("seen.undo") }));
    await waitFor(() => expect(screen.getByRole("status").textContent).toContain(t("seen.undoGone")));
  });

  it("says nothing was marked while Lembrar o que vi is off", async () => {
    markSpecUnseen.mockResolvedValue(null);
    render(<Screen />);
    await act(() => useSeen.getState().unmarkSpec(9));
    expect(screen.getByRole("status").textContent).toContain(t("seen.off"));
  });
});

describe("a failed write (SEEN-08)", () => {
  it("is an alert, and the menu goes on working", async () => {
    markProjectSeen.mockRejectedValueOnce({ code: "user_state_full", message: "disk full" });
    render(<Screen />);
    fireEvent.click(menuButton());
    fireEvent.click(screen.getByRole("menuitem", { name: new RegExp(t("seen.allSeen")) }));
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain(t("seen.failed"));
    expect(screen.queryByRole("button", { name: t("seen.undo") })).toBeNull();
    // Closing it puts the focus back, and the next action goes through.
    fireEvent.click(screen.getByRole("button", { name: t("seen.dismiss") }));
    expect(screen.queryByRole("alert")).toBeNull();
    expect(document.activeElement).toBe(menuButton());
    markProjectSeen.mockResolvedValue(bulk({ action: "allSeen" }));
    fireEvent.click(menuButton());
    fireEvent.click(screen.getByRole("menuitem", { name: new RegExp(t("seen.allSeen")) }));
    expect(await screen.findByRole("button", { name: t("seen.undo") })).toBeTruthy();
  });

  it("of a mark leaves the reading alone", async () => {
    markSeen.mockRejectedValue({ code: "user_state_denied", message: "" });
    await expect(useSeen.getState().markShown(9, "spec.md", "4-a", "direct")).resolves.toBeUndefined();
    expect(useSeen.getState().pair).toBeNull();
    expect(useSeen.getState().message).toBeNull();
  });
});

describe("the nova versão notice (SEEN-02)", () => {
  const newer = { baseHash: "3-a", currentHash: "4-b", base: true, newer: true };

  it("shows for the file of the pair until it is closed", async () => {
    markSeen.mockResolvedValue({ shown: { kind: "alreadySeen" }, pair: newer });
    await useSeen.getState().markShown(9, "spec.md", "5-c", "queue");
    render(<Screen />);
    const text = t("seen.newer", { file: "spec.md" });
    expect(screen.getByText(text)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: t("seen.dismiss") }));
    expect(screen.queryByText(text)).toBeNull();
    // A later mark of the same pair does not bring it back.
    await act(() => useSeen.getState().markShown(9, "spec.md", "5-c", "queue"));
    expect(screen.queryByText(text)).toBeNull();
  });

  it("is not shown for another file", async () => {
    markSeen.mockResolvedValue({ shown: null, pair: newer });
    await useSeen.getState().markShown(9, "spec.md", "5-c", "queue");
    render(<Screen file="design.md" />);
    expect(screen.queryByText(t("seen.newer", { file: "spec.md" }))).toBeNull();
    expect(screen.queryByText(t("seen.newer", { file: "design.md" }))).toBeNull();
  });
});

describe("the marker (SEEN-03, SEEN-06)", () => {
  let focused = true;
  beforeEach(() => {
    vi.useFakeTimers();
    focused = true;
    vi.spyOn(document, "hasFocus").mockImplementation(() => focused);
    markSeen.mockResolvedValue({ shown: { kind: "marked", base: null }, pair: null });
    useSpecView.setState({ origin: "direct" });
    useEditor.setState({ buffer: null, dirty: false });
    useConflict.setState({ open: false, notice: null, gone: null });
  });
  afterEach(() => {
    document.body.innerHTML = "";
  });

  const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

  it("marks the version on screen once, after it stayed there, with how it was opened", async () => {
    useSpecView.setState({ origin: "queue" });
    render(<SeenMarker instanceId={9} name="spec.md" fingerprint="4-a" />);
    await wait(DWELL_MS / 2);
    expect(markSeen).not.toHaveBeenCalled();
    await wait(DWELL_MS);
    expect(markSeen).toHaveBeenCalledTimes(1);
    expect(markSeen).toHaveBeenCalledWith(9, "spec.md", "4-a", "queue");
    await wait(DWELL_MS * 3);
    expect(markSeen).toHaveBeenCalledTimes(1);
  });

  it("a new version on disk starts over and is marked too", async () => {
    const { rerender } = render(<SeenMarker instanceId={9} name="spec.md" fingerprint="4-a" />);
    await wait(DWELL_MS * 2);
    rerender(<SeenMarker instanceId={9} name="spec.md" fingerprint="6-b" />);
    await wait(DWELL_MS * 2);
    expect(markSeen.mock.calls.map((c) => c[2])).toEqual(["4-a", "6-b"]);
  });

  it("not while the window is out of focus", async () => {
    focused = false;
    render(<SeenMarker instanceId={9} name="spec.md" fingerprint="4-a" />);
    await wait(DWELL_MS * 3);
    expect(markSeen).not.toHaveBeenCalled();
    focused = true;
    await wait(DWELL_MS * 2);
    expect(markSeen).toHaveBeenCalledTimes(1);
  });

  it("not while a dialog covers the file", async () => {
    const dialog = document.createElement("div");
    dialog.setAttribute("aria-modal", "true");
    document.body.append(dialog);
    render(<SeenMarker instanceId={9} name="spec.md" fingerprint="4-a" />);
    await wait(DWELL_MS * 3);
    expect(markSeen).not.toHaveBeenCalled();
  });

  it("not while the reader has unsaved changes to the file", async () => {
    useEditor.setState({ buffer: { instanceId: 9, name: "spec.md", savedText: "", base: "4-a", format: LF, readOnly: false, locked: null }, dirty: true });
    render(<SeenMarker instanceId={9} name="spec.md" fingerprint="4-a" />);
    await wait(DWELL_MS * 3);
    expect(markSeen).not.toHaveBeenCalled();
  });

  it("not while a conflict hides the version on disk", async () => {
    useConflict.setState({ notice: "changed" });
    render(<SeenMarker instanceId={9} name="spec.md" fingerprint="4-a" />);
    await wait(DWELL_MS * 3);
    expect(markSeen).not.toHaveBeenCalled();
  });

  it("only the spec's Markdown files, and only a version read from disk", async () => {
    render(
      <>
        <SeenMarker instanceId={9} name="gates.jsonl" fingerprint="4-a" />
        <SeenMarker instanceId={9} name="notes.txt" fingerprint="4-a" />
        <SeenMarker instanceId={9} name="spec.md" fingerprint="" />
        <SeenMarker instanceId={9} name={null} fingerprint="4-a" />
      </>,
    );
    await wait(DWELL_MS * 3);
    expect(markSeen).not.toHaveBeenCalled();
  });
});
