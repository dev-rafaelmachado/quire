// @vitest-environment jsdom
// SKI-44 (CTX-01..CTX-09): the preview of "Copiar contexto" on the whole app, with a mocked IPC
// and a simulated clipboard. The text itself is tested in the core (tests/context.rs).
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ConfigView, ContextFreshness, ContextOptions, ContextTarget, CopyContext, ProjectSummary, SpecDetail, TasksView } from "../../lib/ipc";

const instance = {
  id: 10,
  path: "/ws/acme_lab/.specs/features/acme-142-export-csv",
  repoRoot: "/ws/acme_lab",
  branch: "main",
  kind: "checkout" as const,
  mtimeMs: 1,
  sameAsDefault: true,
  contentHash: "h",
  title: "ACME-142 — Exportar relatório em CSV",
  status: null,
  issueUrl: null,
  progress: null,
};
const spec = { id: 5, folder: "acme-142-export-csv", issueKey: "ACME-142", instances: [instance], defaultIndex: 0, versionsBadge: null };
const projects: ProjectSummary[] = [{ id: 1, key: "k", name: "acme_lab", alias: null, preset: "sdd", suggestedPreset: null, gitWarning: null, specs: [spec] }];
const detail: SpecDetail = {
  project: { id: 1, name: "acme_lab", displayName: "acme_lab", preset: "sdd", issueUrlBase: null },
  spec,
  instanceIndex: 0,
  files: ["spec.md", "tasks.md"].map((name) => ({ name, size: 1, mtimeMs: 1, primary: true })),
  tabs: ["spec.md", "tasks.md"],
  others: [],
  excluded: [],
  header: [],
  headerFiles: [],
  missingFiles: [],
  statusTone: null,
  blockers: { kind: "unknown" },
};
const config: ConfigView = {
  path: "/cfg/config.toml",
  error: null,
  scanPaths: ["/ws"],
  pollIntervalMs: 3000,
  projects: [],
  presets: ["sdd"],
  theme: null,
  language: null,
  scanPathStatus: [],
  editable: true,
  rememberSeen: true,
  onOpen: "home",
  recents: 8,
};
const task = { id: "T6", title: "Botão de exportar", done: false, requirements: ["CSV-03"], commits: [], note: null, notes: [], category: null, line: 22 };
const tasks = {
  structured: true,
  phases: [{ number: 1, title: "Botão", state: "pending", done: 0, total: 1, tasks: [task] }],
  details: [],
  done: 0,
  total: 1,
  next: "T6",
  chains: [],
  checkbox: false,
} as unknown as TasksView;

/** What the simulated core answers: filtered already, as `redact` does. */
const answer = (text: string, over: Partial<CopyContext> = {}): CopyContext => ({ text, version: "v1", files: [], unread: [], hidden: [], unresolved: 0, outsideReferences: 0, withoutCriterion: false, ...over });
let build: (target: ContextTarget, options: ContextOptions) => CopyContext | Promise<CopyContext>;
let fresh: () => ContextFreshness | Promise<ContextFreshness>;
const copyContext = vi.fn(async (_id: number, target: ContextTarget, options: ContextOptions) => build(target, options));
const copyContextCurrent = vi.fn(async (_id: number, _target: ContextTarget, _options: ContextOptions, _version: string) => fresh());
const handlers: Record<string, (...a: never[]) => unknown> = {
  getConfig: () => config,
  getWatchStatus: () => ({ repos: 1, native: 1, polled: 0, pollIntervalMs: 3000, fallbacks: [], error: null }),
  listProjects: () => projects,
  getSpec: () => detail,
  readFile: (_id: number, name: string) => ({ name, kind: "markdown", size: 1, text: "# ACME-142\n", large: false }),
  getTasks: () => tasks,
  referencesAt: () => [],
  orphanTemps: () => [],
  copyContext,
  copyContextCurrent,
};
const listeners: Array<(e: { payload: { specDirs: string[] } }) => void> = [];
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => (typeof e === "object" && e !== null && "code" in e ? e : { code: "x", message: String(e) }),
  commands: new Proxy({}, { get: (_, name: string) => async (...a: unknown[]) => (handlers[name] as ((...x: unknown[]) => unknown) | undefined)?.(...a) ?? null }),
  events: new Proxy(
    {},
    {
      get: (_, name: string) => ({
        listen: async (fn: (e: { payload: { specDirs: string[] } }) => void) => {
          if (name !== "specChanged") return () => undefined;
          listeners.push(fn);
          return () => void listeners.splice(listeners.indexOf(fn), 1);
        },
      }),
    },
  ),
}));
vi.mock("../../lib/markdown/highlight", () => ({ highlight: async () => null, cachedHighlight: () => undefined, canHighlight: () => false, highlightLight: async () => null }));

