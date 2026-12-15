// @vitest-environment jsdom
// T32: "Marcar como visto" and "Pular por agora" straight from the queue (QAC-01..QAC-06).
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Bulk, QueueFilter, QueueReason, QueueView as View } from "../../lib/ipc";

const triageQueue = vi.fn();
const markFilesSeen = vi.fn();
const undoSeen = vi.fn();
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => e,
  commands: {
    triageQueue: (...a: unknown[]) => triageQueue(...a),
    triageResolve: async () => ({ resolution: { kind: "gone" }, specId: null, instanceId: null }),
    getSpec: async () => Promise.reject({ code: "not_found", message: "" }),
    markFilesSeen: (...a: unknown[]) => markFilesSeen(...a),
    undoSeen: (...a: unknown[]) => undoSeen(...a),
    changedSummary: async () => [],
  },
  events: { triageChanged: { listen: async () => () => undefined } },
}));

const { QueueView } = await import("./QueueView");
const { setQueueSource, useQueue } = await import("./store");
const { pretendHover, startQueueActionsDemo } = await import("./actionsDemo");
const { demoView } = await import("./demo");
const { NO_FILTER, rowsOf } = await import("./model");
const { notSeeable, rowFingerprint, useQueueActions } = await import("./actions");
const { useSeen } = await import("../seen/store");
const { setLocale, t } = await import("../../lib/i18n");
const { tipOf } = await import("../../ui/tooltip.testing");

const NOW = Date.UTC(2026, 11, 10, 12, 0, 0);
const BACKUP = "ACME-310 Rotação de backups";
const INVOICE = "ACME-101 Repetir cobrança de fatura";

/** What the core answers: the demo queue, minus the reasons `gone` names, with `edit` applied. */
let gone = new Set<string>();
let edit: (v: View) => View = (v) => v;
function answer(filter: QueueFilter = NO_FILTER): View {
  const v = demoView("queue", filter, NOW);
  const groups = v.groups
    .map((g) => ({ ...g, copies: g.copies.map((c) => ({ ...c, reasons: c.reasons.filter((r) => !gone.has(r.key)) })).filter((c) => c.reasons.length > 0) }))
    .filter((g) => g.copies.length > 0 || g.divergence !== null);
  return edit({ ...v, groups });
}

function bulk(changed = 1): Bulk {
  return { action: "allSeen", token: 7, changed, unavailable: 0 };
}

function list(): HTMLElement {
  return screen.getByRole("list", { name: /Motivos/ });
}

function rows(): HTMLElement[] {
  return [...list().querySelectorAll<HTMLElement>("[data-row]")];
}

/** The row of spec `spec` whose kind label is `kind`. */
function row(spec: string, kind: string, where: HTMLElement = list()): HTMLElement {
  const found = [...where.querySelectorAll<HTMLElement>("[data-row]")].find((r) => (r.getAttribute("aria-label") ?? "").startsWith(`${spec}: ${kind}`));
  if (!found) throw new Error(`${spec}: ${kind}`);
  return found;
}

function actionsOf(r: HTMLElement): HTMLElement {
  return within(r.closest("li") as HTMLElement).getByRole("group", { name: /^Ações: / });
}

function live(): HTMLElement {
  return document.querySelector("[data-queue-live]") as HTMLElement;
}

function changedReasons(spec: string): QueueReason[] {
  return demoView("queue", NO_FILTER, NOW)
    .groups.filter((g) => g.title?.startsWith(spec))
    .flatMap((g) => g.copies.flatMap((c) => c.reasons))
    .filter((r) => r.signal.kind === "changed");
}

async function shown(): Promise<void> {
  await screen.findByRole("heading", { name: new RegExp(INVOICE) });
}

beforeEach(() => {
  vi.spyOn(Date, "now").mockReturnValue(NOW + 60_000);
  gone = new Set();
  edit = (v) => v;
  triageQueue.mockReset();
  markFilesSeen.mockReset();
  undoSeen.mockReset();
  triageQueue.mockImplementation(async (filter: QueueFilter) => answer(filter));
  useQueue.setState({ filter: NO_FILTER, view: null, answered: false, error: null, focused: null, scrollTop: 0, opening: null, notice: null, expanded: {}, waitingOpen: false });
  useQueueActions.getState().reset();
  useSeen.setState({ message: null, busy: false, pair: null, newerDismissed: false });
});
afterEach(() => {
  cleanup();
  setLocale("pt-BR");
  vi.restoreAllMocks();
});

