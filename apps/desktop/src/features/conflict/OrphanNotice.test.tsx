// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const NAME = ".spec.md.quire-77-3.tmp";
const APART = ".removing.quire-5-8.tmp";
const removeOrphanTemp = vi.fn(async () => null);
const orphanTemps = vi.fn();
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => e,
  commands: {
    orphanTemps: () => orphanTemps(),
    removeOrphanTemp: (...a: unknown[]) => removeOrphanTemp(...(a as [])),
  },
}));
const { OrphanNotice } = await import("./OrphanNotice");
afterEach(cleanup);
beforeEach(() => {
  orphanTemps.mockReset().mockResolvedValue([{ name: NAME, token: "7:9" }]);
  removeOrphanTemp.mockReset().mockResolvedValue(null);
});

describe("orphan temporary files (SAV-10)", () => {
  it("are listed with the git warning and removed only on a click", async () => {
    render(<OrphanNotice instanceId={4} version={1} />);
    expect(await screen.findByText(".spec.md.quire-77-3.tmp")).toBeTruthy();
    expect(screen.getByText(/git add -A/)).toBeTruthy();
    expect(removeOrphanTemp).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Remover .spec.md.quire-77-3.tmp" }));
    await waitFor(() => expect(removeOrphanTemp).toHaveBeenCalledWith(4, NAME, "7:9"));
    await waitFor(() => expect(screen.queryByText(".spec.md.quire-77-3.tmp")).toBeNull());
  });

  it("say why when the folder is refused, and forget it when the folder is back (ESC-02, ESC-03)", async () => {
    orphanTemps.mockRejectedValueOnce({ code: "folder_outside", message: "x" });
    const { rerender } = render(<OrphanNotice instanceId={4} version={1} />);
    expect(await screen.findByText(/a pasta aponta para fora da worktree/)).toBeTruthy();
    expect(screen.queryByRole("button")).toBeNull();
    orphanTemps.mockResolvedValueOnce([]);
    rerender(<OrphanNotice instanceId={4} version={2} />);
    await waitFor(() => expect(screen.queryByText(/a pasta aponta/)).toBeNull());
  });

  it("a refused removal says why and lists the folder again (ESC-02)", async () => {
    removeOrphanTemp.mockRejectedValueOnce({ code: "write_replaced", message: "x" });
    render(<OrphanNotice instanceId={4} version={1} />);
    fireEvent.click(await screen.findByRole("button", { name: `Remover ${NAME}` }));
    await waitFor(() => expect(orphanTemps).toHaveBeenCalledTimes(2));
    expect(screen.getByText(/mudou depois de listado/)).toBeTruthy();
    expect(screen.getByText(NAME)).toBeTruthy();
  });

  it("what an interrupted removal set apart has no Remove button, and the notice says what to do (ESC-02)", async () => {
    orphanTemps.mockResolvedValue([{ name: APART, token: null }]);
    render(<OrphanNotice instanceId={4} version={1} />);
    expect(await screen.findByText(APART)).toBeTruthy();
    expect(screen.queryByRole("button")).toBeNull();
    const text = screen.getByText(/remoção interrompida/).textContent ?? "";
    expect(text).toMatch(/pode ser seu/);
    expect(text).toMatch(/abra a pasta da spec/i);
    expect(text).toMatch(/renomeie ou apague/);
    expect(screen.queryByText(/salvamento interrompido/)).toBeNull();
  });

  it("lists both kinds apart, each with its own text (ESC-02)", async () => {
    orphanTemps.mockResolvedValue([
      { name: APART, token: null },
      { name: NAME, token: "7:9" },
    ]);
    render(<OrphanNotice instanceId={4} version={1} />);
    expect(await screen.findByText(/Sobrou 1 arquivo temporário de um salvamento interrompido/)).toBeTruthy();
    expect(screen.getByText(/1 arquivo ou pasta ficou/)).toBeTruthy();
    expect(screen.getAllByRole("button").map((b) => b.textContent)).toEqual([`Remover ${NAME}`]);
    fireEvent.click(screen.getByRole("button"));
    await waitFor(() => expect(screen.queryByText(NAME)).toBeNull());
    expect(removeOrphanTemp).toHaveBeenCalledWith(4, NAME, "7:9");
    expect(screen.getByText(APART)).toBeTruthy();
    expect(screen.queryByText(/salvamento interrompido/)).toBeNull();
  });

  it("a removal that left another name says so beside the item it left (ESC-02)", async () => {
    removeOrphanTemp.mockRejectedValueOnce({ code: "write_left", message: "x" });
    render(<OrphanNotice instanceId={4} version={1} />);
    const button = await screen.findByRole("button", { name: `Remover ${NAME}` });
    orphanTemps.mockResolvedValue([{ name: APART, token: null }]);
    fireEvent.click(button);
    expect(await screen.findByText(APART)).toBeTruthy();
    expect(screen.getByText(/nada foi apagado, mas um item da pasta ficou com outro nome/)).toBeTruthy();
    expect(screen.queryByRole("button")).toBeNull();
  });
});