const { App } = await import("../../App");
const { setClipboardWriter } = await import("../../lib/clipboard");
const { setLocale } = await import("../../lib/i18n");
const { useWorkspace } = await import("../workspace/store");
const { useSpecView } = await import("../spec-view/store");
const { useTasks } = await import("../tasks-view/store");
const { useEditor } = await import("../editor/store");
const { useCopyContext } = await import("./store");

const BEFORE = "o que já estava na área de transferência";
let clipboard = BEFORE;
let refuse = false;
const write = vi.fn(async (text: string) => {
  if (refuse) throw new DOMException("denied", "NotAllowedError");
  clipboard = text;
});

/** The whole app with the spec open, and the preview opened from the status strip. */
async function openSpecPreview(): Promise<HTMLElement> {
  useWorkspace.setState({ selectedSpecId: 5 });
  render(<App />);
  const button = await screen.findByRole("button", { name: "Copiar contexto da spec" }, { timeout: 5000 });
  button.focus();
  fireEvent.click(button);
  return screen.findByRole("dialog", { name: "Copiar contexto da ACME-142" });
}
const field = (dialog: HTMLElement) => within(dialog).getByRole("textbox", { name: "Texto do contexto" }) as HTMLTextAreaElement;
const copyButton = (dialog: HTMLElement) => within(dialog).getByRole("button", { name: "Copiar" }) as HTMLButtonElement;
const pathBox = (dialog: HTMLElement) => within(dialog).getByRole("checkbox", { name: "Incluir caminho absoluto" }) as HTMLInputElement;
const built = (dialog: HTMLElement, text: string) => waitFor(() => expect(field(dialog).value).toBe(text));
const changeOnDisk = async () => act(async () => listeners.forEach((fn) => fn({ payload: { specDirs: [instance.path] } })));
function deferred<T>() {
  let resolve!: (v: T) => void;
  const promise = new Promise<T>((r) => (resolve = r));
  return { promise, resolve };
}

beforeEach(() => {
  // Wide enough for the right column, where the panel of the task is.
  window.innerWidth = 1440;
  clipboard = BEFORE;
  refuse = false;
  build = () => answer("Contexto da spec ACME-142\n");
  fresh = () => ({ kind: "current" });
  copyContext.mockClear();
  copyContextCurrent.mockClear();
  write.mockClear();
  setClipboardWriter(write);
});
afterEach(() => {
  cleanup();
  useCopyContext.getState().close();
  useEditor.setState({ dirty: false });
  useWorkspace.setState({ selectedSpecId: null });
  setClipboardWriter(null);
  setLocale("pt-BR");
});

