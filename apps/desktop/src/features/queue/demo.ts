// `?demo=queue` (development builds only): a synthetic "Precisa de mim" queue held in memory,
// for screenshots and for looking at every kind of reason without a lab on disk. Nothing reaches
// the backend; opening a reason answers "gone", since these specs do not exist.
import type { CopyRef, KindOption, ProjectOption, QueueFilter, QueueGroupView, QueueReason, QueueView, ScanProgress, Signal, SignalKind, UnrecognizedView, WaitingView } from "../../lib/ipc";
import { useWorkspace } from "../workspace/store";
import { WEIGHT } from "./model";
import { type QueueSource, setQueueSource, useQueue } from "./store";

export type QueueDemo = "queue" | "queuepartial" | "queueempty" | "queueroot" | "queueloading";

/** The specs `queueloading` says it found so far. */
export const LOADING_FOUND = 17;

const HOUR = 3_600_000;
const ROOT = "/home/dev/acme";

const PROJECTS: Record<string, string> = { acme_billing: "acme_billing", acme_portal: "acme_portal", acme_infra: "acme_infra" };

let nextId = 9000;

function copy(project: string, spec: string, worktree: string | null, branch: string): CopyRef {
  const repoRoot = worktree ? `${ROOT}/${project}-wt/${worktree}` : `${ROOT}/${project}`;
  const relPath = `specs/${spec}`;
  return {
    identity: { project, spec, copy: repoRoot },
    instanceId: nextId++,
    specId: nextId++,
    path: `${repoRoot}/${relPath}`,
    repoRoot,
    relPath,
    branch,
    kind: worktree ? "worktree" : "checkout",
  };
}

function reason(kind: SignalKind, c: CopyRef, origin: Signal["origin"], hoursAgo: number, now: number, detail: string | null = null): QueueReason {
  const at = origin.kind === "task" || origin.kind === "changed" ? `${hoursAgo}-${origin.kind === "task" ? origin.id : origin.file}` : hoursAgo;
  return {
    key: `demo-${kind}-${c.instanceId}-${at}`,
    signal: { kind, copy: c.identity, origin, detail, at: now - hoursAgo * HOUR },
    clearedBySeen: kind === "changed",
  };
}

function group(c: CopyRef, title: string, issueKey: string | null, reasons: QueueReason[], extra: Partial<QueueGroupView> = {}): QueueGroupView {
  const at = Math.max(...reasons.map((r) => r.signal.at ?? 0));
  return {
    project: c.identity.project,
    projectLabel: PROJECTS[c.identity.project] ?? c.identity.project,
    projectId: 1,
    spec: c.identity.spec,
    specId: c.specId,
    issueKey,
    title,
    weight: Math.min(...reasons.map((r) => WEIGHT[r.signal.kind])),
    at,
    copies: [{ copy: c, reasons }],
    divergence: null,
    ...extra,
  };
}

function demoGroups(now: number): QueueGroupView[] {
  const gate = copy("acme_billing", "ACME-101-invoice-retry", "invoice-retry", "feat/invoice-retry");
  const unreadable = copy("acme_portal", "ACME-207-login-throttle", null, "main");
  const blocked = copy("acme_billing", "ACME-118-tax-export", null, "main");
  const review = copy("acme_infra", "ACME-310-backup-rotation", "backup-rotation", "feat/backup-rotation");
  const done = copy("acme_portal", "ACME-215-avatar-upload", null, "main");
  const mainCopy = copy("acme_infra", "ACME-322-queue-metrics", null, "main");
  const wtCopy = copy("acme_infra", "ACME-322-queue-metrics", "queue-metrics", "feat/queue-metrics");
  wtCopy.specId = mainCopy.specId;
  return [
    group(gate, "ACME-101 Repetir cobrança de fatura", "ACME-101", [
      reason("gate-failed", gate, { kind: "gate", line: 14, ts: null, level: "review", cmd: "pnpm test", head: null }, 1, now),
      reason("lint-error", gate, { kind: "lint", file: "tasks.md", line: 42, rule: "task-without-done-when", params: {} }, 3, now),
    ]),
    group(unreadable, "ACME-207 Limitar tentativas de login", "ACME-207", [
      reason("unreadable", unreadable, { kind: "file", file: "gates.jsonl", reason: "linha 3 não é JSON" }, 5, now),
    ]),
    group(blocked, "ACME-118 Exportar impostos", "ACME-118", [
      reason("blocked", blocked, { kind: "blockers", line: 21, text: "Aguardando o esquema novo do fornecedor" }, 26, now),
    ]),
    group(review, "ACME-310 Rotação de backups", "ACME-310", [
      reason("awaiting-review", review, { kind: "task", id: "T4", line: 37, requirements: ["BKP-02"] }, 2, now, "aguardando revisão de código"),
      reason("awaiting-review", review, { kind: "task", id: "T6", line: 51, requirements: ["BKP-04"] }, 2, now, "aguardando teste manual"),
      reason("changed", review, { kind: "changed", file: "spec.md" }, 30, now),
    ]),
    group(mainCopy, "ACME-322 Métricas da fila", "ACME-322", [], {
      weight: WEIGHT.diverged,
      at: now - 8 * HOUR,
      copies: [],
      divergence: { versions: [[mainCopy], [wtCopy]], pair: [mainCopy, wtCopy], at: now - 8 * HOUR },
    }),
    group(done, "ACME-215 Envio de avatar", "ACME-215", [
      reason("done-without-gate", done, { kind: "task", id: "T9", line: 64, requirements: [] }, 72, now),
      reason("changed", done, { kind: "changed", file: "design.md" }, 48, now),
      reason("changed", done, { kind: "changed", file: "tasks.md" }, 50, now),
      reason("changed", done, { kind: "changed", file: "requirements/acme-avatar-limits.md" }, 52, now),
    ]),
  ];
}

