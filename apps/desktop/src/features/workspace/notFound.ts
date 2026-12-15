// The banner "Nenhuma spec encontrada para …" (CLI-01, CLI-02) leaves at the first of these events,
// never with time (FIL-04): the reader closes it, navigates, the queue changes, or a new request to
// open arrives. The other notices of the same strip keep their own rules.
import { commands, events, type QueueView } from "../../lib/ipc";
import { NO_FILTER } from "../queue/model";
import { useQueueActions } from "../queue/actions";
import { useCompare } from "../history/compare";
import { useNavigation } from "../navigation/store";
import { useSearch } from "../search/store";
import { displayed } from "../spec-view/labels";
import { useSpecView } from "../spec-view/store";
import { useWorkspace } from "./store";

let stop: (() => void) | null = null;

/** What the queue says, without what changes on every computation (its number and its time). */
const said = (q: QueueView): string => JSON.stringify([q.total, q.groups, q.waiting, q.unrecognized]);

const askQueue = (): Promise<string | null> =>
  commands.triageQueue(NO_FILTER).then(
    (q) => (q ? said(q) : null),
    () => null,
  );

/** Calls `changed` when an answer of the queue differs from the one at the start. The core emits
 *  the event after every scan, also when nothing changed, so the event alone is not a change. */
function watchQueue(changed: () => void): () => void {
  let live = true;
  let unlisten: (() => void) | null = null;
  let base: string | null = null;
  const compare = async () => {
    const now = await askQueue();
    if (!live || now === null) return;
    if (base === null) base = now;
    else if (now !== base) changed();
  };
  // One question at a time, in order, so the first answer is always the base.
  let last = compare();
  void events.triageChanged
    .listen(() => {
      last = last.then(compare);
    })
    .then((fn) => {
      if (live) unlisten = fn;
      else fn();
    });
  return () => {
    live = false;
    unlisten?.();
  };
}

/** Shows the banner and starts to wait for the event that ends it. */
export function showNotFound(text: string): void {
  dropNotFound();
  useSpecView.setState({ notice: text });
  const offs = [
    useSpecView.subscribe((s, prev) => {
      // Closed, or another notice took the strip.
      if (s.notice !== text) return end();
      // Another tab, file or copy of the open spec; a spec that is still loading is not a move.
      if (s.specId !== prev.specId) return;
      const tab = s.tab !== null && prev.tab !== null && s.tab !== prev.tab;
      const file = s.file !== null && prev.file !== null && s.file !== prev.file;
      const copy = s.detail !== null && prev.detail !== null && displayed(s.detail)?.id !== displayed(prev.detail)?.id;
      if (tab || file || copy) dropNotFound();
    }),
    useWorkspace.subscribe((s, prev) => {
      if (s.selectedSpecId !== prev.selectedSpecId || s.prefsOpen !== prev.prefsOpen) dropNotFound();
    }),
    useNavigation.subscribe((s, prev) => {
      if (s.back !== prev.back || s.forward !== prev.forward) dropNotFound();
    }),
    useSearch.subscribe((s, prev) => {
      if (s.open !== prev.open) dropNotFound();
    }),
    useCompare.subscribe((s, prev) => {
      if (s.open !== prev.open) dropNotFound();
    }),
    useQueueActions.subscribe((s, prev) => {
      if (s.skips !== prev.skips) dropNotFound();
    }),
    watchQueue(dropNotFound),
  ];
  const end = () => {
    for (const off of offs) off();
    if (stop === drop) stop = null;
  };
  const drop = () => {
    end();
    if (useSpecView.getState().notice === text) useSpecView.setState({ notice: null });
  };
  stop = drop;
}

/** Takes the banner away, if it is there; any other notice stays. */
export function dropNotFound(): void {
  stop?.();
}
