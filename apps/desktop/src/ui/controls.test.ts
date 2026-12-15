import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

// RL-10: every native select and checkbox of the app is drawn with the guide's tokens, keeps the
// focus ring and stays a native control (so its keyboard is the platform's), in both themes.
const root = fileURLToPath(new URL("..", import.meta.url));
const css = readFileSync(join(root, "index.css"), "utf8");
const tokens = readFileSync(join(root, "ui/tokens.css"), "utf8");

function token(theme: "qd" | "ql", name: string): string {
  const body = new RegExp(`\\.${theme}\\{([^}]*)\\}`).exec(tokens)?.[1] ?? "";
  return new RegExp(`--${name}:(#[0-9a-fA-F]{6})`).exec(body)?.[1]?.toLowerCase() ?? "";
}

/** The body of the first rule whose selector is exactly `selector`. */
function rule(selector: string): string {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return new RegExp(`(?:^|\\n)\\s*${escaped}\\s*\\{([^}]*)\\}`).exec(css)?.[1] ?? "";
}

/** The stroke color of the data-URI SVG in a rule, as `#rrggbb`. */
function stroke(body: string): string {
  return `#${/stroke='%23([0-9a-fA-F]{6})'/.exec(body)?.[1]?.toLowerCase() ?? ""}`;
}

function sources(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return name.startsWith("spike") ? [] : sources(path);
    return name.endsWith(".tsx") && !name.includes(".test.") ? [path] : [];
  });
}

/** Each `<select>` and checkbox `<input>` opening tag, with its classes resolved when they come
 *  from a module constant (`className={control}`). */
function controls(): Array<{ where: string; kind: "select" | "checkbox"; cls: string }> {
  return sources(root).flatMap((path) => {
    const text = readFileSync(path, "utf8");
    return [...text.matchAll(/<(select|input)\s/g)].flatMap((m) => {
      let depth = 0;
      let end = m.index ?? 0;
      for (let i = end + m[0].length; i < text.length; i++) {
        const c = text[i];
        if (c === "{") depth++;
        else if (c === "}") depth--;
        else if (depth === 0 && c === ">") {
          end = i;
          break;
        }
      }
      const tag = text.slice(m.index, end);
      const kind = m[1] === "select" ? "select" : /type="checkbox"/.test(tag) ? "checkbox" : null;
      if (kind === null) return [];
      const literal = /className="([^"]*)"/.exec(tag)?.[1];
      const named = /className=\{(\w+)\}/.exec(tag)?.[1];
      const constant = named ? new RegExp(`const ${named}\\s*=\\s*"([^"]*)"`).exec(text)?.[1] : undefined;
      return [{ where: path.slice(root.length), kind, cls: literal ?? constant ?? "" }];
    });
  });
}

describe("form controls (RL-10)", () => {
  it("selects draw their own box, with the arrow in --muted of each theme", () => {
    expect(rule("select")).toContain("appearance: none");
    expect(stroke(rule(".qd select"))).toBe(token("qd", "muted"));
    expect(stroke(rule(".ql select"))).toBe(token("ql", "muted"));
  });

  it("checkboxes draw their own box on --line-strong, with the tick in --bg on --acc", () => {
    const box = rule('input:where([type="checkbox"], [type="radio"])');
    expect(box).toContain("appearance: none");
    expect(box).toContain("border: 1px solid var(--line-strong)");
    expect(rule('input:where([type="checkbox"], [type="radio"]):checked')).toContain("background-color: var(--acc)");
    expect(stroke(rule('.qd input:where([type="checkbox"]):checked'))).toBe(token("qd", "bg"));
    expect(stroke(rule('.ql input:where([type="checkbox"]):checked'))).toBe(token("ql", "bg"));
  });

  it("selects and checkboxes show the --acc focus ring; the select's cannot be removed by a utility", () => {
    expect(rule(":where(button, a, input, [tabindex]):focus-visible")).toContain("outline: 2px solid var(--acc)");
    // Unlayered (at the start of a line, outside `@layer`), so it wins over `outline-none`.
    expect(css).toMatch(/\nselect:focus-visible \{[^}]*outline: 2px solid var\(--acc\)/);
    expect(css).toMatch(/\nselect:disabled \{[^}]*opacity: 0\.6/);
  });

  it("no select or checkbox in the app overrides the drawn control or its focus ring", () => {
    const all = controls();
    expect(all.filter((c) => c.kind === "select").length).toBeGreaterThanOrEqual(3);
    expect(all.filter((c) => c.kind === "checkbox").length).toBeGreaterThanOrEqual(7);
    const off = all.filter(({ cls }) => /(^|\s|:)(outline-none|appearance-\w+)(\s|$)/.test(cls)).map((c) => `${c.where} ${c.kind}: ${c.cls}`);
    expect(off).toEqual([]);
  });

  it("selects use the control edge on the page background", () => {
    const selects = controls().filter((c) => c.kind === "select");
    for (const s of selects) {
      expect(s.cls, s.where).toContain("border-line-strong");
      expect(s.cls, s.where).toContain("bg-bg");
    }
  });
});

describe("disabled buttons (FIL-02)", () => {
  it("say it with a colour that keeps 3:1, never with an opacity over the text", () => {
    const found = sources(root).flatMap((path) =>
      readFileSync(path, "utf8")
        .split("\n")
        .flatMap((line, i) => (/disabled:opacity-/.test(line) ? [`${path.slice(root.length)}:${i + 1} ${line.trim()}`] : [])),
    );
    // The only one left is the class of the text fields of the preferences, not of a button.
    expect(found).toHaveLength(1);
    expect(found[0]).toMatch(/Preferences\.tsx:\d+ "h-\[30px\] min-w-0 .*bg-bg/);
  });
});
