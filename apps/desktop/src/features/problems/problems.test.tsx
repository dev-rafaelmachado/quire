// @vitest-environment jsdom
// T14 (LNT-04, LNT-05): badges and the problems panel, on the whole app with a mocked IPC.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ConfigView, LintReport, ProjectSummary, SpecDetail } from "../../lib/ipc";

const instance = {
  id: 10,
  path: "/ws/acme_lab/.specs/features/spec-11-defects",
  repoRoot: "/ws/acme_lab",
  branch: "main",
  kind: "checkout" as const,
  mtimeMs: 1,
  sameAsDefault: true,
  contentHash: "h",
  title: "SPEC-11 — Defeitos",
  status: null,
  issueUrl: null,
  progress: null,
};
const projects: ProjectSummary[] = [
  {
    id: 1,
    key: "k",
    name: "acme_lab",
    alias: null,
    preset: "sdd",
    suggestedPreset: null,
    gitWarning: null,
    specs: [{ id: 5, folder: "spec-11-defects", issueKey: "SPEC-11", instances: [instance], defaultIndex: 0, versionsBadge: null }],
  },
];
const detail: SpecDetail = {
  project: { id: 1, name: "acme_lab", displayName: "acme_lab", preset: "sdd", issueUrlBase: null },
  spec: projects[0]!.specs[0]!,
  instanceIndex: 0,
  files: [],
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
let report: LintReport = {
  problems: [
    { rule: "duplicate-id", severity: "error", file: "spec.md", line: 11, params: { id: "DEF-01", first: "8" } },
    { rule: "task-without-requirement", severity: "warning", file: "tasks.md", line: 3, params: { task: "T3" } },
    { rule: "criterion-without-evidence", severity: "info", file: "spec.md", line: 9, params: { id: "DEF-02" } },
  ],
  warnings: [
    { scope: "projects.acme_lab.lint", key: "unknwon-id", code: "unknown_rule", value: "off" },
    { scope: "presets.sdd.state.note", key: "ci", code: "invalid_phrase", value: " … " },
    // T33: the old name of the sdd preset, read as sdd and said once, without the old name. The core sends no
    // value; one is given here to show the panel would not print it anyway.
    { scope: "projects.acme_lab", key: "preset", code: "legacy_preset_name", value: "exban" },
    { scope: "presets.mid", key: "extends", code: "legacy_preset_name", value: null },
    { scope: "presets", key: "sdd", code: "legacy_preset_table", value: null },
  ],
  files: [],
  errorCount: 1,
  warningCount: 1,
};
const TEXT = "# SPEC-11\n\nlinha\n";
const handlers: Record<string, (...a: unknown[]) => unknown> = {
  getConfig: () => config,
  getWatchStatus: () => ({ repos: 1, native: 1, polled: 0, pollIntervalMs: 3000, fallbacks: [], refused: [], error: null }),
  listProjects: () => projects,
  getSpec: () => detail,
  readFile: (_id, file) => ({ name: file, kind: "markdown", size: TEXT.length, text: TEXT, large: false }),
  referencesAt: () => [],
  lintSummary: () => [{ instanceId: 10, specId: 5, errors: report.problems.filter((p) => p.severity === "error").length, warnings: report.problems.filter((p) => p.severity === "warning").length }],
  lintSpec: () => report,
  orphanTemps: () => [],
};
let lintChanged: ((e: { payload: { instanceIds: number[] } }) => void) | null = null;
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => (typeof e === "object" && e !== null && "code" in e ? e : { code: "x", message: String(e) }),
  commands: new Proxy({}, { get: (_, name: string) => async (...a: unknown[]) => handlers[name]?.(...a) ?? null }),
  events: new Proxy(
    {},
    {
      get: (_, name: string) => ({
        listen: async (cb: (e: { payload: { instanceIds: number[] } }) => void) => {
          if (name === "lintChanged") lintChanged = cb;
          return () => undefined;
        },
      }),
    },
  ),
}));
vi.mock("../../lib/markdown/highlight", () => ({ highlight: async () => null, cachedHighlight: () => undefined, canHighlight: () => false }));

const { App } = await import("../../App");
const { tipOf } = await import("../../ui/tooltip.testing");
const { useSpecView } = await import("../spec-view/store");
const { useWorkspace } = await import("../workspace/store");
const { problemMessage } = await import("./messages");
const { setLocale } = await import("../../lib/i18n");
const { en } = await import("../../lib/i18n/en");
const { ptBR } = await import("../../lib/i18n/pt-BR");

afterEach(cleanup);

