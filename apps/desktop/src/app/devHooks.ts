// Screenshot demos and measurements, for development builds only. Every import of this module
// sits behind `import.meta.env.DEV`, so production bundles never contain it. Demos change the
// UI state in memory only: nothing reaches the backend and nothing is written.
import { currentEditor } from "../features/editor/EditorPane";
import type { EditorHandle } from "../features/editor/codemirror";
import { useEditor } from "../features/editor/store";
import { useConflict } from "../features/conflict/store";
import { useCopyContext } from "../features/copy-context/store";
import { useExport } from "../features/export/store";
import { setContentSource, useContent } from "../features/palette/content";
import { useCompare } from "../features/history/compare";
import { useHistory } from "../features/history/store";
import { displayed } from "../features/spec-view/labels";
import { useProblems } from "../features/problems/store";
import { useReferences } from "../features/references/store";
import { type DiffView, useChanged } from "../features/seen/changes";
import { useSeen } from "../features/seen/store";
import { OTHERS, useSpecView } from "../features/spec-view/store";
import { openSheet } from "../features/shortcuts/store";
import { holdSpecStatus, useSpecStatus } from "../features/spec-status/store";
import { useWorkspace } from "../features/workspace/store";
import { holdLogs, useLogs } from "../features/logs-view/store";
import { defaultExpanded, phaseKey } from "../features/tasks-view/model";
import { useTasks } from "../features/tasks-view/store";
import { guard, useUnsaved } from "../features/unsaved/store";
import { setClipboardWriter } from "../lib/clipboard";
import { devParam } from "../lib/devParams";
import { t } from "../lib/i18n";
import { commands, type CopyChanged, type ExternalLink, type SpecStatus, type TasksView } from "../lib/ipc";
import { buildDoc, outline, toHast } from "../lib/markdown/pipeline";
import { setWindowTitle } from "../lib/window";
import { setZoom } from "./zoom";

/** A failed save shown in memory only (nothing is written): the file is read-only. */
const READ_ONLY = { code: "write_read_only", message: "" } as const;

/** Called once the editor is mounted: `?demo=unsaved|unsavedfail|savefail` and `?bench=type|preview`. */
export function onEditorReady(h: EditorHandle, mountedAt: number): void {
  const demo = devParam("demo");
  if (demo === "unsaved" || demo === "unsavedfail" || demo === "savefail") {
    h.view.dispatch({ changes: { from: h.view.state.doc.length, insert: "\nRascunho ainda não salvo.\n" } });
    if (demo === "savefail") setTimeout(() => useEditor.setState({ error: READ_ONLY }), 300);
    else guard(() => undefined);
    if (demo === "unsavedfail") setTimeout(() => useUnsaved.setState({ error: READ_ONLY }), 300);
  }
  const bench = devParam("bench");
  if (bench === "type" || bench === "preview") {
    const t0 = performance.now();
    void import("../features/editor/bench").then(({ typingBenchmark }) =>
      typingBenchmark(h.view, (r) => setWindowTitle(`${r} open=${(t0 - mountedAt).toFixed(0)}`)),
    );
  }
}

/** `?uses=<ID>`: opens "Referenciado em" for a requirement once the spec is on screen. */
function usesHook(): void {
  const key = devParam("uses");
  if (!key) return;
  const unsubscribe = useSpecView.subscribe((s) => {
    if (!s.detail || s.doc === null) return;
    unsubscribe();
    void useReferences.getState().showUses("requirement", key);
  });
}

/** `?problems=1`: opens the problems panel once the spec is on screen. */
function problemsHook(): void {
  if (devParam("problems") === null) return;
  const unsubscribe = useSpecView.subscribe((s) => {
    if (!s.detail || s.doc === null) return;
    unsubscribe();
    useProblems.getState().setOpen(true);
  });
}

/** `?history=1` opens the history once the spec is on screen; `?commit=<hash>` opens a commit. */
function historyHook(): void {
  const history = devParam("history");
  const hash = devParam("commit");
  if (history === null && hash === null) return;
  const unsubscribe = useSpecView.subscribe((s) => {
    if (!s.detail || s.doc === null) return;
    const id = displayed(s.detail)?.id;
    if (id === undefined) return;
    unsubscribe();
    // After the tab settles: a tab change closes the history.
    setTimeout(() => void (hash ? useHistory.getState().openCommit(id, hash) : useHistory.getState().show(id)), 300);
  });
}

/** `?compare=1`: compares the open copy with the first one that diverges. */
function compareHook(): void {
  if (devParam("compare") === null) return;
  const unsubscribe = useSpecView.subscribe((s) => {
    if (!s.detail || s.doc === null) return;
    const shown = displayed(s.detail);
    const other = s.detail.spec.instances.find((i) => shown && i.contentHash !== shown.contentHash);
    if (!shown || !other) return;
    unsubscribe();
    const specId = s.detail.spec.id;
    setTimeout(() => void useCompare.getState().show(specId, shown, other), 300);
  });
}

