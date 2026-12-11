// @vitest-environment jsdom
import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { setLocale } from "../../lib/i18n";
import type { WatchStatus } from "../../lib/ipc";
import { useWorkspace } from "./store";
import { WorkspaceStatus } from "./WorkspaceStatus";

const healthy: WatchStatus = { repos: 3, native: 6, polled: 0, pollIntervalMs: 3000, fallbacks: [], error: null };

afterEach(() => {
  cleanup();
  setLocale("pt-BR");
  useWorkspace.setState({ watch: null, storage: null });
});

describe("status bar (WAT-03)", () => {
  it("shows why a scan failed, then drops it when the next round succeeds", () => {
    useWorkspace.setState({
      watch: { ...healthy, error: { code: "scan_failed", message: "sqlite: disk I/O error" } },
    });
    render(<WorkspaceStatus />);
    const reason = screen.getByRole("status");
    expect(reason.textContent).toBe("Falha na varredura: sqlite: disk I/O error");
    expect(reason.parentElement?.getAttribute("title")).toBe("Falha na varredura: sqlite: disk I/O error");
    expect(screen.getByText(/Observando 3 repositórios/)).toBeTruthy();

    act(() => useWorkspace.setState({ watch: healthy }));
    expect(screen.queryByRole("status")).toBeNull();
    expect(screen.getByText("Observando 3 repositórios").getAttribute("title")).toBeNull();
  });

  it("says the index is busy in the UI language, never SQLite's text (T30)", () => {
    useWorkspace.setState({
      watch: { ...healthy, error: { code: "index_busy", message: "index busy: database is locked" } },
    });
    const { unmount } = render(<WorkspaceStatus />);
    const full = "Índice ocupado por outra operação; nova tentativa automática em instantes";
    const reason = screen.getByRole("status");
    expect(reason.getAttribute("title")).toBe(full);
    expect(reason.parentElement?.getAttribute("title")).not.toContain("database is locked");
    // Iris, round T30: at 640 px CSS the whole sentence was cut. Narrow widths show a short
    // form, hidden from assistive technology; the live region keeps the whole reason.
    const [whole, short] = [...reason.children] as HTMLElement[];
    expect(whole?.textContent).toBe(full);
    expect(whole?.className).toContain("@max-[800px]:sr-only");
    expect(short?.textContent).toBe("Índice ocupado; tentando de novo");
    expect(short?.getAttribute("aria-hidden")).toBe("true");
    expect(short?.className).toContain("@max-[800px]:inline");
    unmount();

    setLocale("en");
    render(<WorkspaceStatus />);
    expect(screen.getByRole("status").getAttribute("title")).toBe("Index busy with another operation; retrying automatically shortly");
  });

  it("names a watcher that did not start and a scan that stopped, in the UI language", () => {
    setLocale("en");
    useWorkspace.setState({
      watch: {
        repos: 0,
        native: 0,
        polled: 0,
        pollIntervalMs: 0,
        fallbacks: [{ path: "", code: "watch_start", message: "inotify limit reached" }],
        error: { code: "watch_start", message: "inotify limit reached" },
      },
    });
    const { unmount } = render(<WorkspaceStatus />);
    expect(screen.getByRole("status").textContent).toBe("Watcher did not start: inotify limit reached");
    expect(screen.getByText(/Watcher off/)).toBeTruthy();
    unmount();

    useWorkspace.setState({ watch: { ...healthy, error: { code: "scan_panicked", message: "the scan stopped unexpectedly" } } });
    render(<WorkspaceStatus />);
    expect(screen.getByRole("status").textContent).toBe("The scan stopped unexpectedly");
  });

  it("warns when the local state could not be written, without its text, until a write succeeds (USR-08)", () => {
    useWorkspace.setState({
      watch: healthy,
      storage: { code: "user_state_full", message: "local state: cannot write seen.sqlite for acme/a/spec.md: disk full" },
    });
    render(<WorkspaceStatus />);
    const warning = screen.getByRole("status");
    expect(warning.textContent).toBe("Estado local não gravado: disco cheio");
    expect(warning.getAttribute("title")).toBe("local state: cannot write seen.sqlite for acme/a/spec.md: disk full");
    act(() => useWorkspace.setState({ storage: { code: "user_state_denied", message: "x" } }));
    expect(screen.getByRole("status").textContent).toBe("Estado local não gravado: sem permissão");
    act(() => useWorkspace.setState({ storage: null }));
    expect(screen.queryByRole("status")).toBeNull();
  });
});