function demoWaiting(): WaitingView[] {
  const c = copy("acme_portal", "ACME-230-session-audit", null, "main");
  return [
    { key: "demo-waiting-T3", project: "acme_portal", projectLabel: "acme_portal", spec: c.identity.spec, title: "ACME-230 Auditoria de sessão", copy: c, task: "T3", line: 29, note: "ci: aguardando o pipeline noturno" },
  ];
}

function demoUnrecognized(): UnrecognizedView[] {
  const c = copy("acme_billing", "ACME-099-legacy-notes", null, "main");
  return [{ project: "acme_billing", projectLabel: "acme_billing", spec: c.identity.spec, title: null, copy: c, causes: ["no-summary", "no-tasks"] }];
}

/** The demo queue for `filter`, filtered the way the core filters it (by intersection). */
export function demoView(demo: QueueDemo, filter: QueueFilter, now = Date.now()): QueueView {
  nextId = 9000;
  const all = demo === "queueempty" || demo === "queueroot" ? [] : demoGroups(now);
  const kindsOf = (g: QueueGroupView) => [...g.copies.flatMap((c) => c.reasons.map((r) => r.signal.kind)), ...(g.divergence ? ["diverged" as const] : [])];
  const projects: ProjectOption[] = Object.keys(PROJECTS)
    .map((key) => ({ key, label: PROJECTS[key] ?? key, count: all.filter((g) => g.project === key).length }))
    .filter((p) => p.count > 0);
  const counts = new Map<SignalKind, number>();
  for (const g of all) for (const k of new Set(kindsOf(g))) counts.set(k, (counts.get(k) ?? 0) + 1);
  const kinds: KindOption[] = [...counts].map(([kind, count]) => ({ kind, count })).sort((a, b) => WEIGHT[a.kind] - WEIGHT[b.kind]);
  const byProject = (p: string) => filter.projects.length === 0 || filter.projects.includes(p);
  const allowed = (k: SignalKind) => filter.kinds.length === 0 || filter.kinds.includes(k);
  const groups = all
    .filter((g) => byProject(g.project))
    .map((g) => ({
      ...g,
      copies: g.copies.map((c) => ({ ...c, reasons: c.reasons.filter((r) => allowed(r.signal.kind)) })).filter((c) => c.reasons.length > 0),
      divergence: allowed("diverged") ? g.divergence : null,
    }))
    .filter((g) => g.copies.length > 0 || g.divergence !== null);
  const roots =
    demo === "queueroot"
      ? [{ path: ROOT, error: { code: "path_not_found", message: "pasta não encontrada" } }]
      : demo === "queuepartial"
        ? [{ path: ROOT, error: null }, { path: "/mnt/acme_share", error: { code: "path_permission_denied", message: "permission denied" } }]
        : [{ path: ROOT, error: null }];
  const listed = demo === "queueempty" || demo === "queueroot";
  return {
    generation: 1,
    computedAt: now - 2 * 60_000,
    specs: listed ? (demo === "queueempty" ? 14 : 0) : 23,
    projectsTotal: 3,
    projects,
    kinds,
    roots,
    pathErrors: [],
    scanError: null,
    total: all.length,
    filter,
    groups,
    waiting: listed ? [] : demoWaiting().filter((w) => byProject(w.project)),
    unrecognized: listed ? [] : demoUnrecognized().filter((u) => byProject(u.project)),
  };
}

export function demoSource(demo: QueueDemo): QueueSource {
  return {
    // `queueloading`: the queue never answers, so the skeleton stays.
    queue: demo === "queueloading" ? () => new Promise<QueueView>(() => undefined) : async (filter) => demoView(demo, filter),
    resolve: async () => ({ resolution: { kind: "gone" }, specId: null, instanceId: null }),
    compare: async () => ({ resolution: { kind: "gone" }, pair: null }),
  };
}

const LOADING_SCAN: ScanProgress = { phase: "scanning", found: LOADING_FOUND, processed: 0, total: 0, errors: [], message: null, code: null };

/** `?demo=queueloading`: the queue being built, for as long as the page is open: skeleton cards
 *  and "Montando a fila… 17 specs encontradas até agora". A real scan round would end it, so the
 *  pretend scan is put back on every update. Returns what stops it (tests). */
export function holdQueueLoading(): () => void {
  setQueueSource(demoSource("queueloading"));
  useQueue.setState({ view: null, answered: false, error: null });
  void useQueue.getState().load();
  const apply = (s: ReturnType<typeof useWorkspace.getState>) => {
    if (s.scan?.phase !== "scanning" || s.scan.found !== LOADING_FOUND) useWorkspace.setState({ scan: LOADING_SCAN });
  };
  apply(useWorkspace.getState());
  return useWorkspace.subscribe(apply);
}