/** `?export=1` opens the export dialog once the spec is on screen; `?export=pdf|html` also runs it. */
function exportHook(): void {
  const mode = devParam("export");
  if (mode === null) return;
  const unsubscribe = useSpecView.subscribe((s) => {
    if (!s.detail || s.doc === null) return;
    const detail = s.detail;
    unsubscribe();
    setTimeout(() => {
      useExport.getState().show(detail);
      if (mode === "pdf" || mode === "html") setTimeout(() => void useExport.getState().run(mode), 300);
    }, 300);
  });
}

/** `?demo=scanfail|indexbusy|scanpanic|storagefull`: a failed scan round (`indexbusy`: the
 *  index locked by another connection, T30) or local-state write in the status bar (C1,
 *  USR-08), kept in memory while the demo runs; nothing reaches the backend. */
function statusHook(): void {
  const demo = devParam("demo");
  const pretend =
    demo === "scanfail"
      ? { watch: { code: "scan_failed", message: "sqlite: disk I/O error" } }
      : demo === "indexbusy"
        ? { watch: { code: "index_busy", message: "index busy: database is locked" } }
        : demo === "scanpanic"
          ? { watch: { code: "scan_panicked", message: "" } }
          : demo === "storagefull"
            ? { storage: { code: "user_state_full", message: "" } }
            : null;
  if (pretend === null) return;
  const apply = (s: ReturnType<typeof useWorkspace.getState>) => {
    if ("storage" in pretend) {
      if (s.storage === null) useWorkspace.setState({ storage: pretend.storage });
      return;
    }
    // A later healthy round would clear it: put it back on every update.
    const watch = s.watch ?? { repos: 1, native: 1, polled: 0, pollIntervalMs: 0, fallbacks: [], refused: [], error: null };
    if (watch.error === null) useWorkspace.setState({ watch: { ...watch, error: pretend.watch } });
    // The sidebar footer names the same failure from the last scan's progress.
    if (demo === "indexbusy" && s.scan?.code !== "index_busy") {
      const found = s.scan?.found ?? 0;
      useWorkspace.setState({
        scan: { phase: "failed", found, processed: 0, total: 0, errors: [], message: pretend.watch.message, code: "index_busy" },
      });
    }
  };
  apply(useWorkspace.getState());
  useWorkspace.subscribe(apply);
}

/** `?click=<CSS selector>`: clicks a control once the spec is on screen and the window has kept
 *  its size for 2 s, for shots of an open panel, drawer or menu (for example
 *  `button[aria-keyshortcuts="Control+B"]`). Clicking before the screenshot script resizes the
 *  window would toggle a docked column instead, and that choice is saved. */
function clickHook(): void {
  const selector = devParam("click");
  if (!selector) return;
  const unsubscribe = useSpecView.subscribe((s) => {
    if (!s.detail || s.doc === null) return;
    unsubscribe();
    let timer = 0;
    const arm = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        window.removeEventListener("resize", arm);
        document.querySelector<HTMLElement>(selector)?.click();
      }, 2000);
    };
    window.addEventListener("resize", arm);
    arm();
  });
}

/** `?focus=<CSS selector>`: like `?click=`, but moves the focus there without a pointer, so the
 *  shot shows the keyboard focus ring (for example `[data-sidebar-item][aria-current]`). */
function focusHook(): void {
  const selector = devParam("focus");
  if (!selector) return;
  const unsubscribe = useSpecView.subscribe((s) => {
    if (!s.detail || s.doc === null) return;
    unsubscribe();
    let timer = 0;
    const arm = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        window.removeEventListener("resize", arm);
        document.querySelector<HTMLElement>(selector)?.focus({ focusVisible: true } as FocusOptions);
      }, 2000);
    };
    window.addEventListener("resize", arm);
    arm();
  });
}

/** `?demo=seenundo|seenfail|seennewer`: the bar after "Marcar tudo como visto" with its
 *  "Desfazer", a failed write of the marks (SEEN-07, SEEN-08), and the "nova versão" notice of an
 *  open pair (SEEN-02). In memory only: "Desfazer" in the demo reaches the backend with a token it
 *  does not know, so it reports that the undo is gone. */
