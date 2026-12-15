// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ConfigView, UserStateInfo } from "../../lib/ipc";

const setConfig = vi.fn();
const forgetSeen = vi.fn();
const forgetNavigation = vi.fn();
const userStateInfo = vi.fn();
const updateNavigation = vi.fn();
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => (typeof e === "object" && e !== null && "code" in e ? e : { code: "x", message: String(e) }),
  commands: {
    setConfig: (s: unknown) => setConfig(s),
    userStateInfo: () => userStateInfo(),
    forgetSeen: () => forgetSeen(),
    forgetNavigation: () => forgetNavigation(),
    updateNavigation: (p: unknown) => updateNavigation(p),
  },
}));

const { Preferences } = await import("./Preferences");
const { useWorkspace } = await import("../workspace/store");
const { useTheme } = await import("../../app/theme");
const { setLocale } = await import("../../lib/i18n");
const { ptBR } = await import("../../lib/i18n/pt-BR");
const { en } = await import("../../lib/i18n/en");
const { resetZoom, useZoom, zoomSettled } = await import("../../app/zoom");

/** pt-BR strings that differ from English and are long enough to be recognized in a page. */
function portugueseOnly(): string[] {
  const out: string[] = [];
  const walk = (pt: unknown, english: unknown) => {
    if (typeof pt === "string") {
      const fixed = pt.split(/\{\w+\}/).map((p) => p.trim()).filter((p) => p.length >= 6);
      if (pt !== english) out.push(...fixed.filter((p) => typeof english !== "string" || !english.includes(p)));
      return;
    }
    for (const [k, v] of Object.entries(pt as Record<string, unknown>)) walk(v, (english as Record<string, unknown>)[k]);
  };
  walk(ptBR, en);
  return out;
}

const config: ConfigView = {
  path: "/home/dev/.config/quire/config.toml",
  error: null,
  scanPaths: ["/ws/projects", "/missing"],
  pollIntervalMs: 3000,
  projects: [{ name: "acme_gateway", preset: "sdd", alias: null, issueUrlBase: null, tasksCheckbox: false }],
  presets: ["sdd", "generic"],
  theme: null,
  language: null,
  scanPathStatus: [
    { path: "/ws/projects", error: null },
    { path: "/missing", error: { code: "path_not_found", message: "path does not exist: /missing" } },
  ],
  editable: true,
  rememberSeen: true,
  onOpen: "home",
  recents: 8,
};

const info: UserStateInfo = {
  dir: "/home/dev/.local/share/quire/user-state",
  files: [
    { name: "navigation.json", bytes: 312 },
    { name: "seen.sqlite", bytes: 3 * 1024 * 1024 },
  ],
  marks: 14,
  bases: 9,
  baseBytes: 2.5 * 1024 * 1024,
  maxFileBytes: 2 * 1024 * 1024,
  budgetBytes: 64 * 1024 * 1024,
  rememberSeen: true,
  warning: null,
};

beforeEach(() => {
  setConfig.mockReset();
  forgetSeen.mockReset();
  forgetNavigation.mockReset();
  userStateInfo.mockReset();
  userStateInfo.mockResolvedValue(info);
  useWorkspace.setState({ projects: [], config });
  useTheme.getState().setTheme("dark");
});
afterEach(() => {
  cleanup();
  setLocale("pt-BR");
});

