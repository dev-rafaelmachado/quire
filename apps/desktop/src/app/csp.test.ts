// §7.2 A-4, TEC-07 (d): the production CSP lets the window reach only itself and the local
// Tauri channel. No external origin in any directive, so a stray font, image, script or fetch
// to the internet is refused by the webview (AGENTS.md: no network unless the user opens a link).
import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const tauriDir = new URL("../../src-tauri/", import.meta.url);
const read = (rel: string, base: URL = tauriDir) => readFileSync(new URL(rel, base), "utf8");

/** Sources that never leave the machine: the app's own files, inline data and the IPC channel. */
const LOCAL = new Set([
  "'self'",
  "'none'",
  "'unsafe-inline'",
  "'wasm-unsafe-eval'",
  "data:",
  "blob:",
  "ipc:",
  "http://ipc.localhost",
  "asset:",
  "http://asset.localhost",
]);

/** Every `directive source` pair of the policy whose source is not local. */
function externalSources(csp: string): string[] {
  return csp
    .split(";")
    .map((d) => d.trim().split(/\s+/))
    .filter(([name]) => name)
    .flatMap(([name, ...sources]) => sources.filter((s) => !LOCAL.has(s)).map((s) => `${name} ${s}`));
}

function directives(csp: string): Map<string, string[]> {
  return new Map(
    csp
      .split(";")
      .map((d) => d.trim().split(/\s+/))
      .filter(([name]) => name)
      .map(([name, ...sources]) => [name ?? "", sources]),
  );
}

describe("production CSP", () => {
  const conf = JSON.parse(read("tauri.conf.json"));
  const csp: unknown = conf.app?.security?.csp;

  it("is set, as one string", () => {
    expect(typeof csp).toBe("string");
  });

  it("has no external origin in any directive", () => {
    expect(externalSources(csp as string)).toEqual([]);
  });

  it("names default, script, style, img, font and connect sources, none falling back by accident", () => {
    const names = [...directives(csp as string).keys()];
    for (const d of ["default-src", "script-src", "style-src", "img-src", "font-src", "connect-src"]) {
      expect(names).toContain(d);
    }
  });

  it("lets connect-src reach only the Tauri channel", () => {
    expect(directives(csp as string).get("connect-src")).toEqual(["ipc:", "http://ipc.localhost"]);
  });

  it("is not loosened by another Tauri config", () => {
    for (const file of readdirSync(tauriDir).filter((f) => /^tauri\..*\.conf\.json$/.test(f))) {
      const other = JSON.parse(read(file));
      const security = other.app?.security;
      if (security?.csp !== undefined) expect(externalSources(security.csp)).toEqual([]);
      if (security?.devCsp !== undefined) expect(externalSources(security.devCsp)).toEqual([]);
      expect(security?.dangerousDisableAssetCspModification).toBeUndefined();
    }
    expect(conf.app?.security?.dangerousDisableAssetCspModification).toBeUndefined();
  });

  it("flags an external origin (the guard itself)", () => {
    expect(
      externalSources("default-src 'self'; font-src 'self' https://fonts.example; connect-src ipc: *; img-src https:"),
    ).toEqual(["font-src https://fonts.example", "connect-src *", "img-src https:"]);
  });
});

describe("index.html", () => {
  it("loads nothing from the internet", () => {
    const html = read("../index.html");
    expect(html.match(/(?:src|href)\s*=\s*["']?(?:https?:)?\/\/[^"'\s>]+/gi) ?? []).toEqual([]);
  });
});
