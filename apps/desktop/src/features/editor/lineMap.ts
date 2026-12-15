// Where each line of one text is in another (LED-03). Used when the editor has the text of a lint
// and the text on screen but not the edits between them: a reload from disk, typing while a save
// was on its way, or an undo that brings a deleted line back.

/** Larger differences are not compared line by line: their lines count as changed. */
const MAX_CELLS = 4_000_000;

/**
 * For each line of `from` (0-based), its line in `to`, or null when it is gone. Equal lines match
 * in order; between two matches, the same number of lines on both sides are the same lines,
 * edited in place.
 */
export function alignLines(from: readonly string[], to: readonly string[]): (number | null)[] {
  const out: (number | null)[] = from.map(() => null);
  let start = 0;
  while (start < from.length && start < to.length && from[start] === to[start]) {
    out[start] = start;
    start++;
  }
  let endFrom = from.length;
  let endTo = to.length;
  while (endFrom > start && endTo > start && from[endFrom - 1] === to[endTo - 1]) out[--endFrom] = --endTo;
  const n = endFrom - start;
  const m = endTo - start;
  const width = m + 1;
  if (n > 0 && m > 0 && n * m <= MAX_CELLS) {
    // Longest common subsequence of the lines in between.
    const best = new Uint32Array((n + 1) * width);
    const at = (i: number, j: number) => best[i * width + j] as number;
    for (let i = n - 1; i >= 0; i--) {
      for (let j = m - 1; j >= 0; j--) {
        best[i * width + j] = from[start + i] === to[start + j] ? at(i + 1, j + 1) + 1 : Math.max(at(i + 1, j), at(i, j + 1));
      }
    }
    for (let i = 0, j = 0; i < n && j < m; ) {
      if (from[start + i] === to[start + j]) out[start + i++] = start + j++;
      else if (at(i + 1, j) >= at(i, j + 1)) i++;
      else j++;
    }
  }
  // Lines edited in place, between two lines that match.
  let gap = start;
  let gapTo = start;
  for (let i = start; i <= endFrom; i++) {
    const next = i === endFrom ? endTo : (out[i] ?? null);
    if (next === null) continue;
    if (i - gap === next - gapTo) for (let k = 0; k < i - gap; k++) out[gap + k] = gapTo + k;
    gap = i + 1;
    gapTo = next + 1;
  }
  return out;
}