function seenHook(): void {
  const demo = devParam("demo");
  if (demo !== "seenundo" && demo !== "seenfail" && demo !== "seennewer") return;
  const unsubscribe = useSpecView.subscribe((s) => {
    if (!s.detail || s.doc === null || s.file === null) return;
    const id = displayed(s.detail)?.id;
    if (id === undefined) return;
    const name = s.file;
    unsubscribe();
    // After the spec settles: opening a spec clears the seen notices.
    setTimeout(() => {
      if (demo === "seenundo") {
        useSeen.setState({ message: { kind: "done", bulk: { action: "allSeen", token: 0, changed: 7, unavailable: 1 } } });
      } else if (demo === "seenfail") {
        useSeen.setState({ message: { kind: "failed", error: { code: "user_state_full", message: "" } } });
      } else {
        const pair = { instanceId: id, name, info: { baseHash: "10-demo", currentHash: "12-demo", base: true, newer: true } };
        useSeen.setState({ pair, newerDismissed: false });
        // The real mark of the file on screen has no pair: put the demo one back.
        useSeen.subscribe((seen) => {
          if (seen.pair === null && !seen.newerDismissed) useSeen.setState({ pair });
        });
      }
    }, 600);
  });
}

const CHANGED_DEMOS = ["changed", "changed-diff", "changed-nodiff", "changed-unshown", "changed-same", "changed-error", "changed-loading"] as const;
type ChangedDemo = (typeof CHANGED_DEMOS)[number];

const BEFORE = "# Demo\n\n## Problema\n\nO relatório leva 40 s para abrir.\n\n## Critérios\n\n- DEM-01: abre em até 2 s.\n";
const AFTER = "# Demo\n\n## Problema\n\nO relatório leva 40 s para abrir em contas grandes.\n\n## Critérios\n\n- DEM-01: abre em até 2 s.\n- DEM-02: mostra o progresso enquanto carrega.\n";

/** The view of a `?demo=changed-*`, in memory (CHG-02..CHG-05). */
function changedView(demo: ChangedDemo, instanceId: number, name: string, seenAt: number): DiffView | null {
  const base: DiffView = { instanceId, name, loading: false, result: null, error: null };
  switch (demo) {
    case "changed-diff":
      return { ...base, result: { kind: "ready", before: BEFORE, after: AFTER, seenAt, fromPair: false, newer: false } };
    case "changed-nodiff":
      return { ...base, result: { kind: "unavailable", reason: "evicted", seenAt } };
    case "changed-unshown":
      return { ...base, result: { kind: "unavailable", reason: "unshown", seenAt } };
    case "changed-same":
      return { ...base, result: { kind: "same", seenAt } };
    case "changed-error":
      // A real failure of the comparison: the local state could not be read (T29r5).
      return { ...base, error: { code: "user_state_denied", message: "local state: cannot read seen.sqlite: no permission" } };
    case "changed-loading":
      return { ...base, loading: true };
    case "changed":
      return null;
  }
}

/** `?demo=changed` and `?demo=changed-diff|nodiff|unshown|same|error|loading`: "alterada" on the
 *  open file, on tasks.md and on another spec of the list, and the "Ver o que mudou" view in one
 *  of its states. In memory only; the real summary that arrives later is replaced again. */
function changedHook(): void {
  const demo = devParam("demo");
  if (!CHANGED_DEMOS.some((d) => d === demo)) return;
  const which = demo as ChangedDemo;
  const unsubscribe = useSpecView.subscribe((s) => {
    if (!s.detail || s.doc === null || s.file === null) return;
    const copy = displayed(s.detail);
    if (!copy) return;
    const name = s.file;
    unsubscribe();
    const now = Date.now();
    const seenAt = now - 3 * 3600_000;
    const files = [...new Set([name, "tasks.md"])].map((n, i) => ({ name: n, seenAt, changedAt: now - (12 + i * 30) * 60_000, missing: null }));
    const summary: Record<number, CopyChanged> = { [copy.id]: { instanceId: copy.id, specId: s.detail.spec.id, files, changedAt: now - 12 * 60_000, seenAt } };
    const other = useWorkspace
      .getState()
      .projects.flatMap((p) => p.specs)
      .find((spec) => spec.id !== s.detail?.spec.id && spec.instances.length > 0);
    const otherCopy = other?.instances[other.defaultIndex] ?? other?.instances[0];
    if (other && otherCopy) summary[otherCopy.id] = { instanceId: otherCopy.id, specId: other.id, files: [{ name: "spec.md", seenAt, changedAt: now - 2 * 86_400_000, missing: "evicted" }], changedAt: now - 2 * 86_400_000, seenAt };
    const apply = () => {
      if (!useChanged.getState().byInstance[copy.id]) useChanged.setState({ byInstance: summary });
    };
    // After the spec settles: opening a copy closes the view.
    setTimeout(() => {
      apply();
      useChanged.subscribe(apply);
      const view = changedView(which, copy.id, name, seenAt);
      if (view) useChanged.setState({ view });
    }, 600);
  });
}

/** `?demo=queue|queuepartial|queueempty|queueroot|queueloading`: the "Precisa de mim" home screen
 *  fed by a synthetic queue in memory (A2b): a failed gate, an unreadable file, a blocker, tasks
 *  awaiting a person, copies diverging across worktrees, a task done without a gate; `queuepartial`
 *  adds an unreadable root, `queueempty` a verified empty queue, `queueroot` no readable root, and
 *  `queueloading` keeps the queue being built (skeleton cards and the specs found so far). */
