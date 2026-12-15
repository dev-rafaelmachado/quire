import { devParam } from "../../lib/devParams";
import { create } from "zustand";
import { applyConfiguredTheme } from "../../app/theme";
import { applyConfiguredLanguage } from "../../lib/i18n/locale";
import { asCmdError, type CmdError, commands, events, type ConfigView, type ProjectSummary, type ScanProgress, type SettingsInput, type StatusError, type WatchStatus } from "../../lib/ipc";
import type { StatusFilter } from "./model";

interface WorkspaceState {
  projects: ProjectSummary[];
  /** The first list (from the cache) arrived. */
  loaded: boolean;
  error: CmdError | null;
  config: ConfigView | null;
  scan: ScanProgress | null;
  /** File watcher state for the status bar (WAT-03). */
  watch: WatchStatus | null;
  /** Last failed write of the local state, until one succeeds (USR-08). */
  storage: StatusError | null;
  text: string;
  status: StatusFilter;
  /** Projects collapsed in the sidebar, by key (the identity that survives a rebuilt index). */
  collapsed: Readonly<Record<string, true>>;
  selectedSpecId: number | null;
  /** The preferences screen is open in the center column (T23). */
  prefsOpen: boolean;
  setPrefsOpen: (open: boolean) => void;
  setConfig: (config: ConfigView) => void;
  /** Reads config.toml again (MSG-01). Resolves `true` when it could be read; the backend then
   *  scans its folders. */
  reloadConfig: () => Promise<boolean>;
  /** Specs of the worktree `quire .` ran in (CLI-01). */
  highlight: { query: string; specIds: number[] } | null;
  /** Specs a command-line key matched in several places (CLI-02). */
  pick: { query: string; specIds: number[] } | null;
  setHighlight: (highlight: { query: string; specIds: number[] } | null) => void;
  setPick: (pick: { query: string; specIds: number[] } | null) => void;
  setText: (text: string) => void;
  setStatus: (status: StatusFilter) => void;
  toggleProject: (key: string) => void;
  select: (specId: number | null) => void;
  /** Lists from the cache (fast, IDX-03), then scans in the background (DSC-04). */
  init: () => Promise<void>;
  /** Suggestions of a preset hidden by the user, for this session only (DEB-03). */
  dismissedSuggestions: Readonly<Record<number, true>>;
  dismissSuggestion: (projectId: number) => void;
  /** Writes `preset` for the project into config.toml (an explicit click, DEB-03). */
  applyPreset: (projectName: string, preset: string) => Promise<void>;
  reload: () => Promise<void>;
  rescan: () => Promise<void>;
}

// One init per app run: React StrictMode runs effects twice in development.
let initRun: Promise<void> | null = null;
// `?open=<folder>` selects that spec once it is listed (screenshots and demos, until the CLI).
let pendingOpen: string | null =
  devParam("open");
let reloadTimer: ReturnType<typeof setTimeout> | null = null;
/** `watch://status` events received so far: an answer of `getWatchStatus` asked before the
 *  last of them may be older than it. */
let watchEvents = 0;
/** `?sidebarFilter=<text>` starts with that text filter, over the one kept (screenshots of the
 *  filtered and empty sidebar, KSB-03). */
export const URL_SIDEBAR_FILTER = devParam("sidebarFilter");

/** The settings to save so that only the preset of `projectName` changes. */
export function settingsWithPreset(config: ConfigView, projectName: string, preset: string): SettingsInput {
  const projects = config.projects.some((p) => p.name === projectName)
    ? config.projects.map((p) => (p.name === projectName ? { ...p, preset } : p))
    : [...config.projects, { name: projectName, preset, alias: null, issueUrlBase: null }];
  return {
    scanPaths: config.scanPaths,
    pollIntervalMs: config.pollIntervalMs,
    theme: config.theme,
    language: config.language,
    projects,
    rememberSeen: config.rememberSeen,
    onOpen: config.onOpen,
    recents: config.recents,
  };
}

/** config.toml was not read and no spec is listed: whether there are any is unknown, so no
 *  screen may say there are none (MSG-01). */
