// The export of the open copy (EXP-01..EXP-04, EXP-08): choose the Markdown files, build the
// HTML, let the backend look for local paths, then let it ask where to save and write.
// Cancelling at any point writes nothing.
import { create } from "zustand";
import { t, useLocale } from "../../lib/i18n";
import { asCmdError, type CmdError, commands, type Leak, type SpecDetail } from "../../lib/ipc";
import { slug } from "../../lib/markdown/pipeline";
import { displayed } from "../spec-view/labels";
import { buildExport, type ExportMeta, type OmittedImage } from "./build";
import { appDeps } from "./deps";
import { mountPrint } from "./print";

export interface ExportChoice {
  name: string;
  checked: boolean;
}

type Phase = "choose" | "building" | "leaks" | "saving" | "done" | "printed";
export type ExportFormat = "html" | "pdf";

interface ExportState {
  open: boolean;
  instanceId: number | null;
  files: ExportChoice[];
  phase: Phase;
  leaks: Leak[];
  /** Images left out of the last build, with the reason (C4b, SCU-03). */
  omitted: OmittedImage[];
  saved: string | null;
  error: CmdError | null;
  /** How long the last build took, for EXP-07. */
  lastBuildMs: number | null;
  lastBytes: number | null;
  show: (detail: SpecDetail) => void;
  toggle: (name: string) => void;
  close: () => void;
  run: (format?: ExportFormat) => Promise<void>;
  /** "Exportar mesmo assim" after the leak list. */
  confirm: () => Promise<void>;
}

let detailOf: SpecDetail | null = null;
let html: string | null = null;
let format: ExportFormat = "html";

/** EXP-08: only Markdown files; JSONL logs and other files are never offered. */
export function exportChoices(detail: SpecDetail): ExportChoice[] {
  const md = (n: string) => n.toLowerCase().endsWith(".md");
  const tabs = detail.tabs.filter(md);
  const rest = detail.files
    .map((f) => f.name)
    .filter((n) => md(n) && !tabs.includes(n))
    .sort((a, b) => a.localeCompare(b));
  return [...tabs.map((name) => ({ name, checked: true })), ...rest.map((name) => ({ name, checked: false }))];
}

/** `<chave>-<slug do título>.html`, without any folder. */
export function suggestedName(detail: SpecDetail): string {
  const key = detail.spec.issueKey;
  const title = (displayed(detail)?.title ?? detail.spec.folder).replace(key ?? "", "");
  const parts = [key, slug(title)].filter((p) => p && p !== "secao");
  return `${parts.join("-") || detail.spec.folder}.html`;
}

function metaOf(detail: SpecDetail): ExportMeta {
  const locale = useLocale.getState().locale;
  return {
    title: displayed(detail)?.title ?? detail.spec.folder,
    key: detail.spec.issueKey,
    project: detail.project.displayName,
    date: new Date().toLocaleDateString(locale),
    lang: locale,
    labels: {
      exportedOn: t("export.exportedOn"),
      contents: t("export.contents"),
      image: t("export.image"),
      diagramError: t("export.diagramError"),
      imageOmitted: t("export.imageOmitted"),
      reason: { outside: t("export.reason.outside"), broken: t("export.reason.broken") },
    },
  };
}

export const useExport = create<ExportState>((set, get) => {
  /** PDF (EXP-05): the export goes to the print container and the system dialog opens. */
  const print = async () => {
    if (!html) return;
    set({ phase: "saving", error: null });
    try {
      mountPrint(html);
      await commands.exportPrint();
      set({ phase: "printed" });
    } catch (e) {
      set({ phase: "choose", error: asCmdError(e) });
    }
  };
  const save = async () => {
    if (format === "pdf") return print();
    if (!html || !detailOf) return;
    set({ phase: "saving", error: null });
    try {
      const name = await commands.exportSave(html, suggestedName(detailOf));
      // Cancelled in the dialog: nothing was written.
      if (name === null) set({ phase: "choose" });
      else set({ phase: "done", saved: name });
    } catch (e) {
      set({ phase: "choose", error: asCmdError(e) });
    }
  };
  return {
    open: false,
    instanceId: null,
    files: [],
    phase: "choose",
    leaks: [],
    omitted: [],
    saved: null,
    error: null,
    lastBuildMs: null,
    lastBytes: null,
    show: (detail) => {
      detailOf = detail;
      html = null;
      set({ open: true, instanceId: displayed(detail)?.id ?? null, files: exportChoices(detail), phase: "choose", leaks: [], omitted: [], saved: null, error: null });
    },
    toggle: (name) => set((s) => ({ files: s.files.map((f) => (f.name === name ? { ...f, checked: !f.checked } : f)) })),
    close: () => {
      html = null;
      set({ open: false, phase: "choose", leaks: [], omitted: [], saved: null, error: null });
    },
    run: async (asked = "html") => {
      format = asked;
      const { instanceId, files } = get();
      const detail = detailOf;
      if (instanceId === null || !detail) return;
      set({ phase: "building", error: null, leaks: [], omitted: [], saved: null });
      try {
        const t0 = performance.now();
        const chosen = [];
        for (const f of files.filter((c) => c.checked)) {
          const content = await commands.readFile(instanceId, f.name);
          if (content?.text !== null && content?.text !== undefined) chosen.push({ name: f.name, text: content.text });
        }
        const omitted: OmittedImage[] = [];
        html = await buildExport(chosen, metaOf(detail), appDeps(instanceId), omitted);
        set({ omitted, lastBuildMs: Math.round(performance.now() - t0), lastBytes: new TextEncoder().encode(html).length });
        const leaks = await commands.exportCheck(instanceId, html);
        if (Array.isArray(leaks) && leaks.length > 0) set({ phase: "leaks", leaks });
        else await save();
      } catch (e) {
        set({ phase: "choose", error: asCmdError(e) });
      }
    },
    confirm: save,
  };
});
