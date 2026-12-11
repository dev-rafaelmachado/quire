// `?demo=queueactions|queuenoseen|queueskipped|queueannounce|queuehover` (development builds only):
// the T32 row actions over the synthetic queue of `?demo=queue`, already in the state a screenshot
// needs.
// Nothing reaches the backend until the user acts; the state is set straight in the stores.
import type { QueueView } from "../../lib/ipc";
import { useSeen } from "../seen/store";
import { type FocusAfter, rowFingerprint, rowSubject, useQueueActions } from "./actions";
import { demoSource } from "./demo";
import { type GroupRow, rowsOf } from "./model";
import { setQueueSource, useQueue } from "./store";

export type QueueActionsDemo = "queueactions" | "queuenoseen" | "queueskipped" | "queueannounce" | "queuehover";

function find(view: QueueView, issue: string, kind: string): GroupRow | null {
  for (const g of view.groups) {
    if (g.issueKey !== issue) continue;
    const row = rowsOf(g).find((r) => (r.type === "diverged" ? "diverged" : r.kind) === kind);
    if (row) return row;
  }
  return null;
}

function focusOn(row: GroupRow): FocusAfter {
  return { ids: [row.id], empty: false };
}

/** Runs once the queue is on screen: the view's mount clears the announcements it finds. */
function whenShown(run: () => void, tries = 50): void {
  if (document.querySelector("[data-row]")) {
    run();
    return;
  }
  if (tries > 0) window.setTimeout(() => whenShown(run, tries - 1), 100);
}

/** Matches every `:hover` of the app's rules on `el` and its ancestors too, as a pointer resting
 *  on it would. WebKit matches `:hover` and `:focus-within` only in the active window, and a
 *  screenshot window never is, so the rules themselves are widened: the shot shows the real ones.
 *  Returns how many rules it widened; once is enough. */
export function pretendHover(el: HTMLElement): number {
  let widened = 0;
  const visit = (rules: CSSRuleList) => {
    for (const rule of Array.from(rules)) {
      if (rule instanceof CSSStyleRule && /(?<!\\):hover\b/.test(rule.selectorText) && !rule.selectorText.includes("data-demo-hover")) {
        rule.selectorText = rule.selectorText.replace(/(?<!\\):hover\b/g, ":is(:hover, [data-demo-hover])");
        widened += 1;
      }
      if ("cssRules" in rule) visit((rule as CSSGroupingRule).cssRules);
    }
  };
  for (const sheet of Array.from(document.styleSheets)) {
    try {
      visit(sheet.cssRules);
    } catch {
      // A sheet from another origin cannot be read; the app has none.
    }
  }
  for (let n: HTMLElement | null = el; n; n = n.parentElement) n.setAttribute("data-demo-hover", "");
  return widened;
}

/** `queueactions`: the first changed row focused, its actions shown. `queuenoseen`: the failed
 *  gate focused, with why it cannot be marked as seen announced. `queueskipped`: two rows skipped
 *  and "Pulados (2)" open, its first row focused. `queueannounce`: "Marcada como vista: …" with
 *  "Desfazer" in the live region, the row out of the queue. `queuehover`: the first row as under
 *  the pointer, its actions shown over its time (T23). */
export function startQueueActionsDemo(demo: QueueActionsDemo): void {
  setQueueSource(demoSource("queue"));
  void useQueue
    .getState()
    .load()
    .then(() =>
      whenShown(() => {
        const view = useQueue.getState().view;
        if (!view) return;
        const actions = useQueueActions.getState();
        const changed = find(view, "ACME-310", "changed");
        const gate = find(view, "ACME-101", "gate-failed");
        if (demo === "queuehover") {
          const first = document.querySelector<HTMLElement>("[data-row]");
          if (first) pretendHover(first);
        }
        if (demo === "queueactions" && changed) actions.focusLater(focusOn(changed));
        if (demo === "queuenoseen" && gate) {
          actions.explain(gate);
          actions.focusLater(focusOn(gate));
        }
        if (demo === "queueskipped") {
          const skipped = [find(view, "ACME-118", "blocked"), find(view, "ACME-207", "unreadable")].filter((r): r is GroupRow => r !== null);
          const [first] = skipped;
          if (!first) return;
          for (const row of skipped) actions.skip(row, focusOn(row));
          useQueueActions.setState({ skippedOpen: true, skips: Object.fromEntries(skipped.map((r) => [r.id, rowFingerprint(r)])) });
          actions.focusLater(focusOn(first));
        }
        if (demo === "queueannounce" && changed) {
          useQueueActions.setState({ pending: { [changed.id]: true }, lastSeen: changed.id, said: null });
          useSeen.setState({ message: { kind: "done", bulk: { action: "allSeen", token: 0, changed: 1, unavailable: 0 }, subject: rowSubject(changed) } });
        }
      }),
    );
}
