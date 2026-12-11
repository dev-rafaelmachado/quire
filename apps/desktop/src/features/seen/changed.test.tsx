// @vitest-environment jsdom
// T15 (A3c): "alterada" on the list and the tab (CHG-01), "Ver o que mudou" and its states
// (CHG-02..CHG-05), with a mocked IPC. The rules of the base live in quire-core/tests/changes.rs.
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CopyChanged, SeenDiff, SpecDetail } from "../../lib/ipc";

const changedSummary = vi.fn();
const seenDiff = vi.fn();
const markSeen = vi.fn();
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => (typeof e === "object" && e !== null && "code" in e ? e : { code: "x", message: String(e) }),
  commands: {
    changedSummary: (...a: unknown[]) => changedSummary(...a),
    seenDiff: (...a: unknown[]) => seenDiff(...a),
    markSeen: (...a: unknown[]) => markSeen(...a),
  },
}));

const { t } = await import("../../lib/i18n");
const { useChanged, changedFiles, changedOfSpec } = await import("./changes");
const { ChangedBar, ChangesView, SpecChanged } = await import("./Changed");
const { Tabs, tabNames } = await import("../spec-view/Tabs");
const { useHistory } = await import("../history/store");
const { hideTooltip, TIP_DELAY, TooltipLayer } = await import("../../ui");
const { hover, tipOf } = await import("../../ui/tooltip.testing");

/** Hovers `el` past the delay with the tooltip layer mounted and returns what the layer draws. */
function hoverTip(el: Element): string | null {
  if (!vi.isFakeTimers()) vi.useFakeTimers();
  hover(el);
  act(() => vi.advanceTimersByTime(TIP_DELAY + 10));
  return document.querySelector("[data-tooltip]")?.textContent ?? null;
}

const NOW = Date.now();
const MIN = 60_000;
const SEEN = NOW - 3 * 60 * MIN;

function copy(instanceId: number, files: string[], minutesAgo = 12): CopyChanged {
  return {
    instanceId,
    specId: 1,
    files: files.map((name) => ({ name, seenAt: SEEN, changedAt: NOW - minutesAgo * MIN, missing: null })),
    changedAt: NOW - minutesAgo * MIN,
    seenAt: SEEN,
  };
}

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
          path: "/ext/acme_gateway/.specs/features/acme-170-rate-limit",
          repoRoot: "/ext/acme_gateway",
          branch: "main",
          kind: "checkout",
          mtimeMs: 1,
          sameAsDefault: true,
          contentHash: "h",
          title: null,
          status: null,
          issueUrl: null,
          progress: null,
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
    statusTone: null,
    blockers: { kind: "unknown" },
  };
}

beforeEach(() => {
  changedSummary.mockReset();
  seenDiff.mockReset();
  markSeen.mockReset();
  useChanged.setState({ byInstance: {}, recent: {}, reading: null, view: null });
});
afterEach(() => {
  hideTooltip();
  // jsdom runs its focus fixup and animation frames on a setInterval: one started under fake
  // timers would never end and no requestAnimationFrame would run again in this file.
  if (vi.isFakeTimers()) act(() => vi.advanceTimersByTime(100));
  vi.useRealTimers();
  cleanup();
});

