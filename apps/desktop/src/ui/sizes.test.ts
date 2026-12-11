import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

// VIS-03 and VIS-04 hold across the code, not only in the files touched by T7: a new component
// with 11 px running text or a 20 px icon button fails here.
const root = fileURLToPath(new URL("..", import.meta.url));

function sources(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return name.startsWith("spike") ? [] : sources(path);
    return name.endsWith(".tsx") && !name.includes(".test.") ? [path] : [];
  });
}

const files = sources(root).map((path) => ({ path: path.slice(root.length), text: readFileSync(path, "utf8") }));
const classStrings = files.flatMap(({ path, text }) => [...text.matchAll(/"[^"\n]*"|`[^`]*`/g)].map((m) => ({ path, cls: m[0] })));

describe("minimum sizes", () => {
  it("scans the app sources", () => {
    expect(files.length).toBeGreaterThan(40);
  });

  it("text below 12 px is only a chip or a label with medium or semibold weight (VIS-04)", () => {
    const small = classStrings.filter(({ cls }) =>
      [...cls.matchAll(/text-\[(\d+(?:\.\d+)?)px\]/g)].some((m) => Number(m[1]) < 12),
    );
    const plain = small.filter(({ cls }) => !/font-(medium|semibold)/.test(cls));
    expect(small.length).toBeGreaterThan(0);
    expect(plain).toEqual([]);
  });

  it("icon buttons are at least 24 px (VIS-03)", () => {
    const own = iconButtonClasses();
    const tiny = own.filter(({ cls }) => /(^|\s)(size|h|w)-[1-5](\s|$)/.test(cls)).map(({ path, cls }) => `${path}: ${cls}`);
    expect(own.length).toBeGreaterThan(3);
    expect(tiny).toEqual([]);
  });
});

/** The `className` of each `<IconButton>` itself, skipping the props inside `{...}` (the icon). */
function iconButtonClasses(): Array<{ path: string; cls: string }> {
  return files.flatMap(({ path, text }) =>
    [...text.matchAll(/<IconButton\b/g)].flatMap((m) => {
      let depth = 0;
      let own = "";
      for (let i = (m.index ?? 0) + m[0].length; i < text.length; i++) {
        const c = text[i];
        if (c === "{") depth++;
        else if (c === "}") depth--;
        else if (depth === 0 && text.startsWith("/>", i)) break;
        else if (depth === 0) own += c;
      }
      const cls = /className="([^"]*)"/.exec(own)?.[1];
      return cls === undefined ? [] : [{ path, cls }];
    }),
  );
}
