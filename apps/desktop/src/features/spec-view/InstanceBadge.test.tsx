// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { CopyRef, InstanceSummary, SpecDetail } from "../../lib/ipc";
import type { GroupRow } from "../queue/model";
import { EDGE, popoverShift } from "./popoverPlacement";

const getSpec = vi.fn();
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => ({ code: "x", message: String(e) }),
  commands: {
    getSpec: (specId: number, instanceId: number | null) => getSpec(specId, instanceId),
    readFile: async (_: number, name: string) => ({ name, kind: "text", size: 1, text: "x", large: false }),
    getGates: async () => ({ missing: true, runs: [], counts: { runs: 0, passed: 0, failed: 0, unknown: 0 }, skipped: 0, skippedLines: [] }),
    getLessons: async () => ({ lessons: [], skipped: 0, skippedLines: [] }),
  },
}));

const { InstanceBadge } = await import("./InstanceBadge");
const { useSpecView } = await import("./store");
const { reasonText } = await import("../queue/model");
const { tipOf } = await import("../../ui/tooltip.testing");

const now = Date.now();
const inst = (id: number, over: Partial<InstanceSummary>): InstanceSummary => ({
  id,
  path: `/ws/${id}/.specs/features/acme-170-rate-limit`,
  repoRoot: `/ws/${id}`,
  branch: "main",
  kind: "checkout",
  mtimeMs: now - 2 * 86400000,
  sameAsDefault: true,
  contentHash: "a",
  title: null,
  status: null,
  issueUrl: null,
  progress: null,
  ...over,
});

function detail(instanceIndex: number, instances: InstanceSummary[], badge: number | null): SpecDetail {
  return {
    project: { id: 1, name: "acme_gateway", displayName: "acme_gateway", preset: "sdd", issueUrlBase: null },
    spec: { id: 7, folder: "acme-170-rate-limit", issueKey: "ACME-170", instances, defaultIndex: 0, versionsBadge: badge },
    instanceIndex,
    files: [],
    tabs: ["spec.md", "tasks.md"],
    others: [],
    excluded: [],
    header: [],
    headerFiles: [],
    missingFiles: [],
    statusTone: null,
    blockers: { kind: "unknown" },
  };
}

const three = [
  inst(1, { branch: "feat/acme-170-rate-limit", kind: "worktree", repoRoot: "/ws/external/acme-170/acme_gateway", mtimeMs: now - 3 * 60000, contentHash: "b" }),
  inst(2, { repoRoot: "/ws/projects/acme_gateway" }),
  inst(3, { branch: "feat/acme-142", kind: "worktree", repoRoot: "/ws/projects/.worktrees/acme-142/acme_gateway" }),
];

const windowWidth = window.innerWidth;
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  window.innerWidth = windowWidth;
  getSpec.mockReset();
});