describe("Marcar como visto na fila (QAC-01)", () => {
  it("marks the row's files with the T14 command, takes the row out at once and undoes with the seen bar", async () => {
    let resolve: (b: Bulk) => void = () => undefined;
    markFilesSeen.mockImplementation(
      (_id: number, names: string[]) =>
        new Promise<Bulk>((r) => {
          resolve = (b) => {
            for (const reason of changedReasons(BACKUP)) if (names.includes(reason.signal.origin.kind === "changed" ? reason.signal.origin.file : "")) gone.add(reason.key);
            r(b);
          };
        }),
    );
    render(<QueueView />);
    await shown();
    const changed = row(BACKUP, "Mudou desde o visto");
    const view = useQueue.getState().view as View;
    const instanceId = view.groups.find((g) => g.title === BACKUP)?.copies[0]?.copy.instanceId;
    const mark = within(actionsOf(changed)).getByRole("button", { name: `Marcar como visto: spec.md em ${BACKUP}` });
    expect(mark.getAttribute("aria-keyshortcuts")).toBe("V");
    fireEvent.click(mark);
    expect(markFilesSeen).toHaveBeenCalledWith(instanceId, ["spec.md"]);
    // Out of the queue at once, before the core answers.
    expect(() => row(BACKUP, "Mudou desde o visto")).toThrow();
    await act(async () => resolve(bulk()));
    await waitFor(() => expect(live().textContent).toContain(`Marcada como vista: spec.md em ${BACKUP}.`));
    expect(() => row(BACKUP, "Mudou desde o visto")).toThrow();

    // "Desfazer" is the T14 undo: same command, same token; the row comes back with the focus.
    undoSeen.mockImplementation(async () => {
      gone = new Set();
      return true;
    });
    fireEvent.click(within(live()).getByRole("button", { name: "Desfazer" }));
    expect(undoSeen).toHaveBeenCalledWith(7);
    await waitFor(() => expect(live().textContent).toContain(`Desfeito: spec.md em ${BACKUP} voltou à fila.`));
    await waitFor(() => expect(document.activeElement).toBe(row(BACKUP, "Mudou desde o visto")));
  });

  it("V on the focused row marks it; every changed file of the row goes in one mark", async () => {
    markFilesSeen.mockResolvedValue(bulk(3));
    render(<QueueView />);
    await shown();
    const avatar = row("ACME-215 Envio de avatar", "Mudou desde o visto");
    avatar.focus();
    fireEvent.keyDown(avatar, { key: "v" });
    expect(markFilesSeen).toHaveBeenCalledTimes(1);
    expect(markFilesSeen.mock.calls[0]?.[1]).toEqual(["design.md", "tasks.md", "requirements/acme-avatar-limits.md"]);
    await waitFor(() => expect(live().textContent).toContain("Marcada como vista:"));
  });

  it("a row the core still lists after the mark comes back (the core is the truth)", async () => {
    markFilesSeen.mockResolvedValue(bulk(0));
    render(<QueueView />);
    await shown();
    fireEvent.click(within(actionsOf(row(BACKUP, "Mudou desde o visto"))).getByRole("button", { name: /^Marcar como visto/ }));
    await waitFor(() => expect(live().textContent).toContain(t("seen.nothingChanged")));
    expect(row(BACKUP, "Mudou desde o visto")).toBeTruthy();
  });
});

