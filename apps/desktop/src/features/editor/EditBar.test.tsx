// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../../lib/ipc", () => ({ asCmdError: (e: unknown) => e, commands: {} }));
const { EditBar } = await import("./EditBar");
const { useEditor } = await import("./store");
const { useUnsaved } = await import("../unsaved/store");
const { tipOf } = await import("../../ui/tooltip.testing");

const buffer = { instanceId: 1, name: "spec.md", savedText: "", base: "1-a", format: { bom: false, eol: "lf" as const, mixed: false, finalNewline: true }, readOnly: false, locked: null };

beforeEach(() => useEditor.setState({ mode: "read", buffer, dirty: false, saving: false, error: null, confirmingMixed: false }));
afterEach(cleanup);

describe("edit bar (EDT-01, EDT-08)", () => {
  it("offers Ler, Editar and Dividir with Ler selected", () => {
    render(<EditBar />);
    const group = screen.getByRole("radiogroup", { name: "Modo do arquivo" });
    expect(within(group).getByRole("radio", { name: "Ler" }).getAttribute("aria-checked")).toBe("true");
    expect((within(group).getByRole("radio", { name: "Editar" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("disables Editar and Dividir with the reason when locked", () => {
    useEditor.setState({ buffer: { ...buffer, locked: { code: "write_unreliable_fs", message: "9p" } } });
    render(<EditBar />);
    const group = screen.getByRole("radiogroup", { name: "Modo do arquivo" });
    expect((within(group).getByRole("radio", { name: "Editar" }) as HTMLButtonElement).disabled).toBe(true);
    expect((within(group).getByRole("radio", { name: "Dividir" }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText(/Edição indisponível: escrita desativada neste sistema de arquivos/)).toBeTruthy();
  });

  it("shows the unsaved state and an enabled Save only while dirty", () => {
    useEditor.setState({ mode: "edit", dirty: false });
    const { rerender } = render(<EditBar />);
    expect((screen.getByRole("button", { name: "Salvar" }) as HTMLButtonElement).disabled).toBe(true);
    useEditor.setState({ dirty: true });
    rerender(<EditBar />);
    expect(screen.getByText("Alterações não salvas")).toBeTruthy();
    expect((screen.getByRole("button", { name: "Salvar" }) as HTMLButtonElement).disabled).toBe(false);
    // The shortcut is the app tooltip of a wrapper, so a disabled Save still shows it.
    const save = screen.getByRole("button", { name: "Salvar" });
    expect(save.hasAttribute("title")).toBe(false);
    expect(tipOf(save.parentElement as HTMLElement)).toBe("Salvar (Ctrl+S)");
  });

  it("is a radio group with one tab stop and arrows (KBD-01)", async () => {
    render(<EditBar />);
    const group = screen.getByRole("radiogroup", { name: "Modo do arquivo" });
    const radios = within(group).getAllByRole("radio");
    expect(radios.map((r) => r.tabIndex)).toEqual([0, -1, -1]);
    const ler = within(group).getByRole("radio", { name: "Ler" });
    ler.focus();
    await act(async () => void fireEvent.keyDown(ler, { key: "ArrowRight" }));
    expect(useEditor.getState().mode).toBe("edit");
    expect(document.activeElement).toBe(within(group).getByRole("radio", { name: "Editar" }));
  });

  it("cancelling the unsaved dialog keeps the mode and puts the focus back (KBD-03)", async () => {
    useUnsaved.setState({ pending: null, cancelled: null, busy: false, error: null, needsMixed: false });
    useEditor.setState({ mode: "edit", dirty: true });
    render(<EditBar />);
    const editar = screen.getByRole("radio", { name: "Editar" });
    editar.focus();
    await act(async () => void fireEvent.keyDown(editar, { key: "Home" }));
    expect(useUnsaved.getState().pending).not.toBeNull();
    // The dialog takes the focus while it asks.
    (document.activeElement as HTMLElement).blur();
    await act(async () => void (await useUnsaved.getState().choose("cancel")));
    expect(useEditor.getState().mode).toBe("edit");
    expect(screen.getByRole("radio", { name: "Editar" }).getAttribute("aria-checked")).toBe("true");
    expect(document.activeElement).toBe(screen.getByRole("radio", { name: "Editar" }));
  });
});
