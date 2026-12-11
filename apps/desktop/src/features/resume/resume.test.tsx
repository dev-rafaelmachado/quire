// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CopyRef, Navigation, ResumeCopy, ResumeItem, ResumeView, SpecDetail, UserStateInfo } from "../../lib/ipc";

const getResume = vi.fn<() => Promise<ResumeView>>();
const recordVisit = vi.fn<(instanceId: number, file: string | null) => Promise<null>>();
const forgetRecent = vi.fn<(project: string, spec: string) => Promise<null>>();
const getNavigation = vi.fn<() => Promise<Navigation>>();
const updateNavigation = vi.fn<(patch: unknown) => Promise<null>>();
const forgetNavigation = vi.fn<() => Promise<UserStateInfo>>();
const userStateInfo = vi.fn<() => Promise<UserStateInfo>>();
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => e,
  commands: {
    getResume: () => getResume(),
    recordVisit: (id: number, file: string | null) => recordVisit(id, file),
    forgetRecent: (project: string, spec: string) => forgetRecent(project, spec),
    getNavigation: () => getNavigation(),
    updateNavigation: (patch: unknown) => updateNavigation(patch),
    forgetNavigation: () => forgetNavigation(),
    userStateInfo: () => userStateInfo(),
    getSpec: async () => Promise.reject({ code: "not_found", message: "" }),
    triageQueue: async () => null,
    takeCliOpen: async () => null,
  },
  events: { specsChanged: { listen: async () => () => undefined } },
}));

const { ResumeCard, OpenEmpty, VISIBLE_RECENTS } = await import("./ResumeCard");
const { TIP_DELAY, TooltipLayer, hideTooltip } = await import("../../ui");
const { cancelRestore, resetResume, restoreOnOpen, restoreState, useResume } = await import("./store");
const { keepNavigation, recordVisits, resetKeep, FILTER } = await import("./persist");
const { applyCliOpen } = await import("../workspace/cli");
const { useWorkspace } = await import("../workspace/store");
const { useSpecView } = await import("../spec-view/store");
const { useNavigation } = await import("../navigation/store");
const { useEditor } = await import("../editor/store");
const { usePalette } = await import("../palette/store");
const { useQueue } = await import("../queue/store");
const { NO_FILTER } = await import("../queue/model");
const { LocalState } = await import("../settings/LocalState");

const NOW = Date.UTC(2026, 11, 10, 12, 0, 0);
const MINUTE = 60_000;
const BILLING = "/home/dev/acme/acme_billing/.git";
const PORTAL = "/home/dev/acme/acme_portal/.git";

function copy(specId: number, instanceId: number, project: string, spec: string, worktree: string | null, branch: string): CopyRef {
  const repo = project === BILLING ? "acme_billing" : "acme_portal";
  const repoRoot = worktree ? `/home/dev/acme/${repo}-wt/${worktree}` : `/home/dev/acme/${repo}`;
  const relPath = `.specs/features/${spec}`;
  return { identity: { project, spec, copy: `${repoRoot}/${relPath}` }, instanceId, specId, path: `${repoRoot}/${relPath}`, repoRoot, relPath, branch, kind: worktree ? "worktree" : "checkout" };
}

function found(c: CopyRef, title: string | null, issueKey: string | null = null): ResumeCopy {
  return { copy: c, title, issueKey };
}

function available(c: CopyRef, projectName: string, title: string, file: string | null, minutesAgo: number): ResumeItem {
  return { project: c.identity.project, spec: c.identity.spec, copy: c.path, projectName, file, at: NOW - minutesAgo * MINUTE, target: { state: "available", found: found(c, title) } };
}

const retry = available(copy(11, 111, BILLING, "acme-101-invoice-retry", "invoice-retry", "feat/invoice-retry"), "acme_billing", "ACME-101 Retentativa de faturas", "tasks.md", 4);
const login = available(copy(12, 121, PORTAL, "acme-207-login-throttle", null, "main"), "acme_portal", "ACME-207 Limite de login", null, 38);
const tax = available(copy(13, 131, BILLING, "acme-118-tax-export", null, "main"), "acme_billing", "ACME-118 Exportação de impostos", "design.md", 130);

