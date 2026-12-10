import { describe, expect, it } from "vitest";
import { chipShare, chipsThatFit } from "./ChipList";

describe("chipsThatFit (DEB-04)", () => {
  it("keeps every chip when they fit", () => {
    expect(chipsThatFit([50, 50, 50], 158)).toBe(3);
  });
  it("leaves room for +N when some do not fit", () => {
    // 50 + 4 + 50 = 104, plus 34 for "+1" = 138 <= 140; a third chip would need 158.
    expect(chipsThatFit([50, 50, 50], 140)).toBe(2);
    expect(chipsThatFit([50, 50, 50], 100)).toBe(1);
  });
  it("shows only +N when not even one fits", () => {
    expect(chipsThatFit([80, 80], 60)).toBe(0);
  });
  it("a single chip needs no room for +N", () => {
    expect(chipsThatFit([50], 50)).toBe(1);
  });
});

describe("chipsThatFit with chips already hidden (RL-01)", () => {
  it("always keeps room for +N when long items count only there", () => {
    // 50 alone fits in 60, but "+1" (34) must fit too.
    expect(chipsThatFit([50], 60, true)).toBe(0);
    expect(chipsThatFit([50], 90, true)).toBe(1);
  });
});

describe("chipShare (RL-01)", () => {
  it("gives chips a quarter of a narrow row and 40% of a wide one", () => {
    expect(chipShare(300)).toBe(75);
    expect(chipShare(600)).toBe(240);
  });
});