function queueHook(): void {
  const demo = devParam("demo");
  if (demo !== "queue" && demo !== "queuepartial" && demo !== "queueempty" && demo !== "queueroot" && demo !== "queueloading") return;
  void Promise.all([import("../features/queue/demo"), import("../features/queue/store")]).then(([{ demoSource, holdQueueLoading }, { setQueueSource, useQueue }]) => {
    if (demo === "queueloading") {
      holdQueueLoading();
      return;
    }
    setQueueSource(demoSource(demo));
    void useQueue.getState().load();
  });
}

/** `?demo=queueactions|queuenoseen|queueskipped|queueannounce|queuehover`: the queue of
 *  `?demo=queue` with the T32 row actions in view: a changed row focused (actions shown), the
 *  failed gate focused with why it cannot be marked as seen, "Pulados (2)" open, "Marcada como
 *  vista: …", and the first row as under the pointer (its actions shown in an inactive window). */
function queueActionsHook(): void {
  const demo = devParam("demo");
  if (demo !== "queueactions" && demo !== "queuenoseen" && demo !== "queueskipped" && demo !== "queueannounce" && demo !== "queuehover") return;
  void import("../features/queue/actionsDemo").then(({ startQueueActionsDemo }) => startQueueActionsDemo(demo));
}

/** `?demo=resume|resume-empty|resume-gone`: "Continuar" and the recents above the queue, fed by
 *  synthetic data in memory (A2c): eight recents; none ("Ainda não há recentes"); or a last spec
 *  whose copy is gone, with the other copies of the same spec offered. The queue below is the
 *  synthetic one of `?demo=queue` (empty with no recents). */
function resumeHook(): void {
  const demo = devParam("demo");
  if (demo !== "resume" && demo !== "resume-empty" && demo !== "resume-gone") return;
  void Promise.all([import("../features/resume/demo"), import("../features/resume/store"), import("../features/queue/demo"), import("../features/queue/store")]).then(
    ([resume, { cancelRestore, setResumeSource, useResume }, queue, { setQueueSource, useQueue }]) => {
      // The demo answers at once: the home screen, whatever "Ao abrir" says on this machine.
      cancelRestore();
      setResumeSource(resume.demoSource(demo));
      setQueueSource(queue.demoSource(demo === "resume-empty" ? "queueempty" : "queue"));
      void useResume.getState().load();
      void useQueue.getState().load();
    },
  );
}

/** `?zoom=150`: the app at that zoom (80 to 200 in steps of 10; any other value is 100%) for
 *  screenshots, e.g. 960x600 at 150% for the drawer of B7. Applied to the webview but never
 *  written to navigation.json, with no notice; the saved zoom is left alone. A shortcut pressed
 *  afterwards is a real change and is saved. */
function zoomHook(): void {
  const value = devParam("zoom");
  if (value === null) return;
  setZoom(Number(value), { save: false });
}

const STATUS_DEMOS = ["statusloading", "statuserror", "statusnotasks", "statusnogates", "statusgatesunreadable", "statuslintunavailable", "statusalldone"] as const;

/** The synthetic status of a `?demo=status*`: 5 of 9 tasks, the last gate failed. */
function demoStatus(demo: Exclude<(typeof STATUS_DEMOS)[number], "statusloading" | "statuserror">): SpecStatus {
  const status: SpecStatus = {
    tasks: { kind: "read", done: 5, total: 9, next: { id: "T6", title: "Medir o limite por cliente no acme_gateway", line: 42 } },
    gate: {
      kind: "read",
      runs: 4,
      last: { line: 4, outcome: "failed", ts: "2026-11-30T10:00:00-03:00", level: "build", head: "0f3c2a9e5b7d41c8a6e2f90b1d3c5e7a9b0c2d4e", cmd: "cargo test", status: "fail" },
    },
  };
  if (demo === "statusnotasks") status.tasks = { kind: "missing" };
  if (demo === "statusnogates") status.gate = { kind: "missing" };
  if (demo === "statusgatesunreadable") status.gate = { kind: "unreadable", reason: "permissão negada" };
  if (demo === "statusalldone") status.tasks = { kind: "read", done: 9, total: 9, next: null };
  return status;
}

/** `?demo=statusloading|statuserror|statusnotasks|statusnogates|statusgatesunreadable|statuslintunavailable|statusalldone`:
 *  the status strip of the open spec in each state (BAR-01..BAR-04), in memory. `statuserror`
 *  is the whole status call failing (the index busy): "estado indisponível" for the tasks and
 *  the gate, with the problem count, which comes on its own, still there (BAR-04, T23). The strip is
 *  held afterwards, so a live reload does not replace the demo. */
