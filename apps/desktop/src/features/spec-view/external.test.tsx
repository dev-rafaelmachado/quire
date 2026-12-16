// @vitest-environment jsdom
// T22 (C4b, SCU-01 to SCU-05): links out of the worktree on the whole app with a mocked IPC. The
// mock keeps the policy the way the backend does (a grant per destination token), so the UI is
// checked against refusals too: nothing is read before the choice, a repointed link is refused.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Access, ConfigView, EditableFile, ExternalLink, ProjectSummary, SpecDetail } from "../../lib/ipc";

const instance = {
  id: 10,
  path: "/ws/acme_billing/.specs/features/bill-40-refunds",
  repoRoot: "/ws/acme_billing",
  branch: "main",
  kind: "checkout" as const,
  mtimeMs: 1,
  sameAsDefault: true,
  contentHash: "h",
  title: "BILL-40 — Estornos",
  status: null,
  issueUrl: null,
  progress: null,
};
const spec = { id: 7, folder: "bill-40-refunds", issueKey: "BILL-40", instances: [instance], defaultIndex: 0, versionsBadge: null };
const projects: ProjectSummary[] = [{ id: 1, key: "k", name: "acme_billing", alias: null, preset: "sdd", suggestedPreset: null, gitWarning: null, specs: [spec] }];
const detail: SpecDetail = {
  project: { id: 1, name: "acme_billing", displayName: "acme_billing", preset: "sdd", issueUrlBase: null },
  spec,
  instanceIndex: 0,
  files: [
    { name: "spec.md", size: 1, mtimeMs: 1, primary: true },
    { name: "notes.md", size: 1, mtimeMs: 1, primary: false },
  ],
  tabs: ["spec.md"],
  others: ["notes.md"],
  excluded: [
    { name: "notas-externas.md", reason: "outside" },
    { name: "link-quebrado.md", reason: "broken" },
  ],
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

const EXTERNAL = "notas-externas.md";
const BROKEN = "link-quebrado.md";
const ORIGIN = ".specs/features/bill-40-refunds/notas-externas.md";
const FIRST = "/ws/acme_shared/notas.md";
const SECOND = "/ws/acme_shared/outra.md";
const TEXT = "# Notas externas\n\nTexto fora da worktree.\n";

/** Where each link leads now, as the file system says. */
let leads: Record<string, { destination: string; token: string } | null>;
/** The grants of the session, as the backend keeps them: per link, for one token. */
let grants: Record<string, { token: string; access: Access }>;

function linkOf(name: string): ExternalLink {
  const now = leads[name] ?? null;
  const grant = grants[name];
  const access = now && grant && grant.token === now.token ? grant.access : null;
  return {
    name,
    origin: `.specs/features/bill-40-refunds/${name}`,
    written: now ? "../../../../acme_shared/notas.md" : "../../../../acme_shared/sumiu.md",
    state: now ? "external" : "broken",
    destination: now?.destination ?? null,
    token: now?.token ?? null,
    access,
    changed: grant !== undefined && access === null,
    editable: name.endsWith(".md"),
  };
}

const readFile = vi.fn(async (_id: number, name: string) => {
  if (name === EXTERNAL || name === BROKEN) {
    const link = linkOf(name);
    if (link.state === "broken") throw { code: "broken_link", message: name };
    if (!link.access) throw { code: "outside_worktree", message: name };
    return { name, kind: "markdown", size: TEXT.length, text: TEXT, large: false, fingerprint: "fp-ext" };
  }
  return { name, kind: "markdown", size: 4, text: "# x\n", large: false, fingerprint: "fp" };
});
const allowExternal = vi.fn(async (_id: number, name: string, access: Access, token: string) => {
  const now = leads[name];
  if (!now) throw { code: "broken_link", message: name };
  if (now.token !== token) throw { code: "external_changed", message: name };
  grants[name] = { token, access };
  return linkOf(name);
});
// As the backend answers (`open_for_edit`): nothing allowed is a refusal, a choice for another
// destination too; reading allowed opens locked with the reason; editing allowed opens unlocked.
const openForEdit = vi.fn(async (_id: number, name: string): Promise<EditableFile> => {
  const link = linkOf(name);
  if (link.changed) throw { code: "external_changed", message: name };
  if (!link.access) throw { code: "outside_worktree", message: name };
  return {
    name,
    text: TEXT,
    format: { eol: "lf", mixed: false, bom: false, finalNewline: true },
    fingerprint: "fp-ext",
    locked: link.access === "edit" ? null : { code: "edit_external", message: name },
    readOnly: false,
  };
});
const saveFile = vi.fn();
const handlers: Record<string, (...a: unknown[]) => unknown> = {
  getConfig: () => config,
  getWatchStatus: () => ({ repos: 1, native: 1, polled: 0, pollIntervalMs: 3000, fallbacks: [], refused: [], error: null }),
  listProjects: () => projects,
  getSpec: () => detail,
  readFile: (...a) => readFile(...(a as [number, string])),
  referencesAt: () => [],
  orphanTemps: () => [],
  externalLink: (_id, name) => linkOf(name as string),
  allowExternal: (...a) => allowExternal(...(a as [number, string, Access, string])),
  revokeExternal: (_id, name) => {
    delete grants[name as string];
    return linkOf(name as string);
  },
  openForEdit: (...a) => openForEdit(...(a as [number, string])),
  fileFingerprint: () => "fp-ext",
  saveFile: (...a) => saveFile(...a),
};
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => (typeof e === "object" && e !== null && "code" in e ? e : { code: "x", message: String(e) }),
  commands: new Proxy({}, { get: (_, name: string) => async (...a: unknown[]) => handlers[name]?.(...a) ?? null }),
  events: new Proxy({}, { get: () => ({ listen: async () => () => undefined }) }),
}));
vi.mock("../../lib/markdown/highlight", () => ({ highlight: async () => null, cachedHighlight: () => undefined, canHighlight: () => false, highlightLight: async () => null }));