describe("structure problems", () => {
  it("count errors and warnings only, open at the line, and follow lint://changed", async () => {
    useWorkspace.setState({ selectedSpecId: 5 });
    render(<App />);
    // The status strip (a button) and the sidebar (an image) show 1 error and 1 warning;
    // information does not count.
    await waitFor(() => expect(screen.getAllByLabelText("1 erro e 1 aviso de estrutura")).toHaveLength(1));
    fireEvent.click(await screen.findByRole("button", { name: "1 erro e 1 aviso de estrutura. Abrir o painel de problemas" }));
    const panel = await screen.findByRole("region", { name: "Problemas de estrutura" });
    expect(panel.textContent).toContain("DEF-01 está definido mais de uma vez (a primeira na linha 8)");
    expect(panel.textContent).toContain("informação · criterion-without-evidence · spec.md:9");
    // LZO-03: the scope and the key on a line of their own, the message under it in at most two
    // lines. The whole text of both stays in the page, and in the tooltip for the pointer.
    const notices = within(panel).getByRole("list", { name: "Entradas do config.toml para revisar" });
    const shown = within(notices).getAllByRole("listitem").map((li) => {
      const where = li.querySelector<HTMLElement>("[data-notice-where]")!;
      const text = li.querySelector<HTMLElement>("[data-notice-text]")!;
      expect(where.className).toContain("whitespace-nowrap");
      // The scope is cut before the key, which says what to fix.
      expect([...where.children].map((el) => el.className)).toEqual(["min-w-0 truncate", "max-w-full flex-none truncate"]);
      expect(text.className.split(" ")).toContain("line-clamp-2");
      expect(tipOf(li)).toBe(`${where.textContent}: ${text.textContent}`);
      return [where.textContent, text.textContent];
    });
    expect(shown).toEqual([
      ["projects.acme_lab.lint.unknwon-id", "Regra desconhecida"],
      ["presets.sdd.state.note.ci", 'Frase inválida: " … "'],
      ["projects.acme_lab.preset", 'Nome de preset antigo; troque por "sdd"'],
      ["presets.mid.extends", 'Nome de preset antigo; troque por "sdd"'],
      ["presets.sdd", "Tabela com o nome antigo; renomeie para [presets.sdd], com .lint e .state"],
    ]);
    expect(panel.textContent).not.toContain("exban");
    fireEvent.click(screen.getByRole("button", { name: /T3 não tem o campo Requirement/ }));
    await waitFor(() => expect(useSpecView.getState().file).toBe("tasks.md"));

    // The scan thread linted again after a change: the panel and the counts follow.
    report = { problems: report.problems.filter((p) => p.rule !== "duplicate-id"), warnings: [], files: [], errorCount: 0, warningCount: 1 };
    await act(async () => lintChanged?.({ payload: { instanceIds: [10] } }));
    await waitFor(() => expect(screen.queryByText(/DEF-01 está definido/)).toBeNull());
    await waitFor(() => expect(screen.getAllByLabelText("0 erros e 1 aviso de estrutura")).toHaveLength(1));
    expect(screen.getByRole("button", { name: "0 erros e 1 aviso de estrutura. Abrir o painel de problemas" })).toBeTruthy();
  });

  // MSG-03: every reason of the core (`Broken::code`) has a plain explanation in both languages.
  it("explain why a reference or a link does not work, without the internal code", () => {
    const codes = ["missing_definition", "missing_file", "not_a_file", "line_out_of_range", "outside_repo", "no_state_file", "missing_anchor"];
    expect(Object.keys(ptBR.references.broken).sort()).toEqual([...codes].sort());
    expect(Object.keys(en.references.broken).sort()).toEqual([...codes].sort());
    const message = (rule: "broken-reference" | "dead-link", reason: string) =>
      problemMessage({ rule, severity: "warning", file: "spec.md", line: 1, params: { key: "alvo", target: "alvo", reason, lines: "8" } });
    try {
      for (const locale of ["pt-BR", "en"] as const) {
        setLocale(locale);
        for (const rule of ["broken-reference", "dead-link"] as const) {
          const texts = codes.map((code) => message(rule, code));
          for (const text of texts) expect(text).not.toMatch(/[a-z]_[a-z]|references\.|\{|undefined|não resolve|does not resolve/);
          expect(new Set(texts).size).toBe(codes.length);
        }
      }
      setLocale("pt-BR");
      expect(message("dead-link", "outside_repo")).toBe(
        "O link para alvo não funciona: leva para fora do repositório, e o Quire só aceita caminhos relativos que fiquem dentro dele",
      );
    } finally {
      setLocale("pt-BR");
    }
  });
});