describe("Pular por agora (QAC-02, QAC-03)", () => {
  it("P skips the focused row into a closed “Pulados (N)” group, with its own undo", async () => {
    render(<QueueView />);
    await shown();
    const gate = row(INVOICE, "Gate falhou");
    gate.focus();
    fireEvent.keyDown(gate, { key: "p" });
    expect(() => row(INVOICE, "Gate falhou")).toThrow();
    expect(live().textContent).toContain(`Pulada: Gate falhou em ${INVOICE}.`);
    const toggle = screen.getByRole("button", { name: "Pulados (1)" });
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    // Never written anywhere: the skip is this session's memory.
    expect(localStorage.length).toBe(0);
    fireEvent.click(within(live()).getByRole("button", { name: "Desfazer" }));
    expect(row(INVOICE, "Gate falhou")).toBeTruthy();
    expect(document.activeElement).toBe(row(INVOICE, "Gate falhou"));
    expect(live().textContent).toContain(`Voltou à fila: Gate falhou em ${INVOICE}.`);
    expect(screen.queryByRole("button", { name: /^Pulados/ })).toBeNull();
  });

  it("a skipped row comes back when anything in its signals changes, and stays out while they do not", async () => {
    render(<QueueView />);
    await shown();
    fireEvent.click(within(actionsOf(row(INVOICE, "Gate falhou"))).getByRole("button", { name: /^Pular por agora/ }));
    await act(() => useQueue.getState().load());
    expect(() => row(INVOICE, "Gate falhou")).toThrow();
    // A new gate record (another key): something new happened, the row is back.
    edit = (v) => ({
      ...v,
      groups: v.groups.map((g) => ({ ...g, copies: g.copies.map((c) => ({ ...c, reasons: c.reasons.map((r) => (r.signal.kind === "gate-failed" ? { ...r, key: `${r.key}-again` } : r)) })) })),
    });
    await act(() => useQueue.getState().load());
    expect(row(INVOICE, "Gate falhou")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /^Pulados/ })).toBeNull();
  });

  it("the fingerprint is every reason key of the row, so a new reason of the same kind brings it back", () => {
    const groups = demoView("queue", NO_FILTER, NOW).groups;
    const avatar = groups.find((g) => g.title?.startsWith("ACME-215"));
    if (!avatar) throw new Error("ACME-215");
    const changed = rowsOf(avatar).find((r) => r.type === "reason" && r.kind === "changed");
    if (changed?.type !== "reason") throw new Error("changed");
    const fewer = { ...changed, reasons: changed.reasons.slice(1) };
    expect(rowFingerprint(fewer)).not.toBe(rowFingerprint(changed));
    expect(rowFingerprint({ ...changed, reasons: [...changed.reasons].reverse() })).toBe(rowFingerprint(changed));
  });

  it("“Pulados (N)” opens like “Esperando outra coisa”: arrows reach its rows, each goes back with “Voltar à fila” or P", async () => {
    render(<QueueView />);
    await shown();
    fireEvent.click(within(actionsOf(row(INVOICE, "Gate falhou"))).getByRole("button", { name: /^Pular por agora/ }));
    fireEvent.click(within(actionsOf(row("ACME-118 Exportar impostos", "Bloqueada"))).getByRole("button", { name: /^Pular por agora/ }));
    const toggle = screen.getByRole("button", { name: "Pulados (2)" });
    fireEvent.click(toggle);
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    const skipped = screen.getByRole("list", { name: "Pulados (2)" });
    const [first, second] = [...skipped.querySelectorAll<HTMLElement>("[data-row]")];
    expect(first?.getAttribute("aria-label")).toMatch(/^ACME-101 .*: Gate falhou/);
    // The last row of the queue moves down into the skipped ones.
    const last = rows().at(-1) as HTMLElement;
    last.focus();
    fireEvent.keyDown(last, { key: "ArrowDown" });
    expect(document.activeElement).toBe(first);
    const back = within(actionsOf(first as HTMLElement)).getByRole("button", { name: `Voltar à fila: Gate falhou em ${INVOICE}` });
    expect(back.getAttribute("aria-keyshortcuts")).toBe("P");
    fireEvent.click(back);
    expect(row(INVOICE, "Gate falhou")).toBeTruthy();
    // Focus stays in the group, on the next skipped row.
    expect(document.activeElement).toBe(second);
    fireEvent.keyDown(second as HTMLElement, { key: "p" });
    expect(screen.queryByRole("button", { name: /^Pulados/ })).toBeNull();
    expect(document.activeElement).toBe(row("ACME-118 Exportar impostos", "Bloqueada"));
  });
});

