// The one way the copy preview reaches the system clipboard (CTX-04, CTX-08). Replaceable, so
// tests and screenshots never touch the real one.
export type ClipboardWriter = (text: string) => Promise<void>;

const system: ClipboardWriter = async (text) => {
  // Absent in a webview without a clipboard: reported like a refusal.
  if (typeof navigator.clipboard?.writeText !== "function") throw new Error("no clipboard");
  await navigator.clipboard.writeText(text);
};

let writer: ClipboardWriter = system;

/** Replaces the clipboard (tests, screenshot demos); `null` brings the system one back. */
export function setClipboardWriter(next: ClipboardWriter | null): void {
  writer = next ?? system;
}

/** Writes plain text. Rejects when the clipboard is unavailable or refuses. */
export function writeClipboard(text: string): Promise<void> {
  return writer(text);
}
