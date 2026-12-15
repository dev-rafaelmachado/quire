// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { getLocale, setLocale } from "../../lib/i18n";
import type { StartErrorView } from "../../lib/ipc";
import { useTheme } from "../../app/theme";
import { applyStartError, StartError, startError } from "./StartError";

const destroy = vi.fn(async () => undefined);
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ destroy }) }));

const RELATIVE: StartErrorView = {
  error: { code: "index_env_relative", message: "QUIRE_INDEX must be an absolute path, got acme/index.sqlite" },
  path: "acme/index.sqlite",
  place: null,
  language: "pt-BR",
  theme: null,
};
const IN_REPOSITORY: StartErrorView = {
  error: { code: "index_env_in_repository", message: "QUIRE_INDEX must not be inside a git repository" },
  path: "/home/dev/acme/.cache/index.sqlite",
  place: "/home/dev/acme",
  language: "en",
  theme: "light",
};

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  setLocale("pt-BR");
  useTheme.getState().setTheme("dark");
  delete window.__QUIRE_START_ERROR__;
});

describe("the window of a start that failed (MSG-02)", () => {
  it("says the reason, the path and what to do, with the English text folded", () => {
    applyStartError(RELATIVE);
    render(<StartError view={RELATIVE} />);
    expect(screen.getByRole("heading", { level: 1, name: "O Quire não pôde abrir" })).toBeTruthy();
    expect(screen.getByText("Motivo: a variável QUIRE_INDEX precisa ser um caminho absoluto.")).toBeTruthy();
    expect(screen.getByText("acme/index.sqlite")).toBeTruthy();
    expect(screen.getByText(/remova a variável para usar o local padrão/)).toBeTruthy();
    expect(screen.getByText(RELATIVE.error.message).closest("details")?.open).toBe(false);
  });

  it("uses the language and the theme of the config, and names the repository", () => {
    applyStartError(IN_REPOSITORY);
    render(<StartError view={IN_REPOSITORY} />);
    expect(getLocale()).toBe("en");
    expect(useTheme.getState().theme).toBe("light");
    expect(screen.getByRole("heading", { level: 1, name: "Quire could not open" })).toBeTruthy();
    expect(screen.getByText(/points inside a git repository/)).toBeTruthy();
    expect(screen.getByText("/home/dev/acme/.cache/index.sqlite")).toBeTruthy();
    expect(screen.getByText("/home/dev/acme")).toBeTruthy();
    expect(screen.getByText("Repository:")).toBeTruthy();
  });

  it("has a reason and something to do for every code, in both languages", () => {
    const codes = ["index_env_relative", "index_env_in_specs", "index_env_unresolved", "index_env_in_repository", "index_env_outside_profile", "no_data_dir", "index_open"];
    for (const language of ["pt-BR", "en"]) {
      for (const code of codes) {
        const view = { ...RELATIVE, language, error: { code, message: "x" } };
        applyStartError(view);
        const { container, unmount } = render(<StartError view={view} />);
        expect(container.textContent).not.toMatch(/erro inesperado|unexpected error|index_|no_data/i);
        unmount();
      }
    }
  });

  it("closes the window from the focused button", async () => {
    vi.stubGlobal("__TAURI_INTERNALS__", {});
    render(<StartError view={RELATIVE} />);
    const close = screen.getByRole("button", { name: "Fechar" });
    expect(document.activeElement).toBe(close);
    fireEvent.click(close);
    await waitFor(() => expect(destroy).toHaveBeenCalledOnce());
  });

  it("is only there when the shell gave a reason", () => {
    expect(startError()).toBeNull();
    window.__QUIRE_START_ERROR__ = RELATIVE;
    expect(startError()).toEqual(RELATIVE);
  });
});