function specStatusHook(): void {
  const demo = devParam("demo");
  const which = STATUS_DEMOS.find((d) => d === demo);
  if (!which) return;
  const unsubscribe = useSpecView.subscribe((s) => {
    if (!s.detail || s.doc === null) return;
    const id = displayed(s.detail)?.id;
    if (id === undefined) return;
    unsubscribe();
    // After the real first answers, so they do not replace the demo.
    setTimeout(() => {
      holdSpecStatus();
      if (which === "statusloading") {
        useSpecStatus.setState({ instanceId: id, status: null, error: null });
        useProblems.setState({ instanceId: id, report: null, error: null });
        return;
      }
      if (which === "statuserror") {
        useSpecStatus.setState({ instanceId: id, status: null, error: { code: "index_busy", message: "index busy: database is locked" } });
        useProblems.setState({ instanceId: id, report: { problems: [], warnings: [], files: [], errorCount: 1, warningCount: 2 }, error: null });
        return;
      }
      useSpecStatus.setState({ instanceId: id, status: demoStatus(which), error: null });
      useProblems.setState(
        which === "statuslintunavailable"
          ? { instanceId: id, report: null, error: { code: "index_busy", message: "" } }
          : { instanceId: id, report: { problems: [], warnings: [], files: [], errorCount: 1, warningCount: 2 }, error: null },
      );
    }, 600);
  });
}

const TASKS_DEMOS = ["tasksloading", "taskserror", "tasksempty", "tasksalldone", "tasksnotes", "tasksnarrow", "tasksgatesunreadable", "gatesloading", "gateserror"] as const;
type TasksDemo = (typeof TASKS_DEMOS)[number];

/** A read failure in memory: what an unreadable file would answer. */
const DEMO_IO = { code: "io", message: "Permission denied (os error 13)" } as const;

/** Synthetic notes, one per category, put on the first pending (or last) tasks of the view. */
const DEMO_NOTES = [
  { note: "gate passou, aguardando revisão visual do relatório do acme_billing", category: "review" },
  { note: "bloqueada: o acme_gateway ainda não publicou o contrato do endpoint", category: "blocked" },
  { note: "esperando a pipeline noturna do acme_lab", category: "ci" },
] as const;

function demoTasks(demo: TasksDemo, view: TasksView): TasksView {
  if (demo === "tasksempty") return { ...view, phases: [], details: [], done: 0, total: 0, next: null };
  if (demo === "tasksalldone") {
    const phases = view.phases.map((p) => ({ ...p, tasks: p.tasks.map((x) => ({ ...x, done: true, note: null, notes: [], category: null })), done: p.total, state: "complete" as const }));
    return { ...view, phases, done: view.total, next: null };
  }
  // tasksnotes: notes on up to three tasks, the next one first.
  const all = view.phases.flatMap((p) => p.tasks);
  const pending = all.filter((x) => !x.done);
  const targets = new Map((pending.length > 0 ? pending : all.slice(-3)).slice(0, 3).map((x, i) => [x.id, DEMO_NOTES[i]!] as const));
  const phases = view.phases.map((p) => ({
    ...p,
    tasks: p.tasks.map((x) => {
      const n = targets.get(x.id);
      return n ? { ...x, note: n.note, notes: [n.note], category: n.category } : x;
    }),
  }));
  return { ...view, phases };
}

/** Runs `fn` once a spec is open, with its displayed copy; any tab, markdown or not. */
function whenSpec(fn: (detail: NonNullable<ReturnType<typeof useSpecView.getState>["detail"]>, id: number) => void): void {
  const check = (s: ReturnType<typeof useSpecView.getState>) => {
    const id = s.detail ? displayed(s.detail)?.id : undefined;
    if (!s.detail || id === undefined) return false;
    fn(s.detail, id);
    return true;
  };
  if (check(useSpecView.getState())) return;
  const unsubscribe = useSpecView.subscribe((s) => {
    if (check(s)) unsubscribe();
  });
}

/** `?demo=tasksloading|taskserror|tasksempty|tasksalldone|tasksnotes|tasksnarrow|tasksgatesunreadable`
 *  (with `&tab=tasks.md`) and `?demo=gatesloading|gateserror` (with `&tab=gates.jsonl`): the
 *  tasks and gates tabs in the states the fixtures cannot show (T17, TSK-01, TSK-02, TSK-06), in
 *  memory: the tasks skeleton; a read failure with "Tentar de novo"; a tasks.md with no task;
 *  every task done (the summary); notes on three tasks (title first, RL-01); the task list
 *  capped at 480 px so the gate is the icon of a narrow card; unreadable gates beside the tasks;
 *  the gates skeleton and an unreadable gates.jsonl. A live reload or "Tentar de novo" brings the
 *  real data back to the tasks; the gates demos hold until "Tentar de novo" (T23): gates.jsonl is
 *  not markdown, so they cannot wait for a doc, and the real read would replace them. */
