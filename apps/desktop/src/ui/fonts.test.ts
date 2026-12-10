import { existsSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

// DEB-13, TD-35: the fonts are embedded files, never fetched, and the families are the ones the
// design tokens ask for.
const here = (rel: string) => new URL(rel, import.meta.url);
const fonts = readFileSync(here("./fonts.css"), "utf8");
const tokens = readFileSync(here("./tokens.css"), "utf8");
const index = readFileSync(here("../index.css"), "utf8");

const urls = [...fonts.matchAll(/url\(\s*["']?([^"')]+)["']?\s*\)/g)].map((m) => m[1] ?? "");
const families = new Set([...fonts.matchAll(/font-family:\s*"([^"]+)"/g)].map((m) => m[1]));

describe("embedded fonts", () => {
  it("reference only local woff2 files that exist", () => {
    expect(urls.length).toBe(4);
    for (const url of urls) {
      expect(url).toMatch(/^\.\.\/assets\/fonts\/[\w-]+\.woff2$/);
      expect(existsSync(here(url))).toBe(true);
    }
    expect(fonts).not.toMatch(/https?:|\/\/fonts\.|@import/);
  });

  it("declare the families the tokens use, and the app imports them", () => {
    expect(tokens).toContain("--font-ui:'Inter'");
    expect(tokens).toContain("--font-mono:'JetBrains Mono'");
    expect([...families].sort()).toEqual(["Inter", "JetBrains Mono"]);
    expect(index).toContain('@import "./ui/fonts.css"');
  });

  it("turn the code font's ligatures off wherever code is shown, so `-->` is not an arrow (T17)", () => {
    const rule = /([^{}]+)\{\s*font-variant-ligatures:\s*none;?\s*\}/.exec(index.replace(/\/\*[\s\S]*?\*\//g, ""));
    const selectors = (rule?.[1] ?? "").split(",").map((s) => s.trim());
    for (const selector of ["code", "pre", ".font-code", ".cm-scroller"]) expect(selectors).toContain(selector);
    const exported = readFileSync(here("../features/export/build.ts"), "utf8");
    expect(exported).toMatch(/code, pre, kbd[^{]*\{ font-variant-ligatures: none; \}/);
  });

  it("ship the OFL license next to the files", () => {
    for (const name of ["OFL-Inter.txt", "OFL-JetBrainsMono.txt"]) {
      expect(readFileSync(here(`../assets/fonts/${name}`), "utf8")).toContain("SIL Open Font License, Version 1.1");
    }
  });
});