describe("instance switcher", () => {
  it("shows the versions badge and lists every instance with branch, kind, path, age and state (DUP-05)", () => {
    useSpecView.setState({ detail: detail(0, three, 2), specId: 7 });
    render(<InstanceBadge />);
    const trigger = screen.getByRole("button", { name: "Trocar instância da spec (2 versões entre 3 cópias)" });
    expect(within(trigger).getByText("2 versões")).toBeTruthy();
    fireEvent.click(trigger);
    const dialog = screen.getByRole("dialog", { name: "2 versões entre 3 cópias de acme-170-rate-limit" });
    const radios = within(dialog).getAllByRole("radio");
    expect(radios).toHaveLength(3);
    expect(within(dialog).getByText("aberta")).toBeTruthy();
    expect(within(dialog).getAllByText("diverge")).toHaveLength(2);
    expect(within(dialog).getByText("modificada há 3 min")).toBeTruthy();
    expect(within(dialog).getAllByText("modificada há 2 dias")).toHaveLength(2);
    expect(within(dialog).getByText("…/external/acme-170/acme_gateway")).toBeTruthy();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("says two versions in three copies with the words of the queue (FIL-03)", () => {
    useSpecView.setState({ detail: detail(0, three, 2), specId: 7 });
    render(<InstanceBadge />);
    const copy = (id: number) => ({ instanceId: id }) as CopyRef;
    const row = { type: "diverged", divergence: { versions: [[copy(1)], [copy(2), copy(3)]], pair: null, at: null } } as unknown as GroupRow;
    const queue = reasonText(row);
    expect(queue).toBe("2 versões entre 3 cópias");
    const trigger = screen.getByRole("button", { name: `Trocar instância da spec (${queue})` });
    expect(within(trigger).getByText("2 versões")).toBeTruthy();
    expect(queue.startsWith("2 versões ")).toBe(true);
    fireEvent.click(trigger);
    expect(screen.getByRole("dialog", { name: `${queue} de acme-170-rate-limit` })).toBeTruthy();
  });

  it("switches instance keeping the tab and remembers it for the session (DUP-04)", async () => {
    useSpecView.setState({ detail: detail(0, three, 2), specId: 7, tab: "tasks.md", chosen: {} });
    getSpec.mockImplementation(async (_s: number, i: number | null) => detail(i === 2 ? 1 : 0, three, 2));
    render(<InstanceBadge />);
    fireEvent.click(screen.getByRole("button", { name: /Trocar instância/ }));
    fireEvent.click(screen.getAllByRole("radio")[1] as HTMLElement);
    fireEvent.click(screen.getByRole("button", { name: "Abrir esta" }));
    await vi.waitFor(() => expect(useSpecView.getState().detail?.instanceIndex).toBe(1));
    expect(getSpec).toHaveBeenCalledWith(7, 2);
    expect(useSpecView.getState().tab).toBe("tasks.md");
    expect(useSpecView.getState().chosen).toEqual({ 7: 2 });
    await useSpecView.getState().open(7);
    expect(getSpec).toHaveBeenLastCalledWith(7, 2);
  });

  it("below 1100 px of header the branch takes 12ch, leaving the room to the spec name; the full name stays in the tooltip (T23)", () => {
    useSpecView.setState({ detail: detail(0, three, null), specId: 7 });
    render(<InstanceBadge />);
    const trigger = screen.getByRole("button", { name: /Trocar instância/ });
    const branch = within(trigger).getByText("feat/acme-170-rate-limit");
    // 20ch from 1100 to 1200 px, 34ch from 1200 px, 12ch below 1100 px and 10ch below L2 (800 px);
    // the header is the container. Tailwind writes the smaller `@max-*` last, so it wins.
    expect(branch.className.split(" ")).toEqual(
      expect.arrayContaining(["truncate", "max-w-[20ch]", "@max-[1100px]:max-w-[12ch]", "@max-[800px]:max-w-[10ch]", "@[1200px]:max-w-[34ch]"]),
    );
    const full = "Branch feat/acme-170-rate-limit em /ws/1/.specs/features/acme-170-rate-limit";
    expect(trigger.getAttribute("aria-description")).toBe(full);
    expect(tipOf(trigger)).toBe(full);
  });

  it("a spec with one instance has no badge and no switcher", () => {
    useSpecView.setState({ detail: detail(0, [inst(1, {})], null) });
    render(<InstanceBadge />);
    expect(screen.queryByRole("button")).toBeNull();
    expect(screen.queryByText(/versões/)).toBeNull();
    expect(screen.getByRole("group", { name: "Instância exibida" })).toBeTruthy();
  });

  it("moves into the window when the chip ends before the popover's width, also while open (SKI-55)", () => {
    // jsdom has no layout: the chip and the widths are the ones measured in WebKitGTK 2.50 at
    // 960x600 and 150%. This covers the measuring and its wiring, not the final pixels.
    let chipRight = 356;
    vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(424);
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(() => new DOMRect(chipRight - 127, 9, 127, 30));
    const resize = (width: number, right: number) => {
      window.innerWidth = width;
      chipRight = right;
      fireEvent(window, new Event("resize"));
    };
    window.innerWidth = 640;
    useSpecView.setState({ detail: detail(0, three, 2), specId: 7 });
    render(<InstanceBadge />);
    fireEvent.click(screen.getByRole("button", { name: /Trocar instância/ }));
    const dialog = screen.getByRole("dialog");
    const left = () => chipRight - 424 - (parseFloat(dialog.style.right) || 0);
    expect(left()).toBe(EDGE);
    resize(1280, 911);
    expect(dialog.style.right).toBe("");
    resize(480, 338);
    expect(left()).toBe(EDGE);
  });

  it("scrolls the list, and only it, to the whole option that takes the focus", () => {
    // No layout in jsdom: a list 200 px tall at y 100, with options of 80 px.
    vi.spyOn(Element.prototype, "clientHeight", "get").mockReturnValue(200);
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      if (this.tagName !== "LABEL") return new DOMRect(0, 100, 424, 200);
      const list = this.parentElement as HTMLElement;
      return new DOMRect(0, 100 + [...list.children].indexOf(this) * 80 - list.scrollTop, 424, 80);
    });
    useSpecView.setState({ detail: detail(0, three, 2), specId: 7 });
    render(<InstanceBadge />);
    fireEvent.click(screen.getByRole("button", { name: /Trocar instância/ }));
    const list = screen.getByRole("radiogroup");
    expect(list.scrollTop).toBe(0);
    const radios = screen.getAllByRole("radio");
    radios[2]?.focus();
    expect(list.scrollTop).toBe(40);
    radios[0]?.focus();
    expect(list.scrollTop).toBe(0);
  });
});

describe("popoverShift", () => {
  it("leaves the popover aligned with the chip where it fits", () => {
    expect(popoverShift(911, 424, 1280)).toBe(0);
    expect(popoverShift(424 + EDGE, 424, 640)).toBe(0);
  });

  it("keeps both sides in the window, whatever the chip and the width", () => {
    for (let win = 300; win <= 2000; win += 20) {
      const width = Math.min(424, win - 2 * EDGE);
      for (let chip = 0; chip <= win + 100; chip += 10) {
        const right = chip + popoverShift(chip, width, win);
        expect(right - width).toBeGreaterThanOrEqual(EDGE);
        expect(right).toBeLessThanOrEqual(win - EDGE);
      }
    }
  });
});