const { App } = await import("../../App");
const { useWorkspace } = await import("../workspace/store");
const { useEditor } = await import("../editor/store");
const { useSpecView } = await import("./store");
const { currentEditor } = await import("../editor/EditorPane");
const { undo } = await import("@codemirror/commands");

// jsdom has no layout for ranges; CodeMirror measures text with them once the editor is mounted.
Range.prototype.getClientRects ??= () => [] as unknown as DOMRectList;
Range.prototype.getBoundingClientRect ??= () => new DOMRect();

/** Opens the spec, the "outros" tab and the link `name`; returns its panel. */
async function openLink(name: string) {
  useWorkspace.setState({ selectedSpecId: 7 });
  render(<App />);
  fireEvent.click(await screen.findByRole("tab", { name: "Outros arquivos (3)" }, { timeout: 5000 }));
  const bar = await screen.findByRole("group", { name: "Arquivos fora do conjunto do preset" });
  fireEvent.click(within(bar).getByRole("button", { name: new RegExp(name.replace(".", "\\.")) }));
  return screen.findByRole("region", { name: `Link ${name}` });
}

/** The lock reason of the editor bar, as the user reads it. */
const lockText = () => screen.queryByText(/^Edição indisponível:/)?.textContent ?? null;
const READ_LOCK = "Edição indisponível: a edição deste arquivo fora da worktree ainda não foi permitida";

const readsOf = (name: string) => readFile.mock.calls.filter(([, n]) => n === name).length;

beforeEach(() => {
  leads = { [EXTERNAL]: { destination: FIRST, token: "tok-1" }, [BROKEN]: null };
  grants = {};
  readFile.mockClear();
  allowExternal.mockClear();
  openForEdit.mockClear();
  saveFile.mockClear();
  useEditor.setState({ mode: "read" });
});
afterEach(cleanup);

describe("'outros' with no file open (T23)", () => {
  it("says so below the chips instead of a blank area", async () => {
    useWorkspace.setState({ selectedSpecId: 7 });
    render(<App />);
    fireEvent.click(await screen.findByRole("tab", { name: "Outros arquivos (3)" }, { timeout: 5000 }));
    await screen.findByRole("group", { name: "Arquivos fora do conjunto do preset" });
    // The tab opens its first file: no message then.
    await waitFor(() => expect(useSpecView.getState().file).toBe("notes.md"));
    expect(screen.queryByText("Nenhum arquivo aberto. Escolha um dos arquivos acima.")).toBeNull();
    // Files that came in after the tab was selected leave it with none open.
    act(() => useSpecView.setState({ file: null, content: null }));
    expect(screen.getByText("Nenhum arquivo aberto. Escolha um dos arquivos acima.")).toBeTruthy();
  });
});