describe("Sem marcar como visto (QAC-04)", () => {
  it("a failed gate offers only Pular; the seen slot says why, from the signal kind", async () => {
    render(<QueueView />);
    await shown();
    const actions = actionsOf(row(INVOICE, "Gate falhou"));
    const slot = within(actions).getByRole("button", { name: `Marcar como visto: Gate falhou em ${INVOICE}` });
    expect(slot.getAttribute("aria-disabled")).toBe("true");
    expect(slot.getAttribute("data-no-seen")).toBe("gate-failed");
    const describedBy = slot.getAttribute("aria-describedby") ?? "";
    expect(document.getElementById(describedBy)?.textContent).toBe("Sai quando um gate passar.");
    expect(tipOf(slot)).toBe("Não sai da fila ao ser visto: Sai quando um gate passar.");
    fireEvent.click(slot);
    expect(markFilesSeen).not.toHaveBeenCalled();
    expect(live().textContent).toContain(`Não dá para marcar como visto: Gate falhou em ${INVOICE}. Sai quando um gate passar.`);
    // V says the same and keeps the row.
    const lint = row(INVOICE, "Erro de estrutura");
    lint.focus();
    fireEvent.keyDown(lint, { key: "v" });
    expect(markFilesSeen).not.toHaveBeenCalled();
    expect(live().textContent).toContain("Sai quando o erro de estrutura for corrigido.");
    expect(document.activeElement).toBe(lint);
  });

  it("only rows whose every reason is cleared by seeing get the mark; the rest explain by kind", async () => {
    render(<QueueView />);
    await shown();
    const offered = rows().filter((r) => within(actionsOf(r)).getByRole("button", { name: /^Marcar como visto/ }).getAttribute("aria-disabled") !== "true");
    expect(offered.map((r) => r.getAttribute("aria-label")?.split(":")[1]?.split(",")[0]?.trim())).toEqual(["Mudou desde o visto", "Mudou desde o visto"]);
    const divergence = within(actionsOf(row("ACME-322 Métricas da fila", "Cópias divergem"))).getByRole("button", { name: /^Marcar como visto/ });
    expect(divergence.getAttribute("data-no-seen")).toBe("diverged");
    // A row mixing kinds (built by hand: the queue never does) is decided by its first holdout.
    const groups = demoView("queue", NO_FILTER, NOW).groups;
    const backup = groups.find((g) => g.title === BACKUP);
    const changed = backup ? rowsOf(backup).find((r) => r.type === "reason" && r.kind === "changed") : undefined;
    if (changed?.type !== "reason") throw new Error("changed");
    expect(notSeeable(changed)).toBeNull();
    const [first] = changed.reasons;
    if (!first) throw new Error("reason");
    expect(notSeeable({ ...changed, reasons: [first, { ...first, key: "x", clearedBySeen: false, signal: { ...first.signal, kind: "awaiting-review" } }] })).toBe("awaiting-review");
  });
});

describe("Foco, dicas e anúncios (QAC-05)", () => {
  it("after an action the focus goes to the next row, or the previous for the last one", async () => {
    render(<QueueView />);
    await shown();
    const [first, second] = rows() as [HTMLElement, HTMLElement];
    first.focus();
    fireEvent.keyDown(first, { key: "p" });
    expect(document.activeElement).toBe(second);
    const last = rows().at(-1) as HTMLElement;
    const before = rows().at(-2) as HTMLElement;
    last.focus();
    fireEvent.keyDown(last, { key: "p" });
    expect(document.activeElement).toBe(before);
    // Only the focused row's actions are in the Tab order.
    expect(within(actionsOf(before)).getAllByRole("button").every((b) => b.tabIndex === 0)).toBe(true);
    expect(within(actionsOf(rows()[0] as HTMLElement)).getAllByRole("button").every((b) => b.tabIndex === -1)).toBe(true);
  });

  it("with every row skipped, the focus lands on the empty state's heading", async () => {
    edit = (v) => ({ ...v, groups: v.groups.filter((g) => g.title?.startsWith("ACME-207")) });
    render(<QueueView />);
    await screen.findByRole("heading", { name: /ACME-207/ });
    const only = rows()[0] as HTMLElement;
    only.focus();
    fireEvent.keyDown(only, { key: "p" });
    const heading = screen.getByRole("heading", { name: "Você pulou tudo o que restava" });
    expect(document.activeElement).toBe(heading);
    expect(screen.getByRole("button", { name: "Pulados (1)" })).toBeTruthy();
    expect(screen.queryByText(/^\d+ specs? precisa/)).toBeNull();
    expect(screen.queryByRole("list", { name: /Motivos/ })).toBeNull();
  });

  it("the live region is always there; the buttons use the app tooltip and the T7 sizes, never title", async () => {
    render(<QueueView />);
    await shown();
    expect(live().getAttribute("aria-live")).toBe("polite");
    expect(live().textContent).toBe("");
    const actions = actionsOf(row(BACKUP, "Mudou desde o visto"));
    for (const b of within(actions).getAllByRole("button")) {
      expect(b.hasAttribute("title")).toBe(false);
      expect(b.className).toContain("size-7");
    }
    expect(tipOf(within(actions).getByRole("button", { name: /^Marcar como visto/ }))).toBe("Marcar como visto (V)");
    expect(tipOf(within(actions).getByRole("button", { name: /^Pular por agora/ }))).toBe("Pular por agora (P)");
    expect(document.querySelector("[data-queue-live] [title], [data-row-actions] [title]")).toBeNull();
  });

  it("speaks English too", async () => {
    setLocale("en");
    render(<QueueView />);
    await screen.findByRole("heading", { name: new RegExp(INVOICE) });
    const en = screen.getByRole("list", { name: /^Reasons/ });
    const gate = [...en.querySelectorAll<HTMLElement>("[data-row]")].find((r) => r.getAttribute("aria-label")?.includes("Gate failed")) as HTMLElement;
    gate.focus();
    fireEvent.keyDown(gate, { key: "p" });
    expect(live().textContent).toContain(`Skipped: Gate failed in ${INVOICE}.`);
    expect(screen.getByRole("button", { name: "Skipped (1)" })).toBeTruthy();
  });
});