describe("preview of the context", () => {
  it("shows the finished text of the spec without touching the clipboard (CTX-01)", async () => {
    const text = "Contexto da spec ACME-142 · Exportar relatório em CSV\n\nProgresso: 5 de 9 tarefas\n";
    build = () => answer(text);
    const dialog = await openSpecPreview();
    await built(dialog, text);
    expect(copyContext).toHaveBeenCalledWith(10, { kind: "spec" }, { locale: "pt-BR", absolutePath: false });
    expect(field(dialog).readOnly).toBe(true);
    expect(within(dialog).getByText("Este é o texto exato que vai para a área de transferência.")).toBeTruthy();
    expect(write).not.toHaveBeenCalled();
  });

  it("opens for the selected task from its panel, under the title (CTX-01)", async () => {
    build = (target) => answer(`Contexto: ${JSON.stringify(target)}\nCritérios: sem critério vinculado\n`, { withoutCriterion: true });
    useWorkspace.setState({ selectedSpecId: 5 });
    render(<App />);
    await screen.findByRole("button", { name: "Copiar contexto da spec" }, { timeout: 5000 });
    await act(async () => useSpecView.getState().selectTab("tasks.md"));
    await waitFor(() => expect(useTasks.getState().view).not.toBeNull());
    act(() => useTasks.setState({ selected: "T6" }));
    const button = await screen.findByRole("button", { name: "Copiar contexto" });
    expect(button.previousElementSibling?.tagName).toBe("H3");
    fireEvent.click(button);
    const dialog = await screen.findByRole("dialog", { name: "Copiar contexto da T6" });
    // CTX-06: a task with no requirement says so, in the text that will be copied.
    await built(dialog, 'Contexto: {"kind":"task","id":"T6"}\nCritérios: sem critério vinculado\n');
    expect(write).not.toHaveBeenCalled();
  });

  it("says it is building, with Copiar disabled", async () => {
    const wait = deferred<CopyContext>();
    build = () => wait.promise;
    const dialog = await openSpecPreview();
    expect(within(dialog).getByRole("status").textContent).toBe("Montando o texto…");
    expect(copyButton(dialog).disabled).toBe(true);
    await act(async () => wait.resolve(answer("pronto\n")));
    expect(within(dialog).queryByRole("status")).toBeNull();
    expect(copyButton(dialog).disabled).toBe(false);
  });

  it("counts what was hidden by kind, never the value, and says what the filter cannot do (CTX-03, CTX-09)", async () => {
    build = () =>
      answer("chave: [oculto: segredo]\n", {
        hidden: [{ kind: "secret", count: 1 }, { kind: "localPath", count: 2 }, { kind: "remoteUrl", count: 1 }],
        outsideReferences: 1,
        unread: [{ path: "tasks.md", reason: "unreadable" }],
      });
    const dialog = await openSpecPreview();
    expect(await within(dialog).findByText("Ocultado: 1 segredo, 2 caminhos locais, 1 endereço de remoto.")).toBeTruthy();
    expect(within(dialog).getByText("1 referência fora da worktree não foi lida.")).toBeTruthy();
    expect(within(dialog).getByText("Não foi possível ler: tasks.md. O que falta aparece como desconhecido.")).toBeTruthy();
    expect(within(dialog).getByText("Outros programas e o histórico do sistema podem ler o que você copiar. O filtro não reconhece todo dado confidencial. O Quire não executa nem envia nada.")).toBeTruthy();
  });

  it("says nothing was hidden by saying nothing", async () => {
    build = () => answer("nada oculto\n", { hidden: [{ kind: "secret", count: 0 }] });
    const dialog = await openSpecPreview();
    await built(dialog, "nada oculto\n");
    expect(within(dialog).queryByText(/Ocultado/)).toBeNull();
  });

  it("warns that unsaved text is not in it", async () => {
    const dialog = await openSpecPreview();
    expect(within(dialog).queryByText(/Há alterações não salvas/)).toBeNull();
    act(() => useEditor.setState({ dirty: true }));
    expect(within(dialog).getByText("Há alterações não salvas: o contexto usa o que está em disco.")).toBeTruthy();
  });

  it("speaks English, text included", async () => {
    build = (_t, options) => answer(`locale ${options.locale}\n`, { hidden: [{ kind: "localPath", count: 1 }] });
    useWorkspace.setState({ selectedSpecId: 5 });
    render(<App />);
    await screen.findByRole("button", { name: "Copiar contexto da spec" }, { timeout: 5000 });
    act(() => setLocale("en"));
    fireEvent.click(screen.getByRole("button", { name: "Copy spec context" }));
    const dialog = await screen.findByRole("dialog", { name: "Copy context of ACME-142" });
    await waitFor(() => expect((within(dialog).getByRole("textbox", { name: "Context text" }) as HTMLTextAreaElement).value).toBe("locale en\n"));
    expect(within(dialog).getByText("Hidden: 1 local path.")).toBeTruthy();
  });
});

describe("absolute path (CTX-02)", () => {
  it("is off in every preview and builds the text again when it changes", async () => {
    build = (_t, options) => answer(options.absolutePath ? "Pasta da cópia: /ws/acme_lab\n" : "relativo\n");
    const dialog = await openSpecPreview();
    await built(dialog, "relativo\n");
    expect(pathBox(dialog).checked).toBe(false);
    pathBox(dialog).focus();
    fireEvent.click(pathBox(dialog));
    await built(dialog, "Pasta da cópia: /ws/acme_lab\n");
    expect(document.activeElement).toBe(pathBox(dialog));
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));

    fireEvent.click(screen.getByRole("button", { name: "Copiar contexto da spec" }));
    const again = await screen.findByRole("dialog");
    await built(again, "relativo\n");
    expect(pathBox(again).checked).toBe(false);
  });

  it("drops the answer of the choice that was undone", async () => {
    const slow = deferred<CopyContext>();
    build = (_t, options) => (options.absolutePath ? slow.promise : answer("relativo\n"));
    const dialog = await openSpecPreview();
    await built(dialog, "relativo\n");
    fireEvent.click(pathBox(dialog));
    fireEvent.click(pathBox(dialog));
    await built(dialog, "relativo\n");
    await act(async () => slow.resolve(answer("Pasta da cópia: /ws/acme_lab\n")));
    expect(field(dialog).value).toBe("relativo\n");
  });
});

