// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SpecDetail } from "../../lib/ipc";
vi.mock("../../lib/ipc", () => ({ asCmdError: (e: unknown) => e, commands: {} }));

const { Tabs } = await import("./Tabs");
const { useEditor } = await import("../editor/store");
const { useUnsaved, confirmLeave } = await import("../unsaved/store");

function detail(over: Partial<SpecDetail> = {}): SpecDetail {
  return {
    project: { id: 1, name: "acme_gateway", displayName: "acme_gateway", preset: "generic", issueUrlBase: null },
    spec: {
      id: 1,
      folder: "acme-170-rate-limit",
      issueKey: "ACME-170",
      instances: [
        {
          id: 9,
          path: "/ext/acme/.specs/features/acme-170-rate-limit",
          repoRoot: "/ext/acme",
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
    tabs: ["spec.md", "design.md", "tasks.md", "summary.md", "validation.md", "gates.jsonl"],
    others: ["notes.md"],
    excluded: [],
    header: [],
    headerFiles: [],
    missingFiles: [],
    statusTone: "active",
    blockers: { kind: "unknown" },
    ...over,
  };
}

/** The tabs as SpecView wires them: switching goes through the unsaved guard. */
function Harness({ initial = "spec.md" }: { initial?: string }) {
  const [tab, setTab] = useState<string | null>(initial);
  return (
    <main>
      <Tabs detail={detail()} counts={{}} tab={tab} onSelect={(next) => confirmLeave(() => setTab(next))} />
      <div role="tabpanel" tabIndex={-1}>
        <button type="button">inside</button>
      </div>
    </main>
  );
}

const tab = (name: RegExp) => screen.getByRole("tab", { name });
const selected = () => screen.getAllByRole("tab").find((t) => t.getAttribute("aria-selected") === "true")?.textContent;
const ctrl = (key: string, code = "") => ({ key, code, ctrlKey: true });

beforeEach(() => {
  useEditor.setState({ dirty: false, buffer: null });
  useUnsaved.setState({ pending: null, cancelled: null, busy: false, error: null, needsMixed: false });
});
afterEach(cleanup);

function dirty() {
  useEditor.setState({
    mode: "edit",
    buffer: { instanceId: 9, name: "spec.md", savedText: "", base: "1-a", format: null, readOnly: false, locked: null },
    dirty: true,
  });
}

describe("spec tabs keyboard (KBD-01)", () => {
  it("has one tab stop and moves with arrows, Home and End, selecting as it goes", async () => {
    render(<Harness />);
    expect(screen.getAllByRole("tab").filter((t) => t.tabIndex === 0)).toEqual([tab(/^spec/)]);
    tab(/^spec/).focus();
    await act(async () => void fireEvent.keyDown(tab(/^spec/), { key: "ArrowRight" }));
    expect(document.activeElement).toBe(tab(/^design/));
    expect(selected()).toBe("design");
    await act(async () => void fireEvent.keyDown(tab(/^design/), { key: "End" }));
    expect(document.activeElement).toBe(screen.getByRole("tab", { name: "Outros arquivos (1)" }));
    expect(selected()).toContain("outros");
    await act(async () => void fireEvent.keyDown(document.activeElement as HTMLElement, { key: "ArrowRight" }));
    expect(selected()).toBe("spec");
    await act(async () => void fireEvent.keyDown(tab(/^spec/), { key: "ArrowLeft" }));
    expect(selected()).toContain("outros");
    await act(async () => void fireEvent.keyDown(document.activeElement as HTMLElement, { key: "Home" }));
    expect(selected()).toBe("spec");
    expect(screen.getAllByRole("tab").filter((t) => t.tabIndex === 0)).toEqual([tab(/^spec/)]);
  });
});

describe("spec tabs shortcuts (KBD-02)", () => {
  it("Ctrl+1…5 picks by position and Ctrl+[ / Ctrl+] step, the focus staying in the panel", async () => {
    render(<Harness />);
    const inside = screen.getByRole("button", { name: "inside" });
    inside.focus();
    await act(async () => void fireEvent.keyDown(inside, ctrl("3", "Digit3")));
    expect(selected()).toBe("tasks");
    expect(document.activeElement).toBe(inside);
    await act(async () => void fireEvent.keyDown(inside, ctrl("]", "BracketRight")));
    expect(selected()).toBe("summary");
    await act(async () => void fireEvent.keyDown(inside, ctrl("[", "BracketLeft")));
    await act(async () => void fireEvent.keyDown(inside, ctrl("[", "BracketLeft")));
    expect(selected()).toBe("design");
    // AltGr+[ (Ctrl+Alt on Windows) types, it does not switch (KBD-04).
    await act(async () => void fireEvent.keyDown(inside, { key: "[", ctrlKey: true, altKey: true }));
    expect(selected()).toBe("design");
  });

  it("moves the focus along when it was on a tab", async () => {
    render(<Harness />);
    tab(/^spec/).focus();
    await act(async () => void fireEvent.keyDown(tab(/^spec/), ctrl("2", "Digit2")));
    expect(document.activeElement).toBe(tab(/^design/));
  });

  it("stays off while a modal dialog is open", async () => {
    render(
      <>
        <Harness />
        <div role="dialog" aria-modal="true" />
      </>,
    );
    await act(async () => void fireEvent.keyDown(document.body, ctrl("2", "Digit2")));
    expect(selected()).toBe("spec");
  });
});

describe("cancelling a switch with unsaved text (KBD-03)", () => {
  it("from the arrows, keeps the selection and puts the focus back on the selected tab", async () => {
    dirty();
    render(<Harness />);
    tab(/^spec/).focus();
    await act(async () => void fireEvent.keyDown(tab(/^spec/), { key: "ArrowRight" }));
    expect(useUnsaved.getState().pending).not.toBeNull();
    // The dialog takes the focus while it asks.
    (document.activeElement as HTMLElement).blur();
    await act(async () => void (await useUnsaved.getState().choose("cancel")));
    expect(selected()).toBe("spec");
    expect(document.activeElement).toBe(tab(/^spec/));
    expect(screen.getAllByRole("tab").filter((t) => t.tabIndex === 0)).toEqual([tab(/^spec/)]);
  });

  it("from a shortcut, puts the focus back where it was", async () => {
    dirty();
    render(<Harness />);
    const inside = screen.getByRole("button", { name: "inside" });
    inside.focus();
    await act(async () => void fireEvent.keyDown(inside, ctrl("4", "Digit4")));
    (document.activeElement as HTMLElement).blur();
    await act(async () => void (await useUnsaved.getState().choose("cancel")));
    expect(selected()).toBe("spec");
    expect(document.activeElement).toBe(inside);
  });

  it("Descartar goes through to the new tab", async () => {
    dirty();
    render(<Harness />);
    tab(/^spec/).focus();
    await act(async () => void fireEvent.keyDown(tab(/^spec/), { key: "ArrowRight" }));
    await act(async () => void (await useUnsaved.getState().choose("discard")));
    expect(selected()).toBe("design");
  });
});