describe("Atalhos (QAC-06)", () => {
  it("V and P act only on a focused row and only without Ctrl, Alt or Meta", async () => {
    render(<QueueView />);
    await shown();
    const gate = row(INVOICE, "Gate falhou");
    gate.focus();
    for (const mod of [{ ctrlKey: true }, { altKey: true }, { metaKey: true }]) {
      fireEvent.keyDown(gate, { key: "p", ...mod });
      fireEvent.keyDown(gate, { key: "v", ...mod });
    }
    expect(row(INVOICE, "Gate falhou")).toBeTruthy();
    expect(live().textContent).toBe("");
    // Outside the rows (the filters), the letters do nothing.
    const project = screen.getByRole("button", { name: /^Projeto / });
    project.focus();
    fireEvent.keyDown(project, { key: "p" });
    expect(screen.queryByRole("button", { name: /^Pulados/ })).toBeNull();
    // ↑/↓ still move between rows; Enter still opens.
    fireEvent.keyDown(gate, { key: "ArrowDown" });
    expect(document.activeElement).toBe(row(INVOICE, "Erro de estrutura"));
  });
});

/** A Tailwind spacing class's length in rem (`right-1`, `size-7`, `gap-0.5`…: n × 0.25rem). */
function spacing(className: string, prefix: string, absent?: number): number {
  const m = new RegExp(`(?:^|\\s)${prefix}-(\\d+(?:\\.\\d+)?)(?:\\s|$)`).exec(className);
  if (m) return Number(m[1]) * 0.25;
  if (absent !== undefined) return absent;
  throw new Error(`${prefix} in ${className}`);
}