function tasksHook(): void {
  const demo = devParam("demo");
  const which = TASKS_DEMOS.find((d) => d === demo);
  if (!which) return;
  if (which === "tasksnarrow") {
    const style = document.createElement("style");
    style.textContent = "[data-tasks-list] > div { max-width: 480px; margin-inline: 0; }";
    document.head.append(style);
    return;
  }
  if (which === "gatesloading" || which === "gateserror") {
    whenSpec((detail, id) => {
      holdLogs();
      const files = { gates: true, lessons: detail.tabs.includes("lessons.jsonl") };
      if (which === "gatesloading") useLogs.setState({ instanceId: id, files, gates: null, loading: true, gatesError: null });
      else useLogs.setState({ instanceId: id, files, gates: null, loading: false, gatesError: DEMO_IO });
    });
    return;
  }
  const unsubscribe = useSpecView.subscribe((s) => {
    if (!s.detail || s.doc === null) return;
    const id = displayed(s.detail)?.id;
    if (id === undefined) return;
    unsubscribe();
    // After the real first answers, so they do not replace the demo.
    setTimeout(() => {
      if (which === "tasksloading") useTasks.setState({ instanceId: id, view: null, loading: true, error: null, selected: null });
      else if (which === "taskserror") useTasks.setState({ instanceId: id, view: null, loading: false, error: DEMO_IO, selected: null });
      else if (which === "tasksgatesunreadable") useTasks.setState({ gates: [], gatesError: DEMO_IO });
      else {
        const view = useTasks.getState().view;
        if (!view) return;
        const next = demoTasks(which, view);
        // The notes show on every phase; all done keeps the rule of TSK-05 (complete phases closed).
        if (which === "tasksnotes") useTasks.setState({ view: next, expanded: new Set(next.phases.map((p, i) => phaseKey(p, i))) });
        else useTasks.setState({ view: next, selected: next.next, expanded: defaultExpanded(next.phases) });
      }
    }, 1200);
  });
}

/** `?demo=palette-indexing|palette-error|palette-loading|palette-gone`, with `?palette=<text>`
 *  (B2, FND-04, FND-05): the palette while the index is updating (the scan held at "indexing";
 *  the answers are the real ones), its content search failing (index busy), still waiting, or
 *  a result that was gone when opened. In memory only; nothing reaches the backend but `search`. */
function paletteHook(): void {
  const demo = devParam("demo");
  if (demo === "palette-indexing") {
    const apply = (s: ReturnType<typeof useWorkspace.getState>) => {
      if (s.scan?.phase === "indexing") return;
      const found = s.scan?.found ?? 12;
      useWorkspace.setState({ scan: { phase: "indexing", found, processed: Math.ceil(found / 2), total: found, errors: [], message: null, code: null } });
    };
    apply(useWorkspace.getState());
    useWorkspace.subscribe(apply);
  } else if (demo === "palette-error") {
    setContentSource({ search: () => Promise.reject({ code: "index_busy", message: "index busy: database is locked" }) });
  } else if (demo === "palette-loading") {
    setContentSource({ search: () => new Promise(() => undefined) });
  } else if (demo === "palette-gone") {
    let shown = false;
    setContentSource({
      search: async (text) => {
        const results = await commands.search({ text, projectId: null, file: null, specId: null });
        if (!shown) {
          shown = true;
          setTimeout(() => useContent.getState().setNotice({ kind: "gone" }), 0);
        }
        return results;
      },
    });
  }
}

const EXTERNAL_DEMOS = ["external", "external-read", "external-edit", "external-changed", "external-refused", "external-broken", "export-omitted"] as const;
type ExternalDemo = (typeof EXTERNAL_DEMOS)[number];
const EXTERNAL_TEXT = "# Notas compartilhadas\n\nArquivo fictício fora da worktree, aberto pelo link notas-externas.md.\n\n- Estornos parciais seguem a regra BILL-40.\n";

/** The link panel of a `?demo=external-*`, in memory (C4b). */
function demoLink(demo: ExternalDemo, folder: string): ExternalLink {
  const broken = demo === "external-broken";
  const name = broken ? "link-quebrado.md" : "notas-externas.md";
  const moved = demo === "external-changed" || demo === "external-refused";
  return {
    name,
    origin: `.specs/features/${folder}/${name}`,
    written: broken ? "../../../../../shared/acme_shared/nao-existe.md" : `../../../../../shared/acme_shared/${moved ? "outras-notas.md" : "notas-compartilhadas.md"}`,
    state: broken ? "broken" : "external",
    destination: broken ? null : `/home/dev/acme/shared/acme_shared/${moved ? "outras-notas.md" : "notas-compartilhadas.md"}`,
    token: broken ? null : "demo",
    access: demo === "external-read" ? "read" : demo === "external-edit" ? "edit" : null,
    changed: moved,
    editable: !broken,
  };
}

