/** A `**Key:** value` (or `**Key**: value`) header line. */
export const FIELD = /^\*\*[^*]+?(?::\*\*|\*\*:)/;

/** Removes the `**Key:** value` block after the title (same rule as quire-core's header
 *  parser), so it is shown once, as metadata chips (VIW-07), and not again as body text. */
export function stripHeader(md: string): string {
  return stripHeaderMapped(md).text;
}

/** `stripHeader`, plus the line mapping from the shown text back to the file (EDT-04). */
export function stripHeaderMapped(md: string): { text: string; mapLine: (line: number) => number } {
  const lines = md.split("\n");
  let i = 0;
  let sawTitle = false;
  while (i < lines.length) {
    const t = (lines[i] ?? "").trim();
    if (t === "" || (!sawTitle && t.startsWith("# "))) {
      if (t.startsWith("# ")) sawTitle = true;
      i++;
      continue;
    }
    break;
  }
  const start = i;
  while (i < lines.length && FIELD.test((lines[i] ?? "").trim())) i++;
  const removed = i - start;
  if (removed === 0) return { text: md, mapLine: (l) => l };
  return {
    text: [...lines.slice(0, start), ...lines.slice(i)].join("\n"),
    // Lines after the removed block moved up by `removed`.
    mapLine: (l) => (l > start ? l + removed : l),
  };
}

/** Keeps consecutive `**Key:** value` lines of the opening block on their own lines: Markdown
 *  would join them into one paragraph ("Repositório: … Data: … Status: …"). Only lines before
 *  the first `## ` and outside code fences get a hard break (`\` at the end), so the line count
 *  and every line number stay the same (RL-19). */
export function breakFieldLines(md: string): string {
  const lines = md.split("\n");
  let fence: string | null = null;
  let changed = false;
  for (let i = 0; i < lines.length - 1; i++) {
    const line = lines[i] ?? "";
    const t = line.trim();
    const open = /^(`{3,}|~{3,})/.exec(t);
    if (fence !== null) {
      if (t.startsWith(fence)) fence = null;
      continue;
    }
    if (open) {
      fence = open[1] ?? null;
      continue;
    }
    if (/^#{2,6}\s/.test(t)) break;
    if (!FIELD.test(t) || !FIELD.test((lines[i + 1] ?? "").trim())) continue;
    if (line.endsWith("\\") || line.endsWith("  ")) continue;
    lines[i] = `${line.replace(/\s+$/, "")}\\`;
    changed = true;
  }
  return changed ? lines.join("\n") : md;
}
