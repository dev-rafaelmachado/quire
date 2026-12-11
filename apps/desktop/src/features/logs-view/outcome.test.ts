import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

const SRC = join(__dirname, "..", "..");

function files(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return name === "spike" ? [] : files(path);
    return /\.tsx?$/.test(name) && !/\.test\.tsx?$/.test(name) && !path.endsWith("bindings.ts") ? [path] : [];
  });
}

describe("gate result contract (GAT-04)", () => {
  it("no interface file decides pass or fail from status or exit", () => {
    const own = /status\s*[!=]==?\s*["'`](pass|fail)|["'`](pass|fail)["'`]\s*[!=]==?\s*\w*status|\bisFail\b|\.exit\s*[!=]==?\s*0/i;
    const offenders = files(SRC).filter((f) => own.test(readFileSync(f, "utf8")));
    expect(offenders).toEqual([]);
  });
});