describe("links out of the worktree", () => {
  it("shows origin and destination before reading; only the explicit choice opens it (SCU-01)", async () => {
    const panel = await openLink(EXTERNAL);
    expect(within(panel).getByText(ORIGIN)).toBeTruthy();
    // A long path breaks between folders, not in the middle of a name.
    const destination = within(panel).getByText(FIRST);
    expect(destination.innerHTML).toBe("/<wbr>ws/<wbr>acme_shared/<wbr>notas.md");
    expect(destination.className).toContain("[overflow-wrap:anywhere]");
    expect(destination.className).not.toContain("break-all");
    expect(within(panel).getByText("Acesso: Fechado")).toBeTruthy();
    expect(within(panel).getByRole("note").textContent).toContain("Nada deste arquivo foi lido");
    expect(readsOf(EXTERNAL)).toBe(0);
    expect(screen.queryByText("Notas externas")).toBeNull();

    fireEvent.click(within(panel).getByRole("button", { name: "Abrir para leitura" }));
    await waitFor(() => expect(allowExternal).toHaveBeenCalledWith(10, EXTERNAL, "read", "tok-1"));
    expect(await screen.findByText("Notas externas")).toBeTruthy();
    expect(within(panel).getByText("Acesso: Aberto para leitura")).toBeTruthy();
    // Reading does not allow editing: Editar stays locked with the reason.
    expect(within(panel).getByRole("button", { name: "Permitir edição" })).toBeTruthy();
    await waitFor(() => expect(useEditor.getState().buffer?.locked?.code).toBe("edit_external"));
  });

  it("editing needs its own choice for the destination shown (SCU-02)", async () => {
    const panel = await openLink(EXTERNAL);
    fireEvent.click(within(panel).getByRole("button", { name: "Abrir para leitura" }));
    fireEvent.click(await within(panel).findByRole("button", { name: "Permitir edição" }));
    await waitFor(() => expect(allowExternal).toHaveBeenCalledWith(10, EXTERNAL, "edit", "tok-1"));
    await waitFor(() => expect(useEditor.getState().mode).toBe("edit"));
    expect(useEditor.getState().buffer).toMatchObject({ name: EXTERNAL, locked: null });
    // The editor keeps the link in view: the user sees the file written is out of the worktree.
    const strip = await screen.findByRole("region", { name: `Link ${EXTERNAL}` });
    expect(within(strip).getByText("Acesso: Edição permitida")).toBeTruthy();
    expect(within(strip).getByText(FIRST)).toBeTruthy();
  });

  it("a link pointed elsewhere after the panel was shown is refused, and the new destination shown (SCU-02, SCU-05)", async () => {
    const panel = await openLink(EXTERNAL);
    fireEvent.click(within(panel).getByRole("button", { name: "Abrir para leitura" }));
    await screen.findByText("Notas externas");
    // Repointed on disk; the panel still shows the first destination.
    leads[EXTERNAL] = { destination: SECOND, token: "tok-2" };
    fireEvent.click(within(panel).getByRole("button", { name: "Permitir edição" }));
    // One message, not two: the note on the changed link answers the click.
    const alert = await within(panel).findByRole("alert");
    expect(alert.textContent).toContain("O link passou a apontar para outro arquivo");
    expect(within(panel).getAllByRole("alert")).toHaveLength(1);
    expect(within(panel).queryByRole("note")).toBeNull();
    expect(within(panel).queryByText(/A escolha não foi aplicada/)).toBeNull();
    expect(await within(panel).findByText(SECOND)).toBeTruthy();
    expect(within(panel).getByText("Acesso: Fechado")).toBeTruthy();
    expect(useEditor.getState().mode).toBe("read");
    expect(screen.queryByText("Notas externas")).toBeNull();
  });

  it("the editor's lock reason follows the access: closed, read, edit, closed again (SCU-01, SCU-02, EDT-08)", async () => {
    const panel = await openLink(EXTERNAL);
    // Closed: the backend refuses even to open it; nothing is shown, so the bar is not either.
    await waitFor(() => expect(useEditor.getState().buffer?.locked?.code).toBe("outside_worktree"));
    expect(lockText()).toBeNull();

    fireEvent.click(within(panel).getByRole("button", { name: "Abrir para leitura" }));
    await waitFor(() => expect(lockText()).toBe(READ_LOCK));
    expect(within(panel).getByText("Acesso: Aberto para leitura")).toBeTruthy();
    expect(useEditor.getState().mode).toBe("read");

    fireEvent.click(within(panel).getByRole("button", { name: "Permitir edição" }));
    await waitFor(() => expect(useEditor.getState().mode).toBe("edit"));
    expect(useEditor.getState().buffer?.locked).toBeNull();
    expect(lockText()).toBeNull();

    const strip = await screen.findByRole("region", { name: `Link ${EXTERNAL}` });
    fireEvent.click(within(strip).getByRole("button", { name: "Fechar acesso" }));
    await waitFor(() => expect(useEditor.getState().buffer?.locked?.code).toBe("outside_worktree"));
    expect(useEditor.getState().mode).toBe("read");
    expect(lockText()).toBeNull();
    expect(screen.getByText("Acesso: Fechado")).toBeTruthy();

    // And open again: the reason moves with the new choice, not the first load.
    fireEvent.click(screen.getByRole("button", { name: "Abrir para leitura" }));
    await waitFor(() => expect(lockText()).toBe(READ_LOCK));
  });

  it("a link pointed elsewhere while open for reading: a re-read moves the editor's reason too (SCU-02)", async () => {
    const panel = await openLink(EXTERNAL);
    fireEvent.click(within(panel).getByRole("button", { name: "Abrir para leitura" }));
    await waitFor(() => expect(lockText()).toBe(READ_LOCK));
    leads[EXTERNAL] = { destination: SECOND, token: "tok-2" };
    await useSpecView.getState().refresh();
    await waitFor(() => expect(useEditor.getState().buffer?.locked?.code).toBe("external_changed"));
    expect(within(panel).getByText("Acesso: Fechado")).toBeTruthy();
  });

  it("undoing back to the saved text leaves nothing unsaved; a real edit still asks (EDT-06, SAV-06)", async () => {
    const panel = await openLink(EXTERNAL);
    fireEvent.click(within(panel).getByRole("button", { name: "Abrir para leitura" }));
    fireEvent.click(await within(panel).findByRole("button", { name: "Permitir edição" }));
    await waitFor(() => expect(currentEditor()).not.toBeNull());
    const h = currentEditor()!;
    expect(h.getText()).toBe(TEXT);
    const type = () => act(() => h.view.dispatch({ changes: { from: 2, insert: "Minhas " }, userEvent: "input.type" }));
    const leave = () => fireEvent.click(within(screen.getByRole("region", { name: `Link ${EXTERNAL}` })).getByRole("button", { name: "Fechar acesso" }));
    const dialog = () => screen.queryByRole("alertdialog", { name: `Salvar as alterações em ${EXTERNAL}?` });

    type();
    expect(useEditor.getState().dirty).toBe(true);
    expect(screen.getByText("Alterações não salvas")).toBeTruthy();
    act(() => void undo(h.view));
    expect(h.getText()).toBe(TEXT);
    expect(useEditor.getState().dirty).toBe(false);
    expect(screen.queryByText("Alterações não salvas")).toBeNull();

    // A real edit is still unsaved: leaving asks first.
    type();
    expect(useEditor.getState().dirty).toBe(true);
    leave();
    expect(await screen.findByRole("alertdialog", { name: `Salvar as alterações em ${EXTERNAL}?` })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(dialog()).toBeNull());
    expect(useEditor.getState().dirty).toBe(true);

    // Undone back to the text on disk: leaving goes through without the dialog.
    act(() => void undo(h.view));
    expect(useEditor.getState().dirty).toBe(false);
    leave();
    await waitFor(() => expect(useEditor.getState().buffer?.locked?.code).toBe("outside_worktree"));
    expect(dialog()).toBeNull();
    expect(useEditor.getState().mode).toBe("read");
  });

  it("closing the access takes the content off the screen", async () => {
    const panel = await openLink(EXTERNAL);
    fireEvent.click(within(panel).getByRole("button", { name: "Abrir para leitura" }));
    await screen.findByText("Notas externas");
    fireEvent.click(within(panel).getByRole("button", { name: "Fechar acesso" }));
    await waitFor(() => expect(screen.queryByText("Notas externas")).toBeNull());
    expect(within(panel).getByText("Acesso: Fechado")).toBeTruthy();
  });

  describe("focus after a choice, for the keyboard", () => {
    /** Activates `name` as the keyboard does: the button has the focus when it is pressed. */
    const press = (where: HTMLElement, name: string) => {
      const button = within(where).getByRole("button", { name });
      button.focus();
      fireEvent.click(button);
    };
    const focusedName = () => (document.activeElement as HTMLElement | null)?.textContent ?? null;

    it("the panel does not take the focus when it is shown", async () => {
      const panel = await openLink(EXTERNAL);
      await waitFor(() => expect(useEditor.getState().buffer?.locked?.code).toBe("outside_worktree"));
      expect(panel.contains(document.activeElement)).toBe(false);
    });

    it("after \"Abrir para leitura\" it is on \"Permitir edição\", not on the start of the document", async () => {
      const panel = await openLink(EXTERNAL);
      press(panel, "Abrir para leitura");
      await waitFor(() => expect(focusedName()).toBe("Permitir edição"));
      expect(panel.contains(document.activeElement)).toBe(true);
    });

    it("after \"Permitir edição\" the editor opened takes it, as \"Editar\" does", async () => {
      const panel = await openLink(EXTERNAL);
      press(panel, "Abrir para leitura");
      await waitFor(() => expect(focusedName()).toBe("Permitir edição"));
      press(panel, "Permitir edição");
      await waitFor(() => expect(useEditor.getState().mode).toBe("edit"));
      await waitFor(() => expect(document.activeElement?.closest(".cm-editor")).not.toBeNull());
    });

    const live = () => document.querySelector<HTMLElement>("[data-access-live]");
    /** Opens the link, allows editing and waits for the editor to take the focus. */
    async function allowed() {
      const panel = await openLink(EXTERNAL);
      press(panel, "Abrir para leitura");
      await waitFor(() => expect(focusedName()).toBe("Permitir edição"));
      press(panel, "Permitir edição");
      await waitFor(() => expect(document.activeElement?.closest(".cm-editor")).not.toBeNull());
      return screen.findByRole("region", { name: `Link ${EXTERNAL}` });
    }

    it("a screen reader hears that editing was allowed, once the editor has the focus (AJU-07)", async () => {
      const panel = await openLink(EXTERNAL);
      // The region is there before it has something to say, and stays when the editor opens.
      const region = live();
      expect(region?.getAttribute("aria-live")).toBe("polite");
      press(panel, "Abrir para leitura");
      await waitFor(() => expect(focusedName()).toBe("Permitir edição"));
      expect(region?.textContent).toBe("");
      let editorHadFocus: boolean | null = null;
      const seen = new MutationObserver(() => (editorHadFocus ??= document.activeElement?.closest(".cm-editor") != null));
      seen.observe(region!, { childList: true, subtree: true });
      press(panel, "Permitir edição");
      await waitFor(() => expect(region?.textContent).toBe(`Edição permitida em ${EXTERNAL}.`));
      seen.disconnect();
      expect(live()).toBe(region);
      expect(editorHadFocus).toBe(true);
    });

    it("the announcement goes away with the access, and is made again for a new choice (AJU-07)", async () => {
      const strip = await allowed();
      await waitFor(() => expect(live()?.textContent).not.toBe(""));
      press(strip, "Fechar acesso");
      await waitFor(() => expect(live()?.textContent).toBe(""));
      const panel = screen.getByRole("region", { name: `Link ${EXTERNAL}` });
      await waitFor(() => expect(focusedName()).toBe("Abrir para leitura"));
      press(panel, "Abrir para leitura");
      await waitFor(() => expect(focusedName()).toBe("Permitir edição"));
      press(panel, "Permitir edição");
      await waitFor(() => expect(live()?.textContent).toBe(`Edição permitida em ${EXTERNAL}.`));
    });

    it("a refused choice announces no permission (AJU-07)", async () => {
      const panel = await openLink(EXTERNAL);
      press(panel, "Abrir para leitura");
      await waitFor(() => expect(focusedName()).toBe("Permitir edição"));
      leads[EXTERNAL] = { destination: SECOND, token: "tok-2" };
      press(panel, "Permitir edição");
      await waitFor(() => expect(within(panel).getByRole("alert").textContent).toContain("passou a apontar"));
      expect(useEditor.getState().mode).toBe("read");
      expect(live()?.textContent).toBe("");
    });

    it("the caret stays where the editor has it, nothing is written, and \"Fechar acesso\" is reached with Esc and Shift+Tab (AJU-07)", async () => {
      const strip = await allowed();
      const view = currentEditor()!.view;
      expect(view.state.selection.main).toMatchObject({ from: 0, to: 0 });
      expect(view.state.doc.toString()).toBe(TEXT);
      expect(useEditor.getState().dirty).toBe(false);
      expect(saveFile).not.toHaveBeenCalled();

      const close = within(strip).getByRole<HTMLButtonElement>("button", { name: "Fechar acesso" });
      expect(close.disabled).toBe(false);
      expect(close.tabIndex).toBe(0);
      expect(close.compareDocumentPosition(view.contentDOM) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
      // Tab indents in the editor; after Esc it moves the focus, as in any CodeMirror.
      const shiftTab = () => fireEvent.keyDown(view.contentDOM, { key: "Tab", code: "Tab", keyCode: 9, shiftKey: true });
      expect(shiftTab()).toBe(false);
      fireEvent.keyDown(view.contentDOM, { key: "Escape", code: "Escape", keyCode: 27 });
      expect(shiftTab()).toBe(true);
      expect(useEditor.getState().mode).toBe("edit");
    });

    it("after \"Permitir edição\" with no editor to open it is on \"Fechar acesso\"", async () => {
      const panel = await openLink(EXTERNAL);
      press(panel, "Abrir para leitura");
      await waitFor(() => expect(focusedName()).toBe("Permitir edição"));
      // Another file took the editor meanwhile: the access changes, the mode does not.
      act(() => useEditor.setState({ buffer: null }));
      press(panel, "Permitir edição");
      await waitFor(() => expect(within(panel).getByText("Acesso: Edição permitida")).toBeTruthy());
      await waitFor(() => expect(focusedName()).toBe("Fechar acesso"));
      expect(useEditor.getState().mode).toBe("read");
    });

    it("after \"Fechar acesso\" it is back on \"Abrir para leitura\", from reading and from editing", async () => {
      const panel = await openLink(EXTERNAL);
      press(panel, "Abrir para leitura");
      await waitFor(() => expect(focusedName()).toBe("Permitir edição"));
      press(panel, "Fechar acesso");
      await waitFor(() => expect(focusedName()).toBe("Abrir para leitura"));
      expect(panel.contains(document.activeElement)).toBe(true);

      // From the strip above the editor: the full panel comes back, and the focus goes there.
      press(panel, "Abrir para leitura");
      await waitFor(() => expect(focusedName()).toBe("Permitir edição"));
      press(panel, "Permitir edição");
      await waitFor(() => expect(useEditor.getState().mode).toBe("edit"));
      const strip = await screen.findByRole("region", { name: `Link ${EXTERNAL}` });
      press(strip, "Fechar acesso");
      await waitFor(() => expect(useEditor.getState().mode).toBe("read"));
      await waitFor(() => expect(focusedName()).toBe("Abrir para leitura"));
      expect(screen.getByRole("region", { name: `Link ${EXTERNAL}` }).contains(document.activeElement)).toBe(true);
    });
  });

  it("a broken link has its own message, no action, and is never read (SCU-04)", async () => {
    const panel = await openLink(BROKEN);
    expect(within(panel).getByRole("heading", { name: "Link quebrado" })).toBeTruthy();
    expect(within(panel).getByRole("note").textContent).toContain("não lê, não grava e não cria nada no destino");
    expect(within(panel).getByText("../../../../acme_shared/sumiu.md")).toBeTruthy();
    expect(within(panel).queryAllByRole("button")).toHaveLength(0);
    expect(readsOf(BROKEN)).toBe(0);
    expect(allowExternal).not.toHaveBeenCalled();
  });
});
