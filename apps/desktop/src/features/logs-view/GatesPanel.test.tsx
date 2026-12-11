// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { GateRun, GatesView } from "../../lib/ipc";
import { GatesPanel } from "./GatesPanel";
import { LessonCards, LessonsPanel } from "./Lessons";
import { LogsError, LogsSkeleton } from "./LogsError";
import { useLogs } from "./store";

const run = (over: Partial<GateRun>): GateRun => ({
  ts: "2026-01-04T10:00:00Z",
  repo: "acme_billing",
  level: "fase",
  cmd: "cargo test",
  cwd: "/home/dev/acme/.worktrees/bill-31/acme_billing",
  head: "9f8e7d6c5b4a",
  exit: 0,
  status: "pass",
  duration_s: 12.3,
  tail: [],
  outcome: "passed",
  ...over,
});

const gates: GatesView = {
  runs: [
    run({ ts: "2026-01-04T15:00:00Z", level: "final", cmd: "cargo test --release", duration_s: 48 }),
    run({ ts: "2026-01-04T12:00:00Z", status: "fail", outcome: "failed", exit: 101, head: "7d6c5b4a3f2e", tail: ["test export_large ... FAILED", "thread panicked at src/invoice.rs:3"] }),
    run({}),
    run({ ts: "2026-01-04T09:00:00Z", status: "skipped", exit: null, outcome: "unknown" }),
  ],
  missing: false,
  counts: { runs: 4, passed: 2, failed: 1, unknown: 1 },
  skipped: 2,
  skippedLines: [2, 5],
};

beforeEach(() => useLogs.setState({ gates, level: "all", status: "all", open: new Set([1]) }));
afterEach(cleanup);

describe("gates view", () => {
  it("shows counts, rows newest first and the skipped-lines notice (LOG-01, LOG-04)", () => {
    render(<GatesPanel gates={gates} />);
    expect(screen.getByText("4 execuções · 2 aprovados · 1 falho · 1 desconhecido")).toBeTruthy();
    expect(screen.getByRole("status").textContent).toBe("2 linhas ignoradas em gates.jsonl (linhas 2, 5).");
    const commands = screen.getAllByRole("row").slice(1).map((r) => r.querySelector("td:last-child")?.textContent);
    expect(commands[0]).toBe("cargo test --release");
  });

  it("shows tail, exit code and directory of a failed run (LOG-02)", () => {
    render(<GatesPanel gates={gates} />);
    expect(screen.getByText(/test export_large \.\.\. FAILED/)).toBeTruthy();
    expect(screen.getByText("exit 101 · cwd …/.worktrees/bill-31/acme_billing")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Esconder saída/ }));
    expect(screen.queryByText(/FAILED/)).toBeNull();
  });

  it("combines level and status filters", () => {
    render(<GatesPanel gates={gates} />);
    fireEvent.click(screen.getByRole("radio", { name: "final" }));
    expect(screen.getAllByRole("row")).toHaveLength(2);
    fireEvent.click(screen.getByRole("radio", { name: "falho" }));
    expect(screen.getByText("Nenhuma execução com esses filtros.")).toBeTruthy();
  });

  it("shows the outcome from the core with icon and text, unknown included (GAT-01, GAT-03)", () => {
    render(<GatesPanel gates={gates} />);
    fireEvent.click(screen.getByRole("radio", { name: "desconhecido" }));
    const rows = screen.getAllByRole("row").slice(1);
    expect(rows).toHaveLength(1);
    expect(rows[0]?.textContent).toContain("desconhecido");
    expect(rows[0]?.querySelector("svg")).toBeTruthy();
    // A `pass` status with a non-zero exit is failed because the core says so, not the status.
    cleanup();
    const odd = { ...gates, runs: [run({ status: "pass", exit: 1, outcome: "failed" })] };
    useLogs.setState({ gates: odd, status: "failed" });
    render(<GatesPanel gates={odd} />);
    expect(screen.getAllByRole("row")).toHaveLength(2);
  });

  it("tells a missing gates.jsonl from an empty one (GAT-05)", () => {
    render(<GatesPanel gates={{ ...gates, runs: [], missing: true, counts: { runs: 0, passed: 0, failed: 0, unknown: 0 }, skipped: 0, skippedLines: [] }} />);
    expect(screen.getByText("Nenhum gate registrado.")).toBeTruthy();
    cleanup();
    render(<GatesPanel gates={{ ...gates, runs: [], counts: { runs: 0, passed: 0, failed: 0, unknown: 0 }, skipped: 0, skippedLines: [] }} />);
    expect(screen.getByText("Nenhuma execução encontrada.")).toBeTruthy();
  });

  it("says gates are unreadable, with the reason (GAT-05)", () => {
    render(<LogsError file="gates.jsonl" error={{ code: "io", message: "permission denied" }} />);
    expect(screen.getByRole("alert").textContent).toMatch(/^Gates ilegíveis: /);
    expect(screen.queryByText("Nenhum gate registrado.")).toBeNull();
  });

  it("an unreadable file says what still works and offers to read it again, in --warn (TSK-06)", () => {
    const retry = vi.fn();
    render(<LogsError file="gates.jsonl" error={{ code: "io", message: "permission denied" }} onRetry={retry} />);
    const alert = screen.getByRole("alert");
    expect(alert.textContent).toContain("O resto da spec continua aberto");
    expect(alert.className).toContain("text-warn");
    expect(alert.className).not.toContain("text-err");
    expect(alert.querySelector("svg")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(retry).toHaveBeenCalledOnce();
  });

  it("the gates on their way show a skeleton, not the raw file (TSK-06)", () => {
    render(<LogsSkeleton file="gates.jsonl" />);
    expect(screen.getByText("Carregando gates.jsonl…")).toBeTruthy();
    expect(document.querySelector("[aria-busy='true']")).toBeTruthy();
  });
});

