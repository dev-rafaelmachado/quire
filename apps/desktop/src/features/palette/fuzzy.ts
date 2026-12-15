// Approximate matching of the palette (TD-17): the query's characters in order (subsequence),
// ignoring case and accents, with bonuses for word starts, runs and the start of the text.

function fold(s: string): string {
  return s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();
}

const SEPARATOR = /[\s\-_/.:·—()[\]]/;

// Per matched character: 1, +6 at a word start, +3 at the start of the text, +4 when it directly
// follows the previous match, minus GAP per skipped character (capped at MAX_GAP).
const GAP = 0.05;
const MAX_GAP = 3;

/** Score of `query` against `text`, or `null` when it is not a subsequence. Higher is better. */
export function fuzzyScore(query: string, text: string): number | null {
  const q = fold(query).replace(/\s+/g, "");
  if (q === "") return 0;
  const t = fold(text);
  const n = t.length;
  if (q.length > n) return null;

  // A greedy left-to-right choice can jump to a later word start and strand the rest of the query
  // ("atalhos" vs "Atalhos de teclado"), so take the best alignment over all positions instead:
  // row[k] = best score of the query so far with its last character matched at t[k]. O(|q|·|t|).
  const gain = (k: number): number =>
    1 + (k === 0 || SEPARATOR.test(t[k - 1] ?? "") ? 6 : 0) + (k === 0 ? 3 : 0);

  let row = new Float64Array(n).fill(-Infinity);
  for (let k = 0; k < n; k++) {
    if (t[k] === q[0]) row[k] = gain(k) - Math.min(MAX_GAP, k * GAP);
  }
  for (let i = 1; i < q.length; i++) {
    const next = new Float64Array(n).fill(-Infinity);
    // Over previous positions j <= k - 2 (a real gap), the penalty is min(MAX_GAP, (k-j-1)·GAP), so
    // the best predecessor is max(linear - k·GAP, capped - MAX_GAP) with two running maxima.
    let linear = -Infinity; // max of row[j] + (j + 1)·GAP
    let capped = -Infinity; // max of row[j]
    for (let k = i; k < n; k++) {
      const j = k - 2;
      if (j >= 0 && row[j] !== -Infinity) {
        linear = Math.max(linear, row[j]! + (j + 1) * GAP);
        capped = Math.max(capped, row[j]!);
      }
      if (t[k] !== q[i]) continue;
      const best = Math.max(row[k - 1]! + 4, linear - k * GAP, capped - MAX_GAP);
      if (best !== -Infinity) next[k] = best + gain(k);
    }
    row = next;
  }

  let score = -Infinity;
  for (let k = 0; k < n; k++) score = Math.max(score, row[k]!);
  if (score === -Infinity) return null;
  // Shorter texts with the same matches rank first.
  return score - n * 0.01;
}

export interface Rankable {
  /** Fields matched, with a weight each (e.g. the issue key counts double). */
  fields: ReadonlyArray<{ text: string; weight: number }>;
}

/** More than any score of letters in order, so the two groups never mix. */
const HELD = 10_000;

/** Words of `s` folded, one space between them: "ACME-142 — Ação" is "acme 142 acao". */
function words(s: string): string {
  return fold(s).split(SEPARATOR).filter(Boolean).join(" ");
}

/** Best weighted score over the fields of an item, or `null` when none matches. An item that
 *  holds the query in one stretch comes before any that only has its letters in order (AJU-05). */
export function rank(query: string, item: Rankable): number | null {
  const term = words(query);
  let best: number | null = null;
  for (const f of item.fields) {
    const s = fuzzyScore(query, f.text);
    if (s === null) continue;
    const total = s * f.weight + (term !== "" && words(f.text).includes(term) ? HELD : 0);
    if (best === null || total > best) best = total;
  }
  return best;
}
