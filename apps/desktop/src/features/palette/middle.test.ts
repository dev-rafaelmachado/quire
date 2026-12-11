import { describe, expect, it } from "vitest";
import { middleEllipsis, PLACE_MAX } from "./middle";

describe("middleEllipsis (RL-17)", () => {
  it("leaves a name that fits alone", () => {
    expect(middleEllipsis("acme_gateway")).toBe("acme_gateway");
    expect(middleEllipsis("a".repeat(PLACE_MAX))).toBe("a".repeat(PLACE_MAX));
  });

  it("cuts a long name in the middle, keeping both ends, to at most 20 characters", () => {
    const cut = middleEllipsis("lng-platform-observability-ingestion-monorepo");
    expect(Array.from(cut)).toHaveLength(PLACE_MAX);
    expect(cut).toBe("lng-platfo…-monorepo");
  });

  it("never splits a character outside the BMP", () => {
    const cut = middleEllipsis("😀".repeat(30), 5);
    expect(cut).toBe("😀😀…😀😀");
  });
});
