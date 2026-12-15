// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const NAME = ".spec.md.quire-77-3.tmp";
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
});
