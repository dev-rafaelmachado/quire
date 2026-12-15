// @vitest-environment jsdom
import { afterEach, describe, expect, it } from "vitest";
import { formatWhen } from "../../features/logs-view/format";
import { errorCause, errorDetail, errorText } from "./errors";
import { en } from "./en";
import { formatNumber, setLocale, t } from "./index";
import { ptBR } from "./pt-BR";

type Tree = { readonly [k: string]: unknown };

/** Every leaf as `path -> sorted {params}`; plurals contribute `.one` and `.other`. */
function leaves(node: unknown, prefix = ""): Map<string, string> {
  const out = new Map<string, string>();
  if (typeof node === "string") {
    out.set(prefix, [...node.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(","));
    return out;
  }
  for (const [k, v] of Object.entries(node as Tree)) {
    for (const [p, params] of leaves(v, prefix ? `${prefix}.${k}` : k)) out.set(p, params);
  }
  return out;
}

afterEach(() => setLocale("pt-BR"));

describe("t()", () => {
  it("returns catalog strings", () => {
    expect(t("sidebar.title")).toBe("Projetos");
  });

  it("interpolates and picks plural forms", () => {
    expect(t("sidebar.versions", { n: 1 })).toBe("1 versão");
    expect(t("sidebar.versions", { n: 3 })).toBe("3 versões");
    expect(t("scan.scanning", { path: "~/projects" })).toBe("Varrendo ~/projects");
    expect(t("progress.label", { n: 5, done: 2, total: 5 })).toBe("Progresso: 2 de 5 tarefas");
    expect(t("progress.label", { n: 1, done: 0, total: 1 })).toBe("Progresso: 0 de 1 tarefa");
  });

  it("agrees every count with its number, one and many (gate summary, progress, copies)", () => {
    const counts = (runs: number, passed: number, failed: number, unknown: number) =>
      t("logs.counts", {
        runs: t("logs.runs", { n: runs }),
        passed: t("logs.passed", { n: passed }),
        failed: t("logs.failed", { n: failed }),
        unknown: t("logs.unknown", { n: unknown }),
      });
    expect(counts(3, 1, 1, 1)).toBe("3 execuções · 1 aprovado · 1 falho · 1 desconhecido");
    expect(counts(1, 0, 0, 0)).toBe("1 execução · 0 aprovados · 0 falhos · 0 desconhecidos");
    expect(counts(5, 2, 2, 2)).toBe("5 execuções · 2 aprovados · 2 falhos · 2 desconhecidos");
    expect(t("references.broken.line_out_of_range", { n: 1 })).toBe("a linha passa do fim do arquivo (1 linha)");
    expect(t("instances.open", { n: 3 })).toBe("Trocar instância da spec (3 cópias)");
  });

  it("leaves unknown placeholders visible", () => {
    expect(t("scan.scanning")).toBe("Varrendo {path}");
  });

  it("switches language at run time, with plurals and numbers of that language", () => {
    setLocale("en");
    expect(t("sidebar.title")).toBe("Projects");
    expect(t("sidebar.versions", { n: 1 })).toBe("1 version");
    expect(t("sidebar.versions", { n: 0 })).toBe("0 versions");
    expect(formatNumber(1.5, 1)).toBe("1.5");
    expect(document.documentElement.lang).toBe("en");
    setLocale("pt-BR");
    expect(formatNumber(1.5, 1)).toBe("1,5");
    expect(t("sidebar.versions", { n: 0 })).toBe("0 versões");
  });

  it("formats dates with the month names of the language in use", () => {
    const ts = new Date(2026, 1, 4, 17, 42).toISOString();
    expect(formatWhen(ts)).toBe("04 fev · 17:42");
    setLocale("en");
    expect(formatWhen(ts)).toBe("04 Feb · 17:42");
  });
});

describe("catalogs (DEB-01)", () => {
  it("en has exactly the keys of pt-BR, with the same parameters", () => {
    const pt = leaves(ptBR);
    const english = leaves(en);
    expect([...english.keys()].sort()).toEqual([...pt.keys()].sort());
    for (const [key, params] of pt) expect([key, english.get(key)]).toEqual([key, params]);
  });

  it("en has no empty string", () => {
    for (const [key] of leaves(en)) expect(key.length).toBeGreaterThan(0);
    const empty = [...leaves(en).keys()].filter((k) => {
      const parts = k.split(".");
      let node: unknown = en;
      for (const p of parts) node = (node as Tree)[p];
      return node === "";
    });
    expect(empty).toEqual([]);
  });
});

describe("backend errors (DEB-02)", () => {
  it("are translated from the code, never shown as the backend text", () => {
    const error = { code: "path_not_found", message: "path does not exist: /x" };
    expect(errorText(error)).toBe("a pasta não existe");
    setLocale("en");
    expect(errorText(error)).toBe("the folder does not exist");
  });

  it("unknown codes fall back to a generic message", () => {
    expect(errorText({ code: "weird" })).toBe("Erro inesperado");
  });

  it("names the git the history needs and the one that was found", () => {
    const tail = "the history needs git 2.45.1 or newer, ";
    for (const code of ["partial_clone_old_git", "clone_not_checked"]) {
      const known = { code, message: `x: ${tail}found 2.39.3 (Apple Git-146)` };
      const unknown = { code, message: `x: ${tail}the installed version could not be read` };
      setLocale("pt-BR");
      expect(errorText(known)).toContain("git 2.45.1 ou mais novo");
      expect(errorText(known)).toMatch(/\. Versão encontrada: 2\.39\.3 \(Apple Git-146\)$/);
      expect(errorText(unknown)).toContain("git 2.45.1 ou mais novo");
      expect(errorText(unknown)).not.toContain("Versão encontrada");
      setLocale("en");
      expect(errorText(known)).toContain("git 2.45.1 or newer");
      expect(errorText(known)).toMatch(/\. Version found: 2\.39\.3 \(Apple Git-146\)$/);
      expect(errorText(unknown)).not.toContain("Version found");
      expect(errorText(known)).not.toContain(code);
    }
  });

  it("a local state failure is one sentence in the app's language: its verb, the state by what it keeps, the file by its spec path (T14, T15)", () => {
    const denied = {
      code: "user_state_denied",
      message: "local state: cannot write seen.sqlite for /tmp/ws/external/acme-170/acme_gateway::.specs/features/acme-142-service-tokens/notes.md: no permission",
    };
    expect(errorDetail(denied)).toBe(
      "O Quire não conseguiu gravar o histórico do que você viu de .specs/features/acme-142-service-tokens/notes.md (sem permissão).",
    );
    expect(errorDetail(denied)).not.toContain("/tmp/");
    expect(errorDetail(denied)).not.toContain("seen.sqlite");
    expect(errorDetail({ code: "user_state_full", message: "local state: cannot write navigation.json: disk full" })).toBe(
      "O Quire não conseguiu gravar os recentes e a navegação (disco cheio).",
    );
    const read = { code: "user_state_failed", message: "local state: cannot read seen.sqlite: read failed" };
    expect(errorCause(read)).toBe("o Quire não conseguiu ler o histórico do que você viu (falha na leitura)");
    expect(errorDetail(read)).not.toContain("gravad");
    // Windows: the folder could not be made private to the user, so nothing was written (USR-04).
    const notPrivate = { code: "user_state_denied", message: "local state: cannot write user-state: not private" };
    expect(errorDetail(notPrivate)).toBe("O Quire não conseguiu gravar a pasta do estado local (não deu para limitar o acesso ao seu usuário).");
    // Windows: other accounts may change the location, so Quire refuses it (USR-04).
    const shared = { code: "user_state_denied", message: "local state: cannot write seen.sqlite: shared with other users" };
    expect(errorDetail(shared)).toBe("O Quire não conseguiu gravar o histórico do que você viu (outros usuários têm controle sobre o local).");
    // Windows: a network, mapped or removable drive, and a redirected folder, are refused as such (SKI-50).
    const notLocal = { code: "user_state_denied", message: "local state: cannot write user-state: not on a local disk" };
    expect(errorDetail(notLocal)).toBe(
      "O Quire não conseguiu gravar a pasta do estado local (a pasta não está num disco deste computador com controle de acesso).",
    );
    const linked = { code: "user_state_denied", message: "local state: cannot write user-state: reached through a link" };
    expect(errorDetail(linked)).toBe("O Quire não conseguiu gravar a pasta do estado local (um link no caminho leva a pasta para outro lugar).");
    setLocale("en");
    expect(errorDetail(notLocal)).toBe("Quire could not save the local state folder (the folder is not on a disk of this computer with access control).");
    expect(errorDetail(linked)).toBe("Quire could not save the local state folder (a link on the way leads the folder somewhere else).");
    expect(errorDetail(denied)).toBe("Quire could not save the history of what you saw of .specs/features/acme-142-service-tokens/notes.md (no permission).");
    expect(errorDetail(read)).toBe("Quire could not read the history of what you saw (read failed).");
    expect(errorDetail(notPrivate)).toBe("Quire could not save the local state folder (could not limit access to your user).");
    expect(errorDetail(shared)).toBe("Quire could not save the history of what you saw (other users control the location).");
    expect(errorCause({ code: "io", message: "x" })).toBeNull();
    // Any other detail stays the backend text.
    expect(errorDetail({ code: "path_not_found", message: "path does not exist: /x" })).toBe("path does not exist: /x");
  });
});