describe("the list of changed copies", () => {
  it("keeps a file of the copy being read as alterada after its mark moves, until another copy opens", async () => {
    changedSummary.mockResolvedValueOnce([copy(9, ["spec.md", "tasks.md"]), copy(12, ["spec.md"])]);
    await useChanged.getState().load();
    useChanged.getState().setReading(9);
    expect(Object.keys(changedFiles(useChanged.getState(), 9)).sort()).toEqual(["spec.md", "tasks.md"]);

    // spec.md was seen: the summary drops it, the visit keeps it (and copy 12 is not touched, CHG-06).
    changedSummary.mockResolvedValueOnce([copy(9, ["tasks.md"]), copy(12, ["spec.md"])]);
    await useChanged.getState().load();
    expect(Object.keys(changedFiles(useChanged.getState(), 9)).sort()).toEqual(["spec.md", "tasks.md"]);
    expect(Object.keys(changedFiles(useChanged.getState(), 12))).toEqual(["spec.md"]);

    useChanged.getState().setReading(12);
    expect(Object.keys(changedFiles(useChanged.getState(), 9))).toEqual(["tasks.md"]);
  });

  it("ignores a stale answer and keeps the list when the call fails", async () => {
    let first: (v: CopyChanged[]) => void = () => undefined;
    changedSummary.mockReturnValueOnce(new Promise<CopyChanged[]>((r) => (first = r)));
    changedSummary.mockResolvedValueOnce([copy(9, ["spec.md"])]);
    const a = useChanged.getState().load();
    await useChanged.getState().load();
    first([]);
    await a;
    expect(Object.keys(useChanged.getState().byInstance)).toEqual(["9"]);

    changedSummary.mockRejectedValueOnce({ code: "user_state_unavailable", message: "" });
    await useChanged.getState().load();
    expect(Object.keys(useChanged.getState().byInstance)).toEqual(["9"]);
  });

  it("shows the latest change of any copy on the spec row, with how long ago (CHG-01)", () => {
    const older = copy(12, ["spec.md"], 90);
    expect(changedOfSpec({ 9: copy(9, ["tasks.md"]), 12: older }, [9, 12])?.instanceId).toBe(9);
    expect(changedOfSpec({ 12: older }, [9])).toBeNull();

    useChanged.setState({ byInstance: { 12: older } });
    render(<SpecChanged instanceIds={[9, 12]} />);
    expect(screen.getByText(t("changes.row", { ago: t("instances.agoHours", { n: 1 }) }))).toBeTruthy();
    expect(tipOf(document.querySelector("[data-changed-row]") as HTMLElement)).toContain("spec.md");
    cleanup();
    useChanged.setState({ byInstance: {} });
    render(<SpecChanged instanceIds={[9, 12]} />);
    expect(document.querySelector("[data-changed-row]")).toBeNull();
  });
});

describe("the alterada tab", () => {
  it("marks the tab and says it in its name, also with unsaved changes (CHG-01)", () => {
    const file = copy(9, ["spec.md"]).files[0];
    const when = t("instances.agoMinutes", { n: 12 });
    render(<Tabs detail={detail()} counts={{}} tab="spec.md" changed={{ "spec.md": file! }} onSelect={() => true} />);
    const tab = screen.getByRole("tab", { name: t("changes.tab", { name: "spec", ago: when }) });
    expect(tab.querySelector("[data-changed-tab]")).toBeTruthy();
    expect(tipOf(tab)).toBe(t("changes.tabTitle", { name: "spec", ago: when }));
    expect(screen.getByRole("tab", { name: "design" }).querySelector("[data-changed-tab]")).toBeNull();

    const both = tabNames("spec.md", true, file, NOW).label ?? "";
    expect(both).toContain(t("editor.unsavedTab", { name: "spec" }));
    expect(both).toContain(t("changes.badge"));
    expect(tabNames("spec.md", false, undefined).label).toBeUndefined();
  });

  it("shows the tab's tooltip through the app layer on hover, and a click on the tab closes it", () => {
    const file = copy(9, ["spec.md"]).files[0];
    const when = t("instances.agoMinutes", { n: 12 });
    const onSelect = vi.fn(() => true);
    render(
      <>
        <Tabs detail={detail()} counts={{}} tab="design.md" changed={{ "spec.md": file! }} onSelect={onSelect} />
        <TooltipLayer />
      </>,
    );
    const tab = screen.getByRole("tab", { name: t("changes.tab", { name: "spec", ago: when }) });
    expect(tab.hasAttribute("title")).toBe(false);
    expect(hoverTip(tab)).toBe(t("changes.tabTitle", { name: "spec", ago: when }));
    fireEvent.pointerDown(tab);
    fireEvent.click(tab);
    expect(document.querySelector("[data-tooltip]")).toBeNull();
    act(() => vi.advanceTimersByTime(5000));
    expect(document.querySelector("[data-tooltip]")).toBeNull();
    expect(onSelect).toHaveBeenCalled();
    // A plain tab says its name the same way.
    const design = screen.getByRole("tab", { name: "design" });
    expect(design.hasAttribute("title")).toBe(false);
    fireEvent.pointerLeave(tab);
    act(() => vi.advanceTimersByTime(1000));
    expect(hoverTip(design)).toBe("design");
  });
});