describe("preferences", () => {
  it("shows each scan path with its status and the reason when invalid (DSC-05)", () => {
    render(<Preferences config={config} />);
    expect(screen.getByText("a pasta não existe")).toBeTruthy();
    expect(screen.getByText("ok")).toBeTruthy();
  });

  it("edits paths and project settings and saves them (PST-02)", async () => {
    setConfig.mockImplementation(async (s: { scanPaths: string[] }) => ({ ...config, scanPaths: s.scanPaths, theme: "light", scanPathStatus: [] }));
    render(<Preferences config={config} />);
    fireEvent.click(screen.getByRole("button", { name: "Remover /missing" }));
    fireEvent.change(screen.getByLabelText("Nova pasta de busca"), { target: { value: "~/code" } });
    fireEvent.click(screen.getByRole("button", { name: "Adicionar" }));
    expect(screen.getByText("ainda não salva")).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Apelido de acme_gateway"), { target: { value: "gateway" } });
    fireEvent.change(screen.getByLabelText("Preset de acme_gateway"), { target: { value: "" } });
    fireEvent.click(within(screen.getByRole("radiogroup", { name: "Tema" })).getByRole("radio", { name: "Claro" }));
    fireEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await screen.findByText("Preferências salvas.");
    expect(setConfig).toHaveBeenCalledWith({
      scanPaths: ["/ws/projects", "~/code"],
      pollIntervalMs: 3000,
      theme: "light",
      language: null,
      projects: [{ name: "acme_gateway", preset: null, alias: "gateway", issueUrlBase: null, tasksCheckbox: false }],
      rememberSeen: true,
      onOpen: "home",
      recents: 8,
    });
    expect(useTheme.getState().theme).toBe("light");
  });

  it("does not say there are no projects when the config could not be read (MSG-01)", () => {
    const unread: ConfigView = { ...config, projects: [], scanPaths: [], editable: false, error: { code: "config_parse", message: "config.toml line 2, column 1: x" } };
    useWorkspace.setState({ config: unread });
    const { unmount } = render(<Preferences config={unread} />);
    const section = () => screen.getByRole("heading", { name: "Projetos" }).closest("section")!;
    expect(section().textContent).toContain("Não deu para ler a configuração");
    expect(screen.queryByText("Nenhum projeto encontrado ainda.")).toBeNull();
    unmount();

    const read = { ...unread, editable: true, error: null };
    useWorkspace.setState({ config: read });
    render(<Preferences config={read} />);
    expect(section().textContent).toContain("Nenhum projeto encontrado ainda.");
  });

  it("is read-only when config.toml cannot be saved", () => {
    render(<Preferences config={{ ...config, editable: false, error: { code: "config_parse", message: "config.toml line 2, column 1: bad" } }} />);
    expect(screen.getByRole("alert").textContent).toContain("config.toml com erro de sintaxe");
    expect(screen.getByRole("alert").textContent).toContain("line 2");
    expect((screen.getByRole("button", { name: "Salvar" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("shows no Portuguese text when the language is English (DEB-01)", () => {
    setLocale("en");
    render(<Preferences config={{ ...config, editable: false, error: { code: "config_parse", message: "line 2" } }} />);
    const text = document.body.textContent ?? "";
    expect(text).toContain("Scan folders");
    expect(text).toContain("syntax error in config.toml");
    expect(portugueseOnly().length).toBeGreaterThan(100);
    expect(portugueseOnly().filter((p) => text.includes(p))).toEqual([]);
  });

  it("switches the language on save without a restart, and System removes it (DEB-10)", async () => {
    setConfig.mockImplementation(async (s: { language: string | null }) => ({ ...config, language: s.language }));
    render(<Preferences config={config} />);
    fireEvent.click(within(screen.getByRole("radiogroup", { name: "Idioma" })).getByRole("radio", { name: "English" }));
    fireEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByRole("button", { name: "Save" })).toBeTruthy();
    expect(setConfig.mock.calls[0]?.[0]).toMatchObject({ language: "en" });
    fireEvent.click(within(screen.getByRole("radiogroup", { name: "Language" })).getByRole("radio", { name: "System" }));
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("button", { name: "Salvar" })).toBeTruthy();
    expect(setConfig.mock.calls[1]?.[0]).toMatchObject({ language: null });
  });

  it("keeps an unknown configured language untouched and warns (DEB-10)", () => {
    setConfig.mockImplementation(async (s: unknown) => ({ ...config, ...(s as object) }));
    render(<Preferences config={{ ...config, language: "fr" }} />);
    expect(screen.getByText("Idioma desconhecido no config.toml: fr. Usando o do sistema.")).toBeTruthy();
    const system = within(screen.getByRole("radiogroup", { name: "Idioma" })).getByRole("radio", { name: "Sistema" });
    expect(system.getAttribute("aria-checked")).toBe("true");
    fireEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(setConfig.mock.calls[0]?.[0]).toMatchObject({ language: "fr" });
  });

  it("offers the suggested preset as a draft change, written only on save (DEB-03)", () => {
    useWorkspace.setState({
      projects: [{ id: 2, key: "k", name: "acme_billing", alias: null, preset: "generic", suggestedPreset: "sdd", gitWarning: null, specs: [] }],
    });
    render(<Preferences config={config} />);
    fireEvent.click(screen.getByRole("button", { name: "Estrutura do sdd detectada: usar sdd" }));
    expect((screen.getByLabelText("Preset de acme_billing") as HTMLSelectElement).value).toBe("sdd");
    expect(setConfig).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Estrutura do sdd detectada: usar sdd" })).toBeNull();
  });
  it("shows what is kept locally, where and the limits (USR-06)", async () => {
    render(<Preferences config={config} />);
    const section = (await screen.findByText("/home/dev/.local/share/quire/user-state")).closest("section") as HTMLElement;
    expect(within(section).getByRole("heading", { name: "Estado local" })).toBeTruthy();
    expect(within(section).getByText(/nunca vai para a rede/)).toBeTruthy();
    expect(within(section).getByText("navigation.json")).toBeTruthy();
    expect(within(section).getByText("seen.sqlite")).toBeTruthy();
    expect(within(section).getByText(/Recentes, filtros, projetos recolhidos/)).toBeTruthy();
    expect(within(section).getByText("Arquivos vistos: 14 · com texto guardado: 9 (2,5 MB)")).toBeTruthy();
    expect(within(section).getByText(/Só Markdown de até 2 MB por arquivo e 64 MB de texto no total/)).toBeTruthy();
  });

  it("saves \"Ao abrir\" and how many recents the home screen shows (RES-01, RES-02)", async () => {
    setConfig.mockImplementation(async () => ({ ...config, onOpen: "last-spec", recents: 12 }));
    render(<Preferences config={config} />);
    const onOpen = screen.getByRole("radiogroup", { name: "Ao abrir" });
    expect(within(onOpen).getAllByRole("radio").map((r) => r.textContent)).toEqual(["Tela inicial", "Reabrir a última spec", "Vazio"]);
    expect((within(onOpen).getByRole("radio", { name: "Tela inicial" }) as HTMLElement).getAttribute("aria-checked")).toBe("true");
    fireEvent.click(within(onOpen).getByRole("radio", { name: "Reabrir a última spec" }));
    // The number counts "Continuar" too: 8 is Continuar and 7 recents (A2c-1).
    fireEvent.change(screen.getByLabelText("Specs recentes na tela inicial (contando o Continuar)"), { target: { value: "12" } });
    expect(setConfig).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await screen.findByText("Preferências salvas.");
    expect(setConfig.mock.calls[0]?.[0]).toMatchObject({ onOpen: "last-spec", recents: 12 });
  });

  it.each([
    ["pt-BR", "Início", "sempre têm prioridade"],
    ["en", "Start", "always come first"],
  ] as const)("the %s Início hint shows quire open and quire . as inline code (RES-02)", (locale, title, rest) => {
    setLocale(locale);
    render(<Preferences config={config} />);
    const hint = screen.getByRole("heading", { name: title }).nextElementSibling as HTMLElement;
    expect(hint.textContent).toContain(rest);
    expect(hint.textContent).not.toContain("`");
    const code = [...hint.querySelectorAll("code")];
    expect(code.map((c) => c.textContent)).toEqual(["quire open", "quire ."]);
    // Same look as inline code elsewhere (task titles, fields): mono on a subtle background.
    for (const c of code) expect(c.className.split(" ")).toEqual(expect.arrayContaining(["font-code", "bg-raise"]));
  });

  it("saves the switch with the preferences and writes it as rememberSeen (USR-06)", async () => {
    setConfig.mockImplementation(async () => ({ ...config, rememberSeen: false }));
    render(<Preferences config={config} />);
    const toggle = screen.getByRole("checkbox", { name: /Lembrar o que vi/ }) as HTMLInputElement;
    expect(toggle.checked).toBe(true);
    fireEvent.click(toggle);
    expect(setConfig).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await screen.findByText("Preferências salvas.");
    expect(setConfig.mock.calls[0]?.[0]).toMatchObject({ rememberSeen: false });
  });

  it("forgets what was seen and the navigation at once, with the new usage (USR-06, USR-07)", async () => {
    forgetSeen.mockResolvedValue({ ...info, marks: 0, bases: 0, baseBytes: 0 });
    forgetNavigation.mockRejectedValue({ code: "user_state_denied", message: "local state: cannot write navigation.json: no permission" });
    render(<Preferences config={config} />);
    await screen.findByText(/Arquivos vistos: 14/);
    fireEvent.click(screen.getByRole("button", { name: "Esquecer o que vi" }));
    expect(await screen.findByText("O que você viu foi esquecido.")).toBeTruthy();
    expect(screen.getByText("Arquivos vistos: 0 · com texto guardado: 0 (0 B)")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Esquecer o estado" }));
    expect((await screen.findByText(/sem permissão para gravar o estado local/)).closest("[role=alert]")).toBeTruthy();
    expect(setConfig).not.toHaveBeenCalled();
  });

  it("the forget buttons look like buttons before any hover: outlined like Adicionar (T23)", async () => {
    render(<Preferences config={config} />);
    await screen.findByText(/Arquivos vistos: 14/);
    const outlined = screen.getByRole("button", { name: "Adicionar" }).className.split(" ").filter((c) => /^(border|border-line|bg-panel|text-text)$/.test(c));
    expect(outlined).toEqual(["border", "border-line", "bg-panel", "text-text"]);
    for (const name of ["Esquecer o que vi", "Esquecer o estado"]) {
      const classes = screen.getByRole("button", { name }).className.split(" ");
      expect(classes, name).toEqual(expect.arrayContaining(outlined));
      expect(classes, name).not.toContain("text-muted");
    }
  });

  it("the tracker URL hint is short enough to show whole in its column (RL-10)", () => {
    for (const locale of ["pt-BR", "en"] as const) {
      setLocale(locale);
      const { unmount } = render(<Preferences config={config} />);
      const field = screen.getByLabelText(locale === "en" ? "Tracker URL of acme_gateway" : "URL do tracker de acme_gateway") as HTMLInputElement;
      expect(field.placeholder).toBe("https://…");
      unmount();
    }
  });

  it("selects and checkboxes stay native, so their keyboard is the platform's (RL-10)", () => {
    render(<Preferences config={config} />);
    const preset = screen.getByLabelText("Preset de acme_gateway");
    expect(preset.tagName).toBe("SELECT");
    expect(preset.className).not.toMatch(/outline-none/);
    const box = screen.getByLabelText("Marcar tarefas pelo app em acme_gateway") as HTMLInputElement;
    expect([box.tagName, box.type]).toEqual(["INPUT", "checkbox"]);
    expect(box.className).not.toMatch(/outline-none|accent-/);
  });

  it("the zoom sits in Aparência, applies at once without Salvar, and forgetting the state brings it back to 100% (ZOM-03, ZOM-04)", async () => {
    resetZoom();
    updateNavigation.mockReset();
    forgetNavigation.mockResolvedValue({ ...info });
    try {
      render(<Preferences config={config} />);
      await screen.findByText(/Arquivos vistos: 14/);
      const group = screen.getByRole("group", { name: "Zoom" });
      expect(group.getAttribute("aria-describedby")).toBe("prefs-zoom-hint");
      expect(document.getElementById("prefs-zoom-hint")?.textContent).toMatch(/Ctrl\+=.*Ctrl\+-.*Ctrl\+0/);
      fireEvent.click(within(group).getByRole("button", { name: "Aumentar o zoom" }));
      fireEvent.click(within(group).getByRole("button", { name: "Aumentar o zoom" }));
      expect(group.textContent).toContain("120%");
      await zoomSettled();
      expect(updateNavigation).toHaveBeenLastCalledWith({ zoom: 120 });
      expect(setConfig).not.toHaveBeenCalled();
      updateNavigation.mockClear();

      fireEvent.click(screen.getByRole("button", { name: "Esquecer o estado" }));
      expect(await screen.findByText("O estado da navegação foi esquecido.")).toBeTruthy();
      expect(useZoom.getState().percent).toBe(100);
      expect(group.textContent).toContain("100%");
      // The backend already wrote 100%: no second write.
      await zoomSettled();
      expect(updateNavigation).not.toHaveBeenCalled();
    } finally {
      resetZoom();
    }
  });

  it("says so when the local state cannot be read", async () => {
    userStateInfo.mockRejectedValue(new Error("boom"));
    render(<Preferences config={config} />);
    expect(await screen.findByText("Não foi possível ler o estado local.")).toBeTruthy();
  });
});
