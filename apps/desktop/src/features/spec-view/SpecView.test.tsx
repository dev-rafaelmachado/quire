// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { FileContent, SpecDetail } from "../../lib/ipc";

const openExternal = vi.fn(async (_url: string) => null);
vi.mock("../../lib/ipc", () => ({ commands: { openExternal: (url: string) => openExternal(url) } }));
vi.mock("../../lib/markdown/highlight", () => ({ highlight: async () => null, canHighlight: () => true }));

const { Tabs, revealOffset } = await import("./Tabs");
const { MetaStrip } = await import("./MetaStrip");
const { tipOf } = await import("../../ui/tooltip.testing");
const { FileView } = await import("./FileView");
const { InstanceBadge } = await import("./InstanceBadge");
const { OTHERS, useSpecView } = await import("./store");
const { OthersBar } = await import("./OthersBar");

function detail(over: Partial<SpecDetail> = {}): SpecDetail {
  return {
    project: { id: 1, name: "acme_gateway", displayName: "acme_gateway", preset: "exban", issueUrlBase: "https://tracker.example/browse/" },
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
    header: [
      { key: "Status", value: "Em andamento · 1 de 2 fases", text: "Em andamento · 1 de 2 fases", url: null, line: 3 },
      { key: "Idioma", value: "pt-BR", text: "pt-BR", url: null, line: 4 },
    ],
    headerFiles: ["spec.md", "summary.md"],
    missingFiles: [],
    statusTone: "active",
    blockers: { kind: "unknown" },
    ...over,
  };
}

const file = (over: Partial<FileContent>): FileContent => ({ name: "x", kind: "text", size: 10, text: "", large: false, fingerprint: "", ...over });

afterEach(cleanup);