/** The worktree of the last visit was removed: two other copies of the same spec remain. */
const goneRetry: ResumeItem = {
  project: BILLING,
  spec: "acme-101-invoice-retry",
  copy: "/home/dev/acme/acme_billing-wt/old/.specs/features/acme-101-invoice-retry",
  projectName: "acme_billing",
  file: "tasks.md",
  at: NOW - 12 * MINUTE,
  target: {
    state: "gone",
    alternatives: [
      found(copy(11, 112, BILLING, "acme-101-invoice-retry", null, "main"), "ACME-101 Retentativa de faturas"),
      found(copy(11, 111, BILLING, "acme-101-invoice-retry", "invoice-retry", "feat/invoice-retry"), "ACME-101 Retentativa de faturas"),
    ],
  },
};

const view = (items: ResumeItem[], onOpen: ResumeView["onOpen"] = "home"): ResumeView => ({ items, onOpen });

const info: UserStateInfo = {
  dir: "/home/dev/.local/share/quire/user-state",
  files: [{ name: "navigation.json", bytes: 312 }],
  marks: 0,
  bases: 0,
  baseBytes: 0,
  maxFileBytes: 2 * 1024 * 1024,
  budgetBytes: 64 * 1024 * 1024,
  rememberSeen: true,
  warning: null,
};

const emptyNavigation: Navigation = { recents: [], filters: {}, collapsed: [], palette: [], layout: { sidebarCollapsed: false, rightCollapsed: false }, zoom: 100 };