describe("Ver o que mudou", () => {
  function open(): HTMLElement {
    useChanged.setState({ byInstance: { 9: copy(9, ["spec.md"]) } });
    render(
      <>
        <ChangedBar instanceId={9} file="spec.md" />
        <ChangesView />
      </>,
    );
    const button = screen.getByRole("button", { name: t("changes.show") });
    fireEvent.click(button);
    return button;
  }

  /** The status once the answer arrived (the loading one comes first). */
  async function settled(): Promise<HTMLElement> {
    return waitFor(() => {
      const el = screen.getByRole("status");
      expect(el.textContent).not.toBe(t("changes.loading"));
      return el;
    });
  }

  it("shows the bar only on a changed file", () => {
    useChanged.setState({ byInstance: { 9: copy(9, ["spec.md"]) } });
    render(<ChangedBar instanceId={9} file="design.md" />);
    expect(document.querySelector("[data-changed-bar]")).toBeNull();
  });

  it("shows the diff of the version seen against the disk and moves no mark (CHG-02, CHG-03)", async () => {
    const ready: SeenDiff = { kind: "ready", before: "# A\n\num\n", after: "# A\n\num\ndois\n", seenAt: SEEN, fromPair: false, newer: false };
    seenDiff.mockResolvedValue(ready);
    open();
    expect(seenDiff).toHaveBeenCalledWith(9, "spec.md");
    const view = screen.getByRole("region", { name: t("changes.title", { file: "spec.md" }) });
    await waitFor(() => expect(view.textContent).toContain("dois"));
    expect(document.activeElement?.textContent).toBe(t("changes.title", { file: "spec.md" }));
    expect(markSeen).not.toHaveBeenCalled();
  });

  it("opens the diff on the first change, scrolling only the diff (T29r5)", async () => {
    const lines = Array.from({ length: 80 }, (_, i) => `linha acme ${i + 1}`);
    const after = lines.map((l, i) => (i === 59 ? "linha acme 60 alterada" : l)).join("\n");
    seenDiff.mockResolvedValue({ kind: "ready", before: lines.join("\n"), after, seenAt: SEEN, fromPair: false, newer: false });
    open();
    const scroller = await waitFor(() => {
      const el = document.querySelector<HTMLElement>("[data-changes-view] .cm-scroller");
      expect(el).not.toBeNull();
      return el as HTMLElement;
    });
    await waitFor(() => expect(scroller.scrollTop).toBeGreaterThan(0));
    // Some lines of context stay above the change.
    expect(scroller.scrollTop).toBeLessThan(59 * 14);
    expect(document.documentElement.scrollTop).toBe(0);
  });

  it("says loading while the backend compares (CHG-05)", async () => {
    seenDiff.mockReturnValue(new Promise(() => undefined));
    open();
    expect((await screen.findByRole("status")).textContent).toBe(t("changes.loading"));
    // With the app's spinner beside it, hidden from screen readers.
    const spinner = screen.getByRole("status").querySelector("svg");
    expect(spinner?.getAttribute("class")).toContain("animate-spin");
    expect(spinner?.getAttribute("aria-hidden")).toBe("true");
  });

  it("says nothing changed, with a way back (CHG-05)", async () => {
    seenDiff.mockResolvedValue({ kind: "same", seenAt: SEEN });
    open();
    expect((await settled()).textContent).toBe(t("changes.same", { file: "spec.md" }));
    fireEvent.click(screen.getByRole("button", { name: t("changes.back") }));
    expect(useChanged.getState().view).toBeNull();
  });

  it("says why there is no diff and offers the git history (CHG-04)", async () => {
    seenDiff.mockResolvedValue({ kind: "unavailable", reason: "evicted", seenAt: SEEN });
    const show = vi.fn(async () => undefined);
    useHistory.setState({ show });
    open();
    const status = await settled();
    expect(status.textContent).toContain(t("changes.unavailable", { file: "spec.md" }));
    expect(status.textContent).toContain(t("changes.reason.evicted"));
    // Plain words, no jargon: the version seen was not kept (T29r5).
    expect(status.textContent).toContain("A versão que você viu não foi guardada");
    expect(status.textContent).not.toMatch(/base descartada|descartad/);
    fireEvent.click(screen.getByRole("button", { name: t("changes.history") }));
    expect(show).toHaveBeenCalledWith(9);
    expect(useChanged.getState().view).toBeNull();
  });

  it("explains a file never opened", async () => {
    seenDiff.mockResolvedValue({ kind: "unavailable", reason: "unshown", seenAt: SEEN });
    open();
    expect((await settled()).textContent).toContain(t("changes.reason.unshown"));
  });

  it("shows an error with a retry that works (CHG-05)", async () => {
    seenDiff.mockRejectedValueOnce({ code: "user_state_unavailable", message: "base locked" });
    seenDiff.mockResolvedValueOnce({ kind: "same", seenAt: SEEN });
    open();
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain(t("changes.failed"));
    fireEvent.click(screen.getByRole("button", { name: t("changes.retry") }));
    expect((await settled()).textContent).toBe(t("changes.same", { file: "spec.md" }));
    expect(seenDiff).toHaveBeenCalledTimes(2);
  });

  it("shows the ✕ tooltip through the app layer on hover, and its click closes both", async () => {
    seenDiff.mockResolvedValue({ kind: "same", seenAt: SEEN });
    open();
    render(<TooltipLayer />);
    await settled();
    const close = screen.getByRole("button", { name: t("changes.close") });
    expect(close.hasAttribute("title")).toBe(false);
    expect(hoverTip(close)).toBe(t("changes.close"));
    fireEvent.pointerDown(close);
    fireEvent.click(close);
    expect(useChanged.getState().view).toBeNull();
    expect(document.querySelector("[data-tooltip]")).toBeNull();
    act(() => vi.advanceTimersByTime(5000));
    expect(document.querySelector("[data-tooltip]")).toBeNull();
  });

  it("says why the comparison failed, in the app's language when the cause is the local state (T29r5)", async () => {
    seenDiff.mockRejectedValueOnce({ code: "user_state_denied", message: "local state: cannot read seen.sqlite: no permission" });
    open();
    const alert = await screen.findByRole("alert");
    // One sentence, one colon, the verb of a read, the state by what it keeps (Iris, T15).
    expect(alert.textContent).toContain("Não deu para comparar: o Quire não conseguiu ler o histórico do que você viu (sem permissão).");
    expect(alert.textContent?.split(":").length).toBe(2);
    expect(alert.textContent).not.toContain("seen.sqlite");
    expect(alert.textContent).not.toContain("gravad");
    expect(alert.textContent).not.toContain(t("errors.user_state_denied"));
    expect(alert.textContent).not.toContain("local state:");
    expect(alert.querySelector("details")).toBeNull();
  });

  it("keeps any other backend cause as detail, shown under the translated message, not folded away (DEB-02)", async () => {
    seenDiff.mockRejectedValueOnce({ code: "io", message: "Permission denied (os error 13)" });
    open();
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain(`${t("changes.failed")} ${t("errors.io")}`);
    const cause = screen.getByText("Permission denied (os error 13)");
    expect(alert.contains(cause)).toBe(true);
    expect(cause.closest("details")).toBeNull();
  });

  it("closes on Esc and gives the focus back to the button that opened it", async () => {
    seenDiff.mockResolvedValue({ kind: "same", seenAt: SEEN });
    const button = open();
    await settled();
    act(() => {
      fireEvent.keyDown(screen.getByRole("heading", { name: t("changes.title", { file: "spec.md" }) }), { key: "Escape" });
    });
    expect(useChanged.getState().view).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(button));
  });
});