export const specsUnknown = (s: Pick<WorkspaceState, "config" | "projects">): boolean => Boolean(s.config?.error) && s.projects.length === 0;

export const useWorkspace = create<WorkspaceState>((set, get) => ({
  projects: [],
  loaded: false,
  error: null,
  config: null,
  scan: null,
  watch: null,
  storage: null,
  text: URL_SIDEBAR_FILTER ?? "",
  status: "all",
  collapsed: {},
  selectedSpecId: null,
  // `?prefs` opens the preferences on start (screenshots and demos).
  prefsOpen: devParam("prefs") !== null,
  setPrefsOpen: (prefsOpen) => set({ prefsOpen }),
  setConfig: (config) => {
    applyConfiguredLanguage(config.language);
    set({ config });
  },
  reloadConfig: async () => {
    try {
      const config = await commands.reloadConfig();
      const read = config.error === null;
      if (read) applyConfiguredTheme(config.theme);
      get().setConfig(config);
      if (read) void get().reload();
      return read;
    } catch (e) {
      set({ error: asCmdError(e) });
      return false;
    }
  },
  highlight: null,
  pick: null,
  dismissedSuggestions: {},
  dismissSuggestion: (id) => set(({ dismissedSuggestions }) => ({ dismissedSuggestions: { ...dismissedSuggestions, [id]: true } })),
  applyPreset: async (projectName, preset) => {
    const config = get().config;
    if (!config?.editable) return;
    try {
      get().setConfig(await commands.setConfig(settingsWithPreset(config, projectName, preset)));
    } catch (e) {
      set({ error: asCmdError(e) });
    }
  },
  setHighlight: (highlight) => set({ highlight }),
  setPick: (pick) => set({ pick }),
  setText: (text) => set({ text }),
  setStatus: (status) => set({ status }),
  toggleProject: (key) =>
    set(({ collapsed }) => {
      const next = { ...collapsed };
      if (next[key]) delete next[key];
      else next[key] = true;
      return { collapsed: next };
    }),
  select: (selectedSpecId) => set({ selectedSpecId, prefsOpen: false }),
  reload: async () => {
    try {
      const projects = await commands.listProjects(null);
      set({ projects, loaded: true, error: null });
      if (pendingOpen !== null) {
        const spec = projects.flatMap((p) => p.specs).find((s) => s.folder === pendingOpen);
        if (spec) {
          pendingOpen = null;
          set({ selectedSpecId: spec.id });
        }
      }
    } catch (e) {
      set({ loaded: true, error: asCmdError(e) });
    }
  },
  rescan: async () => {
    try {
      await commands.startScan();
    } catch (e) {
      set({ error: asCmdError(e) });
    }
  },
  init: () => {
    initRun ??= (async () => {
      // The watcher's state comes from `watch://status`, sent after each scan round once the
      // watcher follows the index. Asking for it when the scan reports "done" read it before
      // that round had restarted the watcher, and the answer could arrive after the event and
      // put "Watcher desligado" back for good.
      await events.scanProgress.listen((e) => set({ scan: e.payload }));
      await events.watchStatus.listen((e) => {
        watchEvents += 1;
        set({ watch: e.payload });
      });
      await events.userStateStatus.listen((e) => set({ storage: e.payload.warning }));
      // Batches of the reconciliation arrive quickly; reload at most every 150 ms.
      await events.specsChanged.listen(() => {
        if (reloadTimer) return;
        reloadTimer = setTimeout(() => {
          reloadTimer = null;
          void get().reload();
        }, 150);
      });
      try {
        const config = await commands.getConfig();
        applyConfiguredTheme(config.theme);
        applyConfiguredLanguage(config.language);
        // An answer read before an event that arrived since is older than it: keep the event.
        const seen = watchEvents;
        const watch = await commands.getWatchStatus();
        set({ config, storage: (await commands.getUserStateStatus()).warning, ...(watchEvents === seen ? { watch } : {}) });
      } catch (e) {
        set({ error: asCmdError(e) });
      }
      await get().reload();
      await get().rescan();
    })();
    return initRun;
  },
}));