beforeEach(() => {
  vi.spyOn(Date, "now").mockReturnValue(NOW);
  for (const f of [getResume, recordVisit, forgetRecent, getNavigation, updateNavigation, forgetNavigation, userStateInfo]) f.mockReset();
  recordVisit.mockResolvedValue(null);
  forgetRecent.mockResolvedValue(null);
  updateNavigation.mockResolvedValue(null);
  userStateInfo.mockResolvedValue(info);
  getNavigation.mockResolvedValue(emptyNavigation);
  resetResume();
  resetKeep();
  useWorkspace.setState({ projects: [], selectedSpecId: null, prefsOpen: false, config: null, scan: null, text: "", status: "all", collapsed: {}, highlight: null, pick: null });
  useSpecView.setState({ specId: null, detail: null, tab: null, file: null, chosen: {}, requestedTab: null });
  useNavigation.setState({ back: [], forward: [] });
  useEditor.setState({ dirty: false, buffer: null });
  usePalette.setState({ recent: [] });
  useQueue.setState({ filter: NO_FILTER });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("Retomar de onde parei (A2c)", () => {
  it("shows Continuar with project, branch · worktree and tab, then the recents, and opens on the tab kept (RES-01)", async () => {
    getResume.mockResolvedValue(view([retry, login, tax]));
    render(<ResumeCard />);
    const card = (await screen.findByRole("list", { name: "Continuar" })) as HTMLElement;
    const next = within(card).getByRole("button");
    expect(next.textContent).toContain("ACME-101 Retentativa de faturas");
    expect(next.textContent).toContain("acme_billing · feat/invoice-retry · acme_billing-wt/invoice-retry · aba tasks");
    expect(next.textContent).toContain("há 4 min");
    const recents = within(screen.getByRole("list", { name: "Recentes" })).getAllByRole("button");
    expect(recents.map((b) => b.textContent?.includes("ACME-207") || b.textContent?.includes("ACME-118"))).toEqual([true, true]);
    expect(recents[0]?.textContent).toContain("acme_portal · main · acme_portal");
    expect(recents[0]?.textContent).not.toContain("aba");

    // One tab stop for the whole list; the arrows move between the recents.
    expect(next.tabIndex).toBe(0);
    expect(recents.every((b) => b.tabIndex === -1)).toBe(true);
    next.focus();
    fireEvent.keyDown(next, { key: "ArrowDown" });
    expect(document.activeElement).toBe(recents[0]);

    fireEvent.click(next);
    await waitFor(() => expect(useWorkspace.getState().selectedSpecId).toBe(11));
    expect(useSpecView.getState().chosen).toEqual({ 11: 111 });
    expect(useSpecView.getState().requestedTab).toBe("tasks.md");
    // The home screen is a position: Alt+← comes back to it.
    expect(useNavigation.getState().back).toHaveLength(1);
  });

  it("shows Continuar and 4 recents, then \"Ver mais\" expands the other recents in place (A2c-1)", async () => {
    // Eight recents, as kept by default: Continuar and seven more.
    const more = [5, 6, 7, 8, 9].map((n) => available(copy(20 + n, 200 + n, PORTAL, `acme-30${n}-extra`, null, "main"), "acme_portal", `ACME-30${n} Extra`, null, 60 * n));
    getResume.mockResolvedValue(view([retry, login, tax, ...more]));
    render(<ResumeCard />);
    await screen.findByRole("list", { name: "Continuar" });
    const recents = () => within(screen.getByRole("list", { name: "Recentes" })).getAllByRole("button");
    expect(VISIBLE_RECENTS).toBe(4);
    expect(recents().map((b) => b.textContent?.match(/ACME-\d+/)?.[0])).toEqual(["ACME-207", "ACME-118", "ACME-305", "ACME-306"]);
    const toggle = screen.getByRole("button", { name: "Ver mais 3" });
    expect(toggle.tagName).toBe("BUTTON");
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    expect(toggle.getAttribute("aria-controls")).toBe(screen.getByRole("list", { name: "Recentes" }).id);
    // The arrows stop at the last recent shown.
    const shown = recents();
    shown[3]?.focus();
    fireEvent.keyDown(shown[3] as HTMLElement, { key: "ArrowDown" });
    expect(document.activeElement).toBe(shown[3]);

    // A real button in the tab order (Enter and Space press it natively).
    expect(toggle.tabIndex).toBe(0);
    toggle.focus();
    fireEvent.click(toggle);
    expect(recents()).toHaveLength(7);
    expect(recents().at(-1)?.textContent).toContain("ACME-309");
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    expect(toggle.textContent).toBe("Ver menos");
    expect(document.activeElement).toBe(toggle);
    fireEvent.keyDown(recents()[3] as HTMLElement, { key: "ArrowDown" });
    expect(document.activeElement).toBe(recents()[4]);
    fireEvent.click(toggle);
    expect(recents()).toHaveLength(4);
    cleanup();

    // Continuar and up to 4 recents need no button.
    getResume.mockResolvedValue(view([retry, login, tax, ...more.slice(0, 2)]));
    render(<ResumeCard />);
    await screen.findByRole("list", { name: "Continuar" });
    expect(recents()).toHaveLength(4);
    expect(screen.queryByRole("button", { name: /^Ver mais/ })).toBeNull();
  });

  it("keeps the missing copy and all seven other recents available in a short window (T31)", async () => {
    vi.stubGlobal("innerHeight", 400); // 960×600 at 150%.
    try {
      const more = [5, 6, 7, 8, 9].map((n) => available(copy(20 + n, 200 + n, PORTAL, `acme-30${n}-extra`, null, "main"), "acme_portal", `ACME-30${n} Extra`, null, 60 * n));
      getResume.mockResolvedValue(view([goneRetry, login, tax, ...more]));
      render(<ResumeCard />);
      const saved = within(await screen.findByRole("list", { name: "Continuar" })).getByRole("button");
      expect(saved.getAttribute("aria-expanded")).toBe("false");
      expect(screen.queryByRole("button", { name: /^Abrir outra cópia/ })).toBeNull();
      const recents = screen.getByRole("button", { name: "Ver mais 7 recentes" });
      expect(screen.queryByRole("list", { name: "Recentes" })).toBeNull();
      fireEvent.click(saved);
      expect(saved.getAttribute("aria-expanded")).toBe("true");
      expect(screen.getByText("…/acme-101-invoice-retry", { exact: false })).toBeTruthy();
      fireEvent.click(recents);
      expect(within(screen.getByRole("list", { name: "Recentes" })).getAllByRole("button")).toHaveLength(7);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("records the copy and the tab the reader settles on, by instance, once per change (RES-01, RES-03)", async () => {
    const stop = recordVisits(0);
    const instance = { id: 111 };
    const detail = { spec: { id: 11, instances: [instance] }, instanceIndex: 0, tabs: ["spec.md", "tasks.md"], others: [] } as unknown as SpecDetail;
    useSpecView.setState({ specId: 11, detail, tab: "spec.md", file: "spec.md" });
    await waitFor(() => expect(recordVisit).toHaveBeenLastCalledWith(111, null));
    useSpecView.setState({ tab: "tasks.md", file: "tasks.md" });
    await waitFor(() => expect(recordVisit).toHaveBeenLastCalledWith(111, "tasks.md"));
    useSpecView.setState({ outline: [] });
    await new Promise((r) => setTimeout(r, 5));
    expect(recordVisit).toHaveBeenCalledTimes(2);
    stop();
  });

  it("\"Reabrir a última spec\" opens it once the projects are listed (RES-02)", async () => {
    getResume.mockResolvedValue(view([retry, login], "last-spec"));
    await restoreOnOpen();
    await waitFor(() => expect(useWorkspace.getState().selectedSpecId).toBe(11));
    expect(useSpecView.getState().requestedTab).toBe("tasks.md");
    expect(restoreState()).toBe("done");
  });

  it("quire open arriving while the restore is pending wins, and the restore is dropped (RES-02)", async () => {
    let answer: (v: ResumeView) => void = () => undefined;
    getResume.mockImplementation(() => new Promise<ResumeView>((r) => (answer = r)));
    const restoring = restoreOnOpen();
    expect(restoreState()).toBe("pending");
    applyCliOpen({ kind: "spec", specId: 12, instanceId: 121, file: null });
    expect(restoreState()).toBe("cancelled");
    answer(view([retry, login], "last-spec"));
    await restoring;
    await new Promise((r) => setTimeout(r, 0));
    expect(useWorkspace.getState().selectedSpecId).toBe(12);
    expect(useSpecView.getState().chosen).toEqual({ 12: 121 });

    // `quire .` (a highlight, nothing selected) comes first too.
    resetResume();
    useWorkspace.setState({ selectedSpecId: null });
    getResume.mockResolvedValue(view([retry], "last-spec"));
    applyCliOpen({ kind: "highlight", query: "/home/dev/acme/acme_billing", specIds: [11] });
    await restoreOnOpen();
    expect(useWorkspace.getState().selectedSpecId).toBeNull();
    expect(restoreState()).toBe("cancelled");
  });

  it("\"Vazio\" leaves the center blank until the reader goes home; \"Tela inicial\" opens nothing (RES-02)", async () => {
    getResume.mockResolvedValue(view([retry], "empty"));
    await restoreOnOpen();
    expect(useResume.getState().blank).toBe(true);
    expect(useWorkspace.getState().selectedSpecId).toBeNull();
    render(<OpenEmpty />);
    fireEvent.click(screen.getByRole("button", { name: "Ir para a tela inicial" }));
    expect(useResume.getState().blank).toBe(false);

    resetResume();
    getResume.mockResolvedValue(view([retry], "home"));
    await restoreOnOpen();
    expect(useResume.getState().blank).toBe(false);
    expect(useWorkspace.getState().selectedSpecId).toBeNull();
    cancelRestore();
    expect(restoreState()).toBe("done");
  });

  it("a gone copy says so, opens nothing on its own and offers only the other copies of the spec (RES-04)", async () => {
    getResume.mockResolvedValue(view([goneRetry, login], "last-spec"));
    await restoreOnOpen();
    expect(useWorkspace.getState().selectedSpecId).toBeNull();

    render(<ResumeCard />);
    const group = await screen.findByRole("group", { name: "acme-101-invoice-retry não está mais disponível" });
    expect(screen.getByRole("list", { name: "Continuar" }).textContent).toContain("Não está mais disponível");
    expect(within(group).getByText(/nada foi aberto/)).toBeTruthy();
    // The notice sits under the name, not on its line: at 200% in 960x700 the two shared the
    // line and the name cut to "ACME-101-inv…" (T23).
    const card = within(screen.getByRole("list", { name: "Continuar" })).getAllByRole("button")[0] as HTMLElement;
    const [nameLine, meta] = [...card.children] as HTMLElement[];
    expect(nameLine?.textContent).toContain("acme-101-invoice-retry");
    expect(nameLine?.textContent).not.toContain("Não está mais disponível");
    expect(meta?.hasAttribute("data-resume-meta")).toBe(true);
    expect(meta?.textContent).toContain("Não está mais disponível");
    expect(meta?.textContent).toContain("acme_billing");
    // The project wraps to its own line before it truncates.
    expect(meta?.className.split(" ")).toEqual(expect.arrayContaining(["flex-wrap", "min-w-0"]));
    expect(within(group).getByText("Há 2 outras cópias desta spec neste projeto:")).toBeTruthy();
    const offers = within(group).getAllByRole("button", { name: /^Abrir / });
    expect(offers.map((b) => b.textContent)).toEqual(["Abrir main · acme_billing", "Abrir feat/invoice-retry · acme_billing-wt/invoice-retry"]);
    // Clicking the card itself does not pick one.
    fireEvent.click(within(screen.getByRole("list", { name: "Continuar" })).getAllByRole("button")[0] as HTMLElement);
    expect(useWorkspace.getState().selectedSpecId).toBeNull();

    fireEvent.click(offers[0] as HTMLElement);
    await waitFor(() => expect(useWorkspace.getState().selectedSpecId).toBe(11));
    expect(useSpecView.getState().chosen).toEqual({ 11: 112 });
    expect(useSpecView.getState().requestedTab).toBe("tasks.md");
  });

  it("the gone copy shows as …/folder, breaking only after / and -, with the whole path in the tooltip (RES-04)", async () => {
    const gone: ResumeItem = { ...goneRetry, spec: "ACME-101-invoice-retry", copy: "/home/dev/acme/acme_billing-wt/invoice-retry-old/.specs/features/ACME-101-invoice-retry" };
    getResume.mockResolvedValue(view([gone, login]));
    render(
      <>
        <ResumeCard />
        <TooltipLayer />
      </>,
    );
    const group = await screen.findByRole("group", { name: "ACME-101-invoice-retry não está mais disponível" });
    const path = group.querySelector("[data-gone-path]") as HTMLElement;
    const shown = path.querySelector("[aria-hidden]") as HTMLElement;
    expect(shown.textContent).toBe("…/ACME-101-invoice-retry");
    // Break opportunities after each / and -, none inside a word; anywhere only as a last resort.
    expect(shown.innerHTML).toBe("…/<wbr>ACME-<wbr>101-<wbr>invoice-<wbr>retry");
    expect(path.className).not.toContain("break-all");
    expect(path.className).toContain("[overflow-wrap:anywhere]");
    // A screen reader hears the whole path; the pointer gets it in the app tooltip.
    expect(within(path).getByText(gone.copy).className).toContain("sr-only");
    expect(path.getAttribute("title")).toBeNull();
    vi.useFakeTimers();
    try {
      fireEvent.pointerEnter(path);
      act(() => vi.advanceTimersByTime(TIP_DELAY + 10));
      expect(document.querySelector("[data-tooltip]")?.textContent).toBe(gone.copy);
    } finally {
      hideTooltip();
      vi.useRealTimers();
    }
  });

  it("a gone recent further down opens its offer on a click, and can be removed (RES-04)", async () => {
    const lonely: ResumeItem = { ...goneRetry, spec: "acme-099-old", target: { state: "gone", alternatives: [] } };
    getResume.mockResolvedValue(view([login, lonely]));
    render(<ResumeCard />);
    const row = await screen.findByRole("button", { name: /acme-099-old, acme_billing: não está mais disponível/ });
    expect(row.getAttribute("aria-expanded")).toBe("false");
    fireEvent.click(row);
    expect(row.getAttribute("aria-expanded")).toBe("true");
    const group = screen.getByRole("group", { name: "acme-099-old não está mais disponível" });
    expect(within(group).getByText("Não há outra cópia desta spec neste projeto.")).toBeTruthy();
    getResume.mockResolvedValue(view([login]));
    fireEvent.click(within(group).getByRole("button", { name: "Remover dos recentes" }));
    await waitFor(() => expect(forgetRecent).toHaveBeenCalledWith(BILLING, "acme-099-old"));
    await waitFor(() => expect(screen.queryByText("acme-099-old")).toBeNull());
    expect(useWorkspace.getState().selectedSpecId).toBeNull();
  });

  it("after the state is forgotten the home screen starts with \"Ainda não há recentes\" (RES-06)", async () => {
    getResume.mockResolvedValue(view([retry, login]));
    forgetNavigation.mockResolvedValue(info);
    render(
      <>
        <ResumeCard />
        <LocalState rememberSeen editable onRememberSeen={() => undefined} />
      </>,
    );
    await screen.findByRole("list", { name: "Continuar" });
    getResume.mockResolvedValue(view([]));
    fireEvent.click(await screen.findByRole("button", { name: "Esquecer o estado" }));
    expect(await screen.findByText("Ainda não há recentes")).toBeTruthy();
    expect(screen.queryByRole("list", { name: "Continuar" })).toBeNull();
    expect(forgetNavigation).toHaveBeenCalledTimes(1);
  });

  it("filters, collapsed projects and palette recents come back as they were, and only a change is written (RES-07)", async () => {
    getNavigation.mockResolvedValue({
      ...emptyNavigation,
      filters: { [FILTER.text]: "acme", [FILTER.status]: "inProgress", [FILTER.projects]: JSON.stringify([BILLING]), [FILTER.kinds]: JSON.stringify(["gate-failed", "not-a-kind"]) },
      collapsed: [PORTAL],
      palette: [`spec:${BILLING}::acme-101-invoice-retry`, "theme"],
    });
    await keepNavigation();
    const ws = useWorkspace.getState();
    expect(ws.text).toBe("acme");
    expect(ws.status).toBe("inProgress");
    expect(ws.collapsed).toEqual({ [PORTAL]: true });
    expect(useQueue.getState().filter).toEqual({ projects: [BILLING], kinds: ["gate-failed"] });
    expect(usePalette.getState().recent).toEqual([`spec:${BILLING}::acme-101-invoice-retry`, "theme"]);
    await new Promise((r) => setTimeout(r, 450));
    expect(updateNavigation).not.toHaveBeenCalled();

    act(() => {
      useWorkspace.getState().toggleProject(BILLING);
      useWorkspace.getState().setStatus("all");
    });
    await waitFor(() => expect(updateNavigation).toHaveBeenCalledTimes(1));
    expect(updateNavigation).toHaveBeenLastCalledWith({
      filters: { [FILTER.text]: "acme", [FILTER.projects]: JSON.stringify([BILLING]), [FILTER.kinds]: JSON.stringify(["gate-failed"]) },
      collapsed: [BILLING, PORTAL].sort(),
    });

    act(() => usePalette.getState().remember("prefs"));
    await waitFor(() => expect(updateNavigation).toHaveBeenCalledTimes(2));
    expect(updateNavigation).toHaveBeenLastCalledWith({ palette: ["prefs", `spec:${BILLING}::acme-101-invoice-retry`, "theme"] });
  });
});
