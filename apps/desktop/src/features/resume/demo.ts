// `?demo=resume|resume-empty|resume-gone` (development builds only): "Continuar" and the recent
// specs fed by synthetic data in memory, for screenshots. Nothing reaches the backend; the specs do
// not exist, so opening one finds nothing.
import type { CopyRef, ResumeCopy, ResumeItem, ResumeView } from "../../lib/ipc";
import type { ResumeSource } from "./store";

export type ResumeDemo = "resume" | "resume-empty" | "resume-gone";

const ROOT = "/home/dev/acme";
const MINUTE = 60_000;

let nextId = 9500;

function copy(project: string, spec: string, worktree: string | null, branch: string): CopyRef {
  const repoRoot = worktree ? `${ROOT}/${project}-wt/${worktree}` : `${ROOT}/${project}`;
  const relPath = `.specs/features/${spec}`;
  return {
    identity: { project: `${ROOT}/${project}/.git`, spec, copy: `${repoRoot}/${relPath}` },
    instanceId: nextId++,
    specId: nextId++,
    path: `${repoRoot}/${relPath}`,
    repoRoot,
    relPath,
    branch,
    kind: worktree ? "worktree" : "checkout",
  };
}

function found(c: CopyRef, title: string, issueKey: string | null): ResumeCopy {
  return { copy: c, title, issueKey };
}

function available(project: string, c: CopyRef, title: string, issueKey: string | null, file: string | null, minutesAgo: number, now: number): ResumeItem {
  return {
    project: c.identity.project,
    spec: c.identity.spec,
    copy: c.identity.copy,
    projectName: project,
    file,
    at: now - minutesAgo * MINUTE,
    target: { state: "available", found: found(c, title, issueKey) },
  };
}

function demoItems(which: ResumeDemo, now: number): ResumeItem[] {
  if (which === "resume-empty") return [];
  const items = [
    available("acme_billing", copy("acme_billing", "ACME-101-invoice-retry", "invoice-retry", "feat/invoice-retry"), "ACME-101 Retentativa de faturas", "ACME-101", "tasks.md", 4, now),
    available("acme_portal", copy("acme_portal", "ACME-207-login-throttle", null, "main"), "ACME-207 Limite de tentativas de login", "ACME-207", null, 38, now),
    available("acme_billing", copy("acme_billing", "ACME-118-tax-export", null, "main"), "ACME-118 Exportação de impostos", "ACME-118", "design.md", 2 * 60 + 10, now),
    available("acme_infra", copy("acme_infra", "ACME-330-backup-rotation", "backup", "feat/backup-rotation"), "ACME-330 Rotação de backups", "ACME-330", "summary.md", 5 * 60, now),
    available("acme_portal", copy("acme_portal", "ACME-215-session-audit", null, "main"), "ACME-215 Auditoria de sessões", "ACME-215", null, 26 * 60, now),
    available("acme_billing", copy("acme_billing", "ACME-122-refund-flow", "refunds", "feat/refunds"), "ACME-122 Fluxo de reembolso", "ACME-122", "tasks.md", 3 * 24 * 60, now),
    available("acme_infra", copy("acme_infra", "acme-dns-cleanup", null, "main"), "Limpeza de DNS", null, null, 4 * 24 * 60, now),
    available("acme_portal", copy("acme_portal", "ACME-240-theme-tokens", null, "main"), "ACME-240 Tokens de tema", "ACME-240", "spec.md", 6 * 24 * 60, now),
  ];
  if (which === "resume") return items;
  // The last copy opened was a worktree that was removed; two other copies of the spec remain.
  const spec = "ACME-101-invoice-retry";
  const gone: ResumeItem = {
    project: `${ROOT}/acme_billing/.git`,
    spec,
    copy: `${ROOT}/acme_billing-wt/invoice-retry-old/.specs/features/${spec}`,
    projectName: "acme_billing",
    file: "tasks.md",
    at: now - 12 * MINUTE,
    target: {
      state: "gone",
      alternatives: [
        found(copy("acme_billing", spec, null, "main"), "ACME-101 Retentativa de faturas", "ACME-101"),
        found(copy("acme_billing", spec, "invoice-retry", "feat/invoice-retry"), "ACME-101 Retentativa de faturas", "ACME-101"),
      ],
    },
  };
  const goneOther: ResumeItem = {
    project: `${ROOT}/acme_portal/.git`,
    spec: "ACME-199-old-banner",
    copy: `${ROOT}/acme_portal-wt/banner/.specs/features/ACME-199-old-banner`,
    projectName: "acme_portal",
    file: null,
    // Between the 5-hour and 1-day entries around it, so the demo keeps the most-recent-first order.
    at: now - 9 * 60 * MINUTE,
    target: { state: "gone", alternatives: [] },
  };
  return [gone, ...items.slice(1, 4), goneOther, ...items.slice(4, 7)];
}

/** A source answering from memory; "Remover dos recentes" removes from it. */
export function demoSource(which: ResumeDemo): ResumeSource {
  let items = demoItems(which, Date.now());
  return {
    get: async (): Promise<ResumeView> => ({ items, onOpen: "home" }),
    visit: async () => undefined,
    forget: async (project, spec) => {
      items = items.filter((i) => i.project !== project || i.spec !== spec);
    },
  };
}