describe("spec view", () => {
  it("shows only the tabs of files that exist, with the task count (VIW-01)", () => {
    const onSelect = vi.fn();
    render(<Tabs detail={detail()} counts={{}} tab="spec.md" onSelect={onSelect} />);
    const tabs = screen.getAllByRole("tab").map((t) => t.textContent);
    expect(tabs).toEqual(["spec", "design", "tasks2/3"]);
    fireEvent.click(screen.getByRole("tab", { name: /design/ }));
    expect(onSelect).toHaveBeenCalledWith("design.md");
  });

  it("adds an 'outros' tab with the count when there are other files", () => {
    const onSelect = vi.fn();
    render(<Tabs detail={detail({ others: ["notes.md", "payload.json"] })} counts={{ gates: 5 }} tab={null} onSelect={onSelect} />);
    fireEvent.click(screen.getByRole("tab", { name: "Outros arquivos (2)" }));
    expect(onSelect).toHaveBeenCalledWith(OTHERS);
  });

  it("counts links out of the worktree and broken links under 'outros' (C4a)", () => {
    const excluded = [
      { name: "design.md", reason: "outside" as const },
      { name: "tasks.md", reason: "broken" as const },
    ];
    render(<Tabs detail={detail({ others: ["notes.md"], excluded })} counts={{}} tab={null} onSelect={() => undefined} />);
    expect(screen.getByRole("tab", { name: "Outros arquivos (3)" })).toBeTruthy();
  });

  it("lists excluded entries with their state, never as files to open (C4a, SCP-02, SCP-03)", () => {
    const show = vi.fn(async () => undefined);
    useSpecView.setState({
      detail: detail({
        others: ["notes.md"],
        excluded: [
          { name: "design.md", reason: "outside" },
          { name: "tasks.md", reason: "broken" },
        ],
      }),
      file: "notes.md",
      show,
    });
    render(<OthersBar />);
    const bar = screen.getByRole("group", { name: "Arquivos fora do conjunto do preset" });
    expect(within(bar).getAllByRole("button").map((b) => b.textContent)).toEqual(["notes.md"]);
    const outside = within(bar).getByText("fora da worktree").parentElement!;
    expect(outside.textContent).toBe("design.mdfora da worktree");
    expect(outside.getAttribute("title")).toContain("fora da worktree");
    expect(within(bar).getByText("link quebrado").parentElement!.textContent).toBe("tasks.mdlink quebrado");
    fireEvent.click(within(bar).getByText("design.md"));
    expect(show).not.toHaveBeenCalled();
  });

  it("renders header chips and opens the issue from the tracker base (VIW-07)", () => {
    render(<MetaStrip detail={detail()} />);
    expect(screen.getByText("Em andamento")).toBeTruthy();
    expect(screen.getByText("1 de 2 fases")).toBeTruthy();
    expect(screen.getByText("Idioma: pt-BR")).toBeTruthy();
    fireEvent.click(screen.getByRole("link", { name: "Abrir ACME-170 no navegador" }));
    expect(openExternal).toHaveBeenCalledWith("https://tracker.example/browse/ACME-170");
  });

  it("caps long tab names and brings the selected tab into view (RL-07)", () => {
    const name = "anexo-com-um-nome-muito-comprido-de-verdade-2026.pdf";
    render(<Tabs detail={detail({ tabs: ["spec.md", name] })} counts={{}} tab={name} onSelect={() => undefined} />);
    const tab = screen.getByRole("tab", { name: /anexo-com-um-nome/ });
    expect(tab.className).toContain("max-w-[180px]");
    expect(tab.getAttribute("title")).toBe("anexo-com-um-nome-muito-comprido-de-verdade-2026");
    expect(tab.querySelector(".truncate")).not.toBeNull();
    // Off to the right: the strip scrolls so the tab and the fade margin fit; in view: unchanged.
    expect(revealOffset(0, 300, 500, 100)).toBe(332);
    expect(revealOffset(400, 300, 100, 80)).toBe(68);
    expect(revealOffset(100, 300, 200, 80)).toBe(100);
  });

  it("renders marks in header chips and keeps the actions in one group (RL-04, RL-05)", () => {
    const d = detail({
      header: [
        { key: "Status", value: "", text: "**Design:** aprovado · fase 2", url: null, line: 3 },
        { key: "Repositório", value: "", text: "`quire`", url: null, line: 4 },
      ],
    });
    render(<MetaStrip detail={d} />);
    const strip = screen.getByRole("group", { name: "Metadados da spec" });
    expect(strip.textContent).not.toContain("**");
    expect(within(strip).getByText("Design:").tagName).toBe("STRONG");
    expect(within(strip).getByText("quire").tagName).toBe("CODE");
    const exportButton = within(strip).getByRole("button", { name: /export/i });
    expect(exportButton.parentElement?.className).toContain("ml-auto");
  });

  it("takes the status tone from the core, never from its own reading of the text (STA-16)", () => {
    // The text says "Concluído", the core says "stopped": the chip follows the core.
    const header = [{ key: "Status", value: "", text: "Concluído · fase 2", url: null, line: 3 }];
    const { rerender } = render(<MetaStrip detail={detail({ header, statusTone: "stopped" })} />);
    const chip = screen.getByText("Concluído").closest("span.inline-flex");
    expect(chip?.className).toContain("bg-warn-bg");
    expect(screen.getByText("Status (parado):", { exact: false })).toBeTruthy();
    expect(screen.getByText("fase 2").closest("span.inline-flex")?.className).toContain("bg-raise");
    rerender(<MetaStrip detail={detail({ header: [{ ...header[0]!, text: "rascunho" }], statusTone: "unrecognized" })} />);
    // Visible, not only for screen readers.
    expect(screen.getAllByText(/não reconhecido/).some((e) => e.className.includes("text-faint"))).toBe(true);
    const unknown = screen.getByText("rascunho").closest("span.inline-flex");
    expect(unknown?.className).toContain("bg-raise");
    // An icon too, like every other status tone (review of T2).
    expect(unknown?.querySelector("svg")).toBeTruthy();
  });

  it("wraps the actions inside the strip and ends a long one in an ellipsis, never cut (RL-05)", () => {
    render(<MetaStrip detail={detail()} />);
    const strip = screen.getByRole("group", { name: "Metadados da spec" });
    const cited = within(strip).getByRole("button", { name: "Specs que citam ACME-170" });
    const group = cited.parentElement as HTMLElement;
    // The group is capped at the strip's width and wraps; a flex-none group ran past the edge.
    expect(group.className).toContain("max-w-full");
    expect(group.className).toContain("flex-wrap");
    expect(group.className).not.toContain("flex-none");
    // Each action can shrink to an ellipsis and keeps its full name in the tooltip.
    for (const button of within(group).getAllByRole("button")) {
      expect(button.className).toContain("min-w-0");
      expect(tipOf(button)).toBeTruthy();
      expect(button.className.includes("truncate") || button.querySelector(".truncate") !== null).toBe(true);
    }
    expect(tipOf(cited)).toBe("Specs que citam ACME-170");
  });

  it("shows a notice for binaries and a warning for large files (VIW-08)", () => {
    const { rerender } = render(<FileView content={file({ name: "img.png", kind: "binary", text: null })} doc={null} collapsed={new Set()} onToggle={() => {}} />);
    expect(screen.getByText(/img\.png é binário/)).toBeTruthy();
    rerender(<FileView content={file({ kind: "json", text: "{}", size: 3 * 1024 * 1024, large: true })} doc={null} collapsed={new Set()} onToggle={() => {}} />);
    expect(screen.getByRole("status").textContent).toContain("3,0 MB");
  });

  it("shows branch and worktree of the displayed instance (DUP-06)", () => {
    useSpecView.setState({ detail: detail() });
    render(<InstanceBadge />);
    expect(screen.getByText("feat/acme-170-rate-limit")).toBeTruthy();
    expect(screen.getByText("acme-170/acme_gateway")).toBeTruthy();
  });
});