/** `?demo=external|external-read|external-edit|external-changed|external-refused|external-broken`:
 *  the panel of a link out of the worktree in each state, and `?demo=export-omitted` the export
 *  notice with the images left out (C4b, SCU-01..SCU-04). In memory only: nothing out of the
 *  worktree is read, and the backend grants nothing (a click on the panel asks it for real and
 *  is refused, as SCU-05 wants). With the fixtures, `?open=bill-40-refunds&tab=notas-externas.md`
 *  shows the real flow instead. */
function externalHook(): void {
  const demo = devParam("demo");
  const which = EXTERNAL_DEMOS.find((d) => d === demo);
  if (!which) return;
  const unsubscribe = useSpecView.subscribe((s) => {
    if (!s.detail || s.file === null) return;
    const detail = s.detail;
    const id = displayed(detail)?.id;
    if (id === undefined) return;
    unsubscribe();
    setTimeout(() => {
      if (which === "export-omitted") {
        useExport.getState().show(detail);
        useExport.setState({
          phase: "done",
          saved: "bill-40-refunds.html",
          omitted: [
            { file: "anexos.md", image: "diagrama-externo.png", reason: "outside" },
            { file: "anexos.md", image: "imagem-quebrada.png", reason: "broken" },
          ],
        });
        return;
      }
      const link = demoLink(which, detail.spec.folder);
      const excluded = detail.excluded.some((e) => e.name === link.name)
        ? detail.excluded
        : [...detail.excluded, { name: link.name, reason: link.state === "broken" ? ("broken" as const) : ("outside" as const) }];
      const open = link.access !== null;
      const doc = open ? buildDoc(toHast(EXTERNAL_TEXT)) : null;
      useSpecView.setState({
        detail: { ...detail, excluded },
        tab: OTHERS,
        file: link.name,
        link,
        linkError: which === "external-refused" ? { code: "external_changed", message: "" } : null,
        error: null,
        content: open ? { name: link.name, kind: "markdown", size: EXTERNAL_TEXT.length, text: EXTERNAL_TEXT, large: false, fingerprint: "demo" } : null,
        doc,
        outline: doc ? outline(doc) : [],
      });
      // After the editor's own load of the file (refused by the backend: nothing was granted).
      if (which === "external-read") {
        setTimeout(() => {
          const buffer = useEditor.getState().buffer;
          if (buffer) useEditor.setState({ buffer: { ...buffer, locked: { code: "edit_external", message: "" } }, mode: "read" });
        }, 300);
      }
      if (which === "external-edit") {
        setTimeout(() => {
          const format = { eol: "lf" as const, mixed: false, bom: false, finalNewline: true };
          useEditor.getState().seed(id, { name: link.name, text: EXTERNAL_TEXT, format, fingerprint: "demo", locked: null, readOnly: false });
        }, 300);
      }
    }, 600);
  });
}

const CONTEXT_DEMOS = ["copied", "copyrefused", "copystale", "copyfail"] as const;

/** `?context=spec|task` (the task with `&tab=tasks.md`): the preview of "Copiar contexto" (SKI-44)
 *  with the real text, opened by its own button. With `&demo=copied|copyrefused|copystale|copyfail`
 *  it goes on to that state: "Copiar" with a clipboard that only pretends to take (or refuse) the
 *  text, the source changed, or a text that could not be built. The system clipboard is never
 *  written. */
function contextHook(): void {
  const kind = devParam("context");
  if (kind !== "spec" && kind !== "task") return;
  const demo = CONTEXT_DEMOS.find((d) => d === devParam("demo"));
  if (demo === "copied") setClipboardWriter(() => Promise.resolve());
  if (demo === "copyrefused") setClipboardWriter(() => Promise.reject(new Error("demo")));
  whenSettled(() => {
    document.querySelector<HTMLElement>(`[data-copy-context="${kind}"]`)?.click();
    if (!demo) return;
    const unsubscribe = useCopyContext.subscribe((s) => {
      if (s.phase !== "ready") return;
      unsubscribe();
      if (demo === "copystale") useCopyContext.setState({ stale: true });
      else if (demo === "copyfail") useCopyContext.setState({ phase: "failed", preview: null, error: DEMO_IO });
      else void useCopyContext.getState().copy();
    });
  });
}

/** Runs `fn` once the spec is on screen and the window has kept its size for 2 s (the screenshot
 *  script resizes it after launch), like `?click=`. */
function whenSettled(fn: () => void): void {
  const unsubscribe = useSpecView.subscribe((s) => {
    if (!s.detail || s.doc === null) return;
    unsubscribe();
    let timer = 0;
    const arm = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        window.removeEventListener("resize", arm);
        fn();
      }, 2000);
    };
    window.addEventListener("resize", arm);
    arm();
  });
}