describe("copying (CTX-04)", () => {
  it("writes exactly the text on screen, after checking the source, and says so", async () => {
    const text = "Contexto · “aspas”\n\n- item\t1 \n\nfim\n";
    build = () => answer(text, { version: "v7" });
    const dialog = await openSpecPreview();
    await built(dialog, text);
    fireEvent.click(copyButton(dialog));
    expect((await within(dialog).findByRole("status")).textContent).toBe("Copiado para a área de transferência.");
    expect(clipboard).toBe(text);
    expect(clipboard).toBe(field(dialog).value);
    expect(copyContextCurrent).toHaveBeenCalledWith(10, { kind: "spec" }, { locale: "pt-BR", absolutePath: false }, "v7");
    expect(copyContextCurrent.mock.invocationCallOrder[0]).toBeLessThan(write.mock.invocationCallOrder[0] ?? 0);
    const close = within(dialog).getByRole("button", { name: "Fechar" });
    expect(document.activeElement).toBe(close);
    fireEvent.click(close);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(write).toHaveBeenCalledTimes(1);
  });

  it("Cancelar and Esc keep what the clipboard had", async () => {
    const dialog = await openSpecPreview();
    await built(dialog, "Contexto da spec ACME-142\n");
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Copiar contexto da spec" }));
    fireEvent.keyDown(field(await screen.findByRole("dialog")), { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(write).not.toHaveBeenCalled();
    expect(clipboard).toBe(BEFORE);
  });

  it("cancelled while the source is being checked, copies nothing", async () => {
    const wait = deferred<ContextFreshness>();
    fresh = () => wait.promise;
    const dialog = await openSpecPreview();
    await built(dialog, "Contexto da spec ACME-142\n");
    fireEvent.click(copyButton(dialog));
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await act(async () => wait.resolve({ kind: "current" }));
    expect(write).not.toHaveBeenCalled();
    expect(clipboard).toBe(BEFORE);
  });
});

describe("source that changed (CTX-05)", () => {
  it("marks the preview out of date and copies only the refreshed, reviewed text", async () => {
    const dialog = await openSpecPreview();
    await built(dialog, "Contexto da spec ACME-142\n");
    fresh = () => ({ kind: "stale" });
    build = () => answer("texto novo\n", { version: "v2" });
    await changeOnDisk();
    expect(within(dialog).getByRole("alert").textContent).toContain("Os arquivos mudaram depois desta prévia.");
    expect(copyButton(dialog).disabled).toBe(true);
    // The old text stays for reading; it cannot be copied, even through the store.
    await act(async () => useCopyContext.getState().copy());
    expect(write).not.toHaveBeenCalled();

    fresh = () => ({ kind: "current" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Atualizar prévia" }));
    await built(dialog, "texto novo\n");
    expect(within(dialog).queryByRole("alert")).toBeNull();
    // Back to the text, to be reviewed: nothing was copied by the refresh.
    expect(document.activeElement).toBe(field(dialog));
    expect(write).not.toHaveBeenCalled();
    fireEvent.click(copyButton(dialog));
    await waitFor(() => expect(clipboard).toBe("texto novo\n"));
  });

  it("a change nobody announced is caught when copying", async () => {
    const dialog = await openSpecPreview();
    await built(dialog, "Contexto da spec ACME-142\n");
    fresh = () => ({ kind: "unavailable", reason: "task_not_found" });
    copyButton(dialog).focus();
    fireEvent.click(copyButton(dialog));
    expect((await within(dialog).findByRole("alert")).textContent).toContain("Os arquivos mudaram depois desta prévia.");
    expect(document.activeElement).toBe(within(dialog).getByRole("button", { name: "Atualizar prévia" }));
    expect(write).not.toHaveBeenCalled();
  });

  it("a check that fails counts as a change: nothing unverified is copied", async () => {
    const dialog = await openSpecPreview();
    await built(dialog, "Contexto da spec ACME-142\n");
    fresh = () => Promise.reject({ code: "index", message: "busy" });
    fireEvent.click(copyButton(dialog));
    expect(await within(dialog).findByRole("button", { name: "Atualizar prévia" })).toBeTruthy();
    expect(write).not.toHaveBeenCalled();
  });

  it("a change that does not touch the text leaves the preview alone", async () => {
    const dialog = await openSpecPreview();
    await built(dialog, "Contexto da spec ACME-142\n");
    await changeOnDisk();
    expect(copyContextCurrent).toHaveBeenCalledTimes(1);
    expect(within(dialog).queryByRole("alert")).toBeNull();
    expect(copyButton(dialog).disabled).toBe(false);
  });

  it("a change while the text is being built is checked once it is ready", async () => {
    const wait = deferred<CopyContext>();
    build = () => wait.promise;
    fresh = () => ({ kind: "stale" });
    const dialog = await openSpecPreview();
    await changeOnDisk();
    expect(copyContextCurrent).not.toHaveBeenCalled();
    await act(async () => wait.resolve(answer("lido antes da mudança\n")));
    expect(await within(dialog).findByRole("button", { name: "Atualizar prévia" })).toBeTruthy();
  });

  it("coming back to the window checks again", async () => {
    const dialog = await openSpecPreview();
    await built(dialog, "Contexto da spec ACME-142\n");
    fresh = () => ({ kind: "stale" });
    await act(async () => void window.dispatchEvent(new Event("focus")));
    expect(within(dialog).getByRole("button", { name: "Atualizar prévia" })).toBeTruthy();
  });
});

describe("failures", () => {
  it("a refused clipboard keeps the text, selected and focused, and says how to copy by hand (CTX-08)", async () => {
    refuse = true;
    const text = "Contexto da spec ACME-142\n";
    const dialog = await openSpecPreview();
    await built(dialog, text);
    copyButton(dialog).focus();
    fireEvent.click(copyButton(dialog));
    expect((await within(dialog).findByRole("alert")).textContent).toBe("Não foi possível copiar. Selecione o texto e use Ctrl+C.");
    const area = field(dialog);
    expect(area.value).toBe(text);
    expect(document.activeElement).toBe(area);
    expect([area.selectionStart, area.selectionEnd]).toEqual([0, text.length]);
    expect(clipboard).toBe(BEFORE);
    // Trying again is still possible.
    refuse = false;
    fireEvent.click(copyButton(dialog));
    await waitFor(() => expect(clipboard).toBe(text));
  });

  it("no clipboard in the webview is a refusal too (CTX-08)", async () => {
    setClipboardWriter(null);
    expect("clipboard" in navigator).toBe(false);
    const dialog = await openSpecPreview();
    await built(dialog, "Contexto da spec ACME-142\n");
    fireEvent.click(copyButton(dialog));
    expect((await within(dialog).findByRole("alert")).textContent).toContain("Não foi possível copiar.");
  });

  it("a text that cannot be built says why and can be tried again", async () => {
    build = () => Promise.reject({ code: "task_not_found", message: "no task" });
    const dialog = await openSpecPreview();
    const alert = await within(dialog).findByRole("alert");
    expect(alert.textContent).toContain("Não foi possível montar o contexto.");
    expect(within(dialog).queryByRole("textbox")).toBeNull();
    expect(copyButton(dialog).disabled).toBe(true);
    const retry = within(dialog).getByRole("button", { name: "Tentar de novo" });
    expect(document.activeElement).toBe(retry);
    build = () => answer("agora sim\n");
    fireEvent.click(retry);
    await built(dialog, "agora sim\n");
    expect(document.activeElement).toBe(field(dialog));
  });
});

describe("focus", () => {
  it("starts in the text, stays in the dialog and goes back to the button that opened it", async () => {
    const dialog = await openSpecPreview();
    await built(dialog, "Contexto da spec ACME-142\n");
    expect(document.activeElement).toBe(field(dialog));
    // Order: path checkbox, text, Cancelar, Copiar; the ends wrap.
    const order = [...dialog.querySelectorAll("input, textarea, button")];
    expect(order).toEqual([pathBox(dialog), field(dialog), within(dialog).getByRole("button", { name: "Cancelar" }), copyButton(dialog)]);
    copyButton(dialog).focus();
    fireEvent.keyDown(copyButton(dialog), { key: "Tab" });
    expect(document.activeElement).toBe(pathBox(dialog));
    fireEvent.keyDown(pathBox(dialog), { key: "Tab", shiftKey: true });
    expect(document.activeElement).toBe(copyButton(dialog));
    fireEvent.keyDown(copyButton(dialog), { key: "Escape" });
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Copiar contexto da spec" }));
  });
});