describe("failed run rows (TSK-03)", () => {
  /** The row of the failed run (index 1 in `gates`). */
  const failedRow = () => document.querySelector("tr[data-run='1']") as HTMLElement;

  it("the whole row opens and closes the output, not only the arrow", () => {
    useLogs.setState({ open: new Set() });
    render(<GatesPanel gates={gates} />);
    expect(screen.queryByText(/FAILED/)).toBeNull();
    // A click on the duration cell, far from the arrow.
    fireEvent.click(failedRow().querySelectorAll("td")[4]!);
    expect(screen.getByText(/test export_large \.\.\. FAILED/)).toBeTruthy();
    expect(screen.getByRole("button", { name: /Esconder saída/ }).getAttribute("aria-expanded")).toBe("true");
    fireEvent.click(failedRow().querySelectorAll("td")[5]!);
    expect(screen.queryByText(/FAILED/)).toBeNull();
    expect(failedRow().className).toContain("cursor-pointer");
  });

  it("by keyboard: the toggle is a real button, the first stop of the row, with aria-expanded", () => {
    useLogs.setState({ open: new Set() });
    render(<GatesPanel gates={gates} />);
    const toggle = within(failedRow()).getByRole("button", { name: /Mostrar saída/ });
    expect(toggle.tagName).toBe("BUTTON");
    expect(failedRow().querySelector("button")).toBe(toggle);
    toggle.focus();
    expect(document.activeElement).toBe(toggle);
    // Enter and Space on a native button are a click.
    fireEvent.click(toggle);
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByText(/test export_large \.\.\. FAILED/)).toBeTruthy();
  });

  it("a click meant for the commit, or ending a text selection, does not toggle; passed rows never do", () => {
    useLogs.setState({ open: new Set() });
    render(<GatesPanel gates={gates} />);
    fireEvent.click(within(failedRow()).getByRole("button", { name: /7d6c5b4/ }));
    expect(useLogs.getState().open.has(1)).toBe(false);
    const selection = vi.spyOn(window, "getSelection").mockReturnValue({ toString: () => "cargo test" } as Selection);
    fireEvent.click(failedRow().querySelectorAll("td")[5]!);
    expect(useLogs.getState().open.has(1)).toBe(false);
    selection.mockRestore();
    const passed = document.querySelector("tr[data-run='0']") as HTMLElement;
    fireEvent.click(passed.querySelectorAll("td")[4]!);
    expect(useLogs.getState().open.size).toBe(0);
    expect(passed.className).not.toContain("cursor-pointer");
  });
});

describe("failed run arrow alignment (RL-14)", () => {
  it("sits in the same slot of the 'when' cell in every row, never outside it", () => {
    useLogs.setState({ open: new Set() });
    render(<GatesPanel gates={gates} />);
    const cells = [...document.querySelectorAll<HTMLElement>("td[data-when]")];
    expect(cells).toHaveLength(4);
    const header = screen.getAllByRole("columnheader")[0]!;
    // Same padding and the same slot before the date in the header and in every row, failed or not,
    // so the dates line up at any zoom: no negative margin pulling the arrow out of the cell.
    for (const el of [header, ...cells]) {
      expect(el.className).toContain("pl-1");
      const slot = el.querySelector("button > span:first-child, span > span:first-child");
      expect(slot?.className).toContain("w-5");
      expect(slot?.className).toContain("h-6");
      expect(slot?.className).toContain("flex-none");
    }
    expect(document.querySelector("[class*='-ml-']")).toBeNull();
    // The failed row's button holds the arrow and the date: at least 24 px high, wider than that.
    const toggle = within(document.querySelector("tr[data-run='1']") as HTMLElement).getByRole("button", { name: /Mostrar saída/ });
    expect(toggle.className).toContain("min-h-6");
    expect(toggle.querySelector("[data-arrow] svg")).toBeTruthy();
    expect(toggle.textContent).toBe(cells[1]!.textContent);
  });

  it("breaks a long log line inside the column instead of widening the table (960 px)", () => {
    const long = { ...gates, runs: [run({ outcome: "failed", status: "fail", exit: 1, tail: ["/home/dev/" + "a".repeat(300) + "/src/main.rs"] })] };
    useLogs.setState({ gates: long, open: new Set([0]) });
    render(<GatesPanel gates={long} />);
    const pre = document.querySelector("pre")!;
    expect(pre.className).toContain("whitespace-pre-wrap");
    expect(pre.className).toContain("[overflow-wrap:anywhere]");
    expect(pre.parentElement?.className).toContain("[overflow-wrap:anywhere]");
    // The command cell truncates rather than pushing the table wider.
    expect(document.querySelector("tr[data-run='0'] td:last-child")?.className).toMatch(/max-w-0.*truncate/);
  });
});

describe("lessons", () => {
  it("lists signal, scope, text and source (LOG-03, LOG-04)", () => {
    const lessons = [{ ts: null, feature: "f", signal: "gate_fail", source: "src/a.rs:12", text: "TTL acima do prazo.", scope: "integration/cache" }];
    render(<LessonCards lessons={lessons} />);
    expect(screen.getByLabelText("Sinal gate_fail")).toBeTruthy();
    expect(screen.getByText("integration/cache")).toBeTruthy();
    expect(screen.getByText("TTL acima do prazo.")).toBeTruthy();
    expect(screen.getByText("src/a.rs:12")).toBeTruthy();
    cleanup();
    render(<LessonsPanel lessons={{ lessons, skipped: 1, skippedLines: [3] }} />);
    expect(screen.getByRole("status").textContent).toBe("1 linha ignorada em lessons.jsonl (linha 3).");
  });
});
