// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { setLocale } from "../../lib/i18n";
import type { ConfigView, ProjectSummary, WatchStatus } from "../../lib/ipc";
import { tipOf } from "../../ui/tooltip.testing";
import { useWorkspace } from "./store";
import { WorkspaceStatus } from "./WorkspaceStatus";

const healthy: WatchStatus = { repos: 3, native: 6, polled: 0, pollIntervalMs: 3000, fallbacks: [], refused: [], error: null };
/** What the backend gives when config.toml could not be read: the defaults and the reason. */
const UNREAD: ConfigView = { path: "/home/dev/.config/quire/config.toml", error: { code: "config_parse", message: "config.toml line 2, column 1: x" }, scanPaths: [], pollIntervalMs: 3000, projects: [], presets: [], theme: null, language: null, scanPathStatus: [], editable: false, rememberSeen: true, onOpen: "home", recents: 8 };

afterEach(() => {
  cleanup();
  setLocale("pt-BR");
  useWorkspace.setState({ watch: null, storage: null, projects: [], config: null });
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
    expect(screen.getByRole("button", { name: "Watcher ativo" })).toBeTruthy();

    act(() => useWorkspace.setState({ watch: healthy }));
    expect(screen.queryByRole("status")).toBeNull();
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
        refused: [],
        error: { code: "watch_start", message: "inotify limit reached" },
      },
    });
    const { unmount } = render(<WorkspaceStatus />);
    expect(screen.getByRole("status").textContent).toBe("Watcher did not start: inotify limit reached");
    expect(screen.getByRole("button", { name: "Watcher off" })).toBeTruthy();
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
    expect(warning.getAttribute("title")).toBe("O Quire não conseguiu gravar o histórico do que você viu de a/spec.md (disco cheio).");
    act(() => useWorkspace.setState({ storage: { code: "user_state_denied", message: "x" } }));
    expect(screen.getByRole("status").textContent).toBe("Estado local não gravado: sem permissão");
    act(() => useWorkspace.setState({ storage: null }));
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("says why a Windows location was refused, in the app's language (WIN-05)", () => {
    const refused = (reason: string) => ({ code: "user_state_denied", message: `local state: cannot write user-state: ${reason}` });
    useWorkspace.setState({ watch: healthy, storage: refused("not on a local disk") });
    render(<WorkspaceStatus />);
    const shown = () => screen.getByRole("status");
    expect(shown().textContent).toBe("Estado local não gravado: a pasta não está num disco deste computador com controle de acesso");
    expect(shown().getAttribute("title")).toBe(
      "O Quire não conseguiu gravar a pasta do estado local (a pasta não está num disco deste computador com controle de acesso).",
    );
    for (const [reason, text] of [
      ["reached through a link", "um link no caminho leva a pasta para outro lugar"],
      ["shared with other users", "outros usuários têm controle sobre o local"],
      ["not private", "não deu para limitar o acesso ao seu usuário"],
      ["no permission", "sem permissão"],
    ] as const) {
      act(() => useWorkspace.setState({ storage: refused(reason) }));
      expect(shown().textContent).toBe(`Estado local não gravado: ${text}`);
    }
  });
});

