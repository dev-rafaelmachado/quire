/** Room for the project (or branch) beside a palette title, in characters (RL-17). */
export const PLACE_MAX = 20;

/** `text` cut to at most `max` characters with an ellipsis in the middle, so both ends of a long
 *  project or branch name stay readable ("acme_gateway_…_monorepo"). Counted by code point, so a
 *  character outside the BMP is never split. */
export function middleEllipsis(text: string, max = PLACE_MAX): string {
  const chars = Array.from(text);
  if (chars.length <= max) return text;
  const keep = Math.max(0, max - 1);
  const head = Math.ceil(keep / 2);
  const tail = keep - head;
  return `${chars.slice(0, head).join("")}…${tail > 0 ? chars.slice(-tail).join("") : ""}`;
}