const LONG_PROJECT = "lng-platform-observability-ingestion-monorepo";

/** `?demo=palette-longname` (with `?palette=<text>`): every project under a long alias, in memory,
 *  for the palette's title-first rows (RL-17); nothing is saved. `?demo=watcher`: the status
 *  bar's watcher details open (RL-16). `?demo=outlinefocus` (below L1, where "Neste arquivo" is a
 *  panel): goes to the second heading; the screenshot script then opens the panel, moves the focus
 *  to the last heading with End, closes the panel with Esc and opens it again, so the shot shows
 *  the focus back on the highlighted heading (T23). */
function layoutReviewHook(): void {
  const demo = devParam("demo");
  if (demo === "palette-longname") {
    const apply = (s: ReturnType<typeof useWorkspace.getState>) => {
      if (s.projects.some((p) => p.alias !== LONG_PROJECT)) useWorkspace.setState({ projects: s.projects.map((p) => ({ ...p, alias: LONG_PROJECT })) });
    };
    apply(useWorkspace.getState());
    useWorkspace.subscribe(apply);
  } else if (demo === "watcher") {
    whenSettled(() => document.querySelector<HTMLElement>("[data-watcher]")?.click());
  } else if (demo === "outlinefocus") {
    whenSettled(() => {
      const second = useSpecView.getState().outline[1];
      if (second) useSpecView.getState().navigate(second.id);
      // The screenshot script does the rest with real keys, so the focus ring is the keyboard's:
      // Ctrl+Shift+B, End, Esc, Ctrl+Shift+B. The title names the focused element, for its check.
      // The capture window is never the active one, so WebKit paints no focus ring: the hook draws
      // the app's ring (index.css) on the focused element itself.
      document.addEventListener("focusin", (e) => {
        const el = e.target as HTMLElement;
        setWindowTitle(`outlinefocus: ${el.textContent ?? ""}`);
        el.style.outline = "2px solid var(--acc)";
        el.style.outlineOffset = "1px";
      });
      document.addEventListener("focusout", (e) => {
        (e.target as HTMLElement).style.outline = "";
      });
      setWindowTitle("outlinefocus: ready");
    });
  }
}

/** `?demo=external-open-read`: the real flow of C4b, not a staged state. Once the link of the
 *  file shown is on screen with its access closed (with the fixtures,
 *  `?open=bill-40-refunds&tab=notas-externas.md`), clicks "Abrir para leitura" on its panel: the
 *  backend grants reading and the editor asks it again, as after the user's own click. */
function externalFlowHook(): void {
  if (devParam("demo") !== "external-open-read") return;
  const unsubscribe = useSpecView.subscribe((s) => {
    if (s.link?.state !== "external" || (s.link.access ?? null) !== null) return;
    unsubscribe();
    setTimeout(() => {
      const label = t("specView.external.openRead");
      [...document.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent?.trim() === label)?.click();
    }, 600);
  });
}

let started = false;

/** `?demo=conflict` and `?demo=notice`: an edit in memory and a pretend change on disk. Runs once
 *  per page: StrictMode runs the effect that calls it twice, and a doubled `?click=` would close
 *  the panel it just opened. */
/** `?demo=shortcuts`: the shortcut sheet open over the app (KTS-03), once the app settled. */
function shortcutsHook(): void {
  if (devParam("demo") !== "shortcuts") return;
  setTimeout(() => openSheet(null), 600);
}

export function startDevHooks(): void {
  if (started) return;
  started = true;
  zoomHook();
  clickHook();
  focusHook();
  statusHook();
  exportHook();
  compareHook();
  contextHook();
  usesHook();
  problemsHook();
  historyHook();
  seenHook();
  changedHook();
  queueHook();
  resumeHook();
  queueActionsHook();
  specStatusHook();
  tasksHook();
  paletteHook();
  externalHook();
  externalFlowHook();
  shortcutsHook();
  layoutReviewHook();
  const demo = devParam("demo");
  if (demo !== "conflict" && demo !== "notice") return;
  const unsubscribe = useEditor.subscribe((s) => {
    const h = currentEditor();
    if (!s.getText || !h || !s.buffer?.format) return;
    unsubscribe();
    const saved = s.buffer.savedText;
    h.view.dispatch({ changes: { from: h.view.state.doc.length, insert: "\nMinha nota ainda não salva.\n" } });
    const agent = saved.replace("## Problema", "## Problema\n\nParágrafo que o agente acrescentou.");
    if (demo === "notice") useConflict.setState({ notice: "changed" });
    else useConflict.setState({ open: true, showDiff: true, disk: { text: agent, fingerprint: "0-demo", format: s.buffer.format } });
  });
}