describe("status bar: one place per count, watcher details on demand (RL-16)", () => {
  const polled: WatchStatus = {
    repos: 8,
    native: 6,
    polled: 2,
    pollIntervalMs: 1500,
    fallbacks: [{ path: "/home/dev/acme/nfs/acme_lab", code: "watch_start", message: "inotify limit reached" }],
    refused: [],
    error: null,
  };

  it("says the watcher's state in a word; the details open from its button, by keyboard too", () => {
    useWorkspace.setState({ watch: polled });
    render(<WorkspaceStatus />);
    expect(screen.queryByText(/Observando/)).toBeNull();
    const button = screen.getByRole("button", { name: "Watcher ativo, com avisos" });
    const details = document.getElementById(button.getAttribute("aria-controls") ?? "") as HTMLElement;
    expect(details.hidden).toBe(true);
    expect(button.getAttribute("aria-expanded")).toBe("false");
    // The tooltip says the same, for the pointer.
    expect(tipOf(button)).toBe("Observando 8 repositórios · Polling a cada 1,5 s em 2 caminhos · 1 caminho sem eventos nativos");

    button.focus();
    fireEvent.click(button);
    expect(button.getAttribute("aria-expanded")).toBe("true");
    expect(details.hidden).toBe(false);
    const group = screen.getByRole("group", { name: "Detalhes do watcher" });
    expect(group).toBe(details);
    expect(within(group).getByText("Observando 8 repositórios")).toBeTruthy();
    expect(within(group).getByText("Polling a cada 1,5 s em 2 caminhos")).toBeTruthy();
    expect(within(group).getByText("1 caminho sem eventos nativos")).toBeTruthy();
    expect(within(group).getByText("/home/dev/acme/nfs/acme_lab")).toBeTruthy();

    // Esc closes it and leaves the focus on the button.
    fireEvent.keyDown(button, { key: "Escape" });
    expect(details.hidden).toBe(true);
    expect(document.activeElement).toBe(button);

    // A press outside closes it too.
    fireEvent.click(button);
    expect(details.hidden).toBe(false);
    fireEvent.mouseDown(document.body);
    expect(details.hidden).toBe(true);
  });

  it("counts nothing while the config could not be read (MSG-01)", () => {
    useWorkspace.setState({ watch: null, projects: [], config: UNREAD });
    const { container } = render(<WorkspaceStatus />);
    const counts = () => container.querySelector("[data-workspace-counts]")?.textContent;
    expect(counts()).toBe("Configuração não lida");
    act(() => useWorkspace.setState({ config: { ...UNREAD, error: null } }));
    expect(counts()).toBe("0 specs · 0 projetos · índice atualizado");
  });

  it("shows the counts once, extra worktrees only when there are some", () => {
    const copy = (id: number, kind: "checkout" | "worktree", repoRoot: string) => ({ id, path: `${repoRoot}/s`, repoRoot, branch: "main", kind, mtimeMs: 1, sameAsDefault: true, contentHash: "h", title: null, status: null, issueUrl: null, progress: null });
    const project = (id: number, kinds: ("checkout" | "worktree")[]): ProjectSummary => ({
      id,
      key: `k${id}`,
      name: `p${id}`,
      alias: null,
      preset: "sdd",
      suggestedPreset: null,
      gitWarning: null,
      specs: [{ id, folder: `s${id}`, issueKey: null, instances: kinds.map((k, i) => copy(id * 10 + i, k, `/r${id}/${k}${i}`)), defaultIndex: 0, versionsBadge: null }],
    });
    useWorkspace.setState({ watch: healthy, projects: [project(1, ["checkout"]), project(2, ["checkout"])] });
    const { container, unmount } = render(<WorkspaceStatus />);
    const counts = () => container.querySelector("[data-workspace-counts]")?.textContent;
    expect(counts()).toBe("2 specs · 2 projetos · índice atualizado");
    unmount();

    useWorkspace.setState({ projects: [project(1, ["checkout", "worktree"])] });
    render(<WorkspaceStatus />);
    expect(counts()).toBeUndefined();
    expect(document.querySelector("[data-workspace-counts]")?.textContent).toBe("1 spec · 1 projeto · 1 worktree extra · índice atualizado");
  });
});

describe("status bar: folders the watcher refuses (ESC-01, ESC-03)", () => {
  const refused = [{ path: "/home/dev/acme/acme_lab/.specs", code: "folder_outside", message: "the folder leads out" }];

  it.each([
    ["pt-BR", "Watcher ativo, com avisos", "1 pasta não observada", "a pasta aponta para fora da worktree e não foi lida"],
    ["en", "Watcher on, with warnings", "1 folder not watched", "the folder points outside the worktree and was not read"],
  ] as const)("says which folder and why, in %s, without codes", (locale, label, count, why) => {
    setLocale(locale);
    useWorkspace.setState({ watch: { ...healthy, refused } });
    render(<WorkspaceStatus />);
    const button = screen.getByRole("button", { name: label });
    expect(tipOf(button)).toContain(count);
    fireEvent.click(button);
    const group = screen.getByRole("group");
    expect(within(group).getByText(count)).toBeTruthy();
    expect(group.textContent).toContain("/home/dev/acme/acme_lab/.specs");
    expect(group.textContent).toContain(why);
    expect(group.textContent).not.toContain("folder_outside");
    expect(group.textContent).not.toContain("the folder leads out");
    // Checked again by the next round: the warning goes away with the refusal.
    act(() => useWorkspace.setState({ watch: healthy }));
    expect(group.textContent).not.toContain("/home/dev/acme/acme_lab/.specs");
  });

  it("says it too when nothing else is watched", () => {
    useWorkspace.setState({ watch: { ...healthy, repos: 0, native: 0, refused } });
    render(<WorkspaceStatus />);
    const button = screen.getByRole("button", { name: "Watcher desligado" });
    expect(tipOf(button)).toBe("Watcher desligado · 1 pasta não observada");
  });
});