describe("A hora da linha sob as ações (T23)", () => {
  it("hides on the same hover and focus that show the actions, keeping its slot, and stays in the row's name", async () => {
    render(<QueueView />);
    await shown();
    const gate = row(INVOICE, "Gate falhou");
    fireEvent.keyDown(gate, { key: "p" });
    fireEvent.click(screen.getByRole("button", { name: "Pulados (1)" }));
    const all = [...document.querySelectorAll<HTMLElement>("[data-row]")].filter((r) => r.closest("li")?.querySelector("[data-row-actions]"));
    expect(all.length).toBeGreaterThan(5);
    for (const r of all) {
      const time = r.querySelector<HTMLElement>("[data-row-time]");
      if (!time) throw new Error(r.getAttribute("aria-label") ?? "");
      const actions = actionsOf(r);
      // Every state that shows the actions hides the time; `invisible` keeps its width, so the
      // row does not move between rest and hover or focus.
      const shows = [...actions.className.matchAll(/(group-[\w-]+\/row):opacity-100/g)].map((m) => m[1]);
      expect(shows.sort()).toEqual(["group-focus-within/row", "group-hover/row"]);
      for (const on of shows) expect(time.className.split(/\s+/)).toContain(`${on}:invisible`);
      expect(time.className).not.toMatch(/:hidden\b/);
      // The full time is still said with the row.
      expect(time.textContent).toMatch(/^há \d+ (min|horas?|dias?)$|^agora$/);
      expect(r.getAttribute("aria-label")?.endsWith(`, ${time.textContent}`)).toBe(true);
    }
  });

  it("its slot reaches as far into the row as the actions, so they never cover the reason", async () => {
    render(<QueueView />);
    await shown();
    const r = row(BACKUP, "Mudou desde o visto");
    const actions = actionsOf(r);
    const buttons = within(actions).getAllByRole("button");
    const reach =
      spacing(actions.className, "right") + buttons.reduce((w, b) => w + spacing(b.className, "size"), 0) + spacing(actions.className, "gap") * (buttons.length - 1) + 2 * spacing(actions.className, "p", 0);
    const time = r.querySelector<HTMLElement>("[data-row-time]") as HTMLElement;
    const slot = Number(/min-w-\[(\d+(?:\.\d+)?)rem\]/.exec(time.className)?.[1]);
    // The row's arrow stays at the end of the row, outside the actions (FIL-01).
    const arrow = r.querySelector("[data-row-arrow]") as SVGElement;
    const end = spacing(r.className, "px") + spacing(arrow.getAttribute("class") ?? "", "size");
    expect(spacing(actions.className, "right")).toBeGreaterThanOrEqual(end);
    expect(end + spacing(r.className, "gap") + slot).toBeGreaterThanOrEqual(reach);
    expect(actions.className).toMatch(/(?:^|\s)absolute(?:\s|$)/);
    // No taller than the first line: `top-1` and the buttons, with no padding over the path below.
    expect(actions.className).toMatch(/(?:^|\s)top-1(?:\s|$)/);
    expect(spacing(actions.className, "p", 0) + spacing(actions.className, "py", 0)).toBe(0);
  });
});

describe("?demo= states", () => {
  afterEach(() => setQueueSource(null));

  it("queueactions focuses a changed row; queuenoseen explains the gate", async () => {
    render(<QueueView />);
    await shown();
    startQueueActionsDemo("queueactions");
    await waitFor(() => expect(document.activeElement).toBe(row(BACKUP, "Mudou desde o visto")));
    startQueueActionsDemo("queuenoseen");
    await waitFor(() => expect(document.activeElement).toBe(row(INVOICE, "Gate falhou")));
    expect(live().textContent).toContain("Sai quando um gate passar.");
  });

  it("queueskipped opens “Pulados (2)”; queueannounce says what was marked as seen", async () => {
    render(<QueueView />);
    await shown();
    startQueueActionsDemo("queueskipped");
    await waitFor(() => expect(screen.getByRole("button", { name: "Pulados (2)" }).getAttribute("aria-expanded")).toBe("true"));
    useQueueActions.getState().reset();
    startQueueActionsDemo("queueannounce");
    await waitFor(() => expect(live().textContent).toContain(`Marcada como vista: spec.md em ${BACKUP}.`));
    expect(() => row(BACKUP, "Mudou desde o visto")).toThrow();
  });

  it("queuehover shows the first row as under the pointer: every :hover rule also matches it and its ancestors", async () => {
    const style = document.createElement("style");
    style.textContent = ".a:hover { color: red } .hover\\:b:hover { color: red } @media (hover: hover) { .c:is(:where(.group\\/row):hover *) { opacity: 1 } } .d { color: red }";
    document.head.append(style);
    try {
      render(<QueueView />);
      await shown();
      startQueueActionsDemo("queuehover");
      const first = document.querySelector<HTMLElement>("[data-row]") as HTMLElement;
      await waitFor(() => expect(first.hasAttribute("data-demo-hover")).toBe(true));
      expect(first.closest("li")?.hasAttribute("data-demo-hover")).toBe(true);
      expect(document.querySelectorAll("[data-row][data-demo-hover]")).toHaveLength(1);
      const rules = [...(style.sheet as CSSStyleSheet).cssRules];
      const text = rules.map((r) => r.cssText).join(" ");
      expect(text).toContain(".a:is(:hover, [data-demo-hover])");
      expect(text).toContain(".hover\\:b:is(:hover, [data-demo-hover])");
      expect(text).toContain(":where(.group\\/row):is(:hover, [data-demo-hover]) *");
      expect(text).toContain("(hover: hover)");
      expect(pretendHover(first)).toBe(0);
    } finally {
      style.remove();
    }
  });
});
