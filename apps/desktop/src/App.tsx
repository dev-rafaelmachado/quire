import { useEffect } from "react";
import { Shell } from "./app/Shell";
import { useColumns } from "./app/columns";
import { installZoomKeys } from "./app/zoom";
import { TopBar } from "./app/TopBar";
import { InstanceBadge } from "./features/spec-view/InstanceBadge";
import { useLiveUpdates } from "./features/spec-view/live";
import { Notice } from "./features/spec-view/Notice";
import { closeAsked, SpecRight, SpecView, useRightColumn } from "./features/spec-view/SpecView";
import { useSpecView } from "./features/spec-view/store";
import { Preferences } from "./features/settings/Preferences";
import { useCliNavigation } from "./features/workspace/cli";
import { CliPicker } from "./features/workspace/CliPicker";
import { Sidebar } from "./features/workspace/Sidebar";
import { findSelected } from "./features/workspace/selection";
import { useWorkspace } from "./features/workspace/store";
import { WorkspaceStatus } from "./features/workspace/WorkspaceStatus";
import { useEditor } from "./features/editor/store";
import { t, useLocale } from "./lib/i18n";
import { setWindowTitle, onWindowClose } from "./lib/window";
import { guard, hasUnsaved } from "./features/unsaved/store";
import { UnsavedDialog } from "./features/unsaved/UnsavedDialog";
import { ConflictDialog } from "./features/conflict/ConflictDialog";
import { SearchPanel } from "./features/search/SearchPanel";
import { Palette, usePaletteShortcut } from "./features/palette/Palette";
import { usePalette } from "./features/palette/store";
import { useSearch } from "./features/search/store";
import { installNavigationKeys, useNavigation } from "./features/navigation/store";
import { useProblemUpdates } from "./features/problems/store";
import { ExportDialog } from "./features/export/ExportDialog";
import { CopyContextDialog } from "./features/copy-context/CopyContextDialog";
import { pinDocument } from "./features/spec-view/scrollWithin";
import { useChangedUpdates } from "./features/seen/changes";
import { QueueView } from "./features/queue/QueueView";
import { installHomeKey } from "./features/queue/home";
import { ShortcutSheet } from "./features/shortcuts/ShortcutSheet";
import { installSheetKey } from "./features/shortcuts/store";
import { OpenEmpty, ResumeCard, Starting } from "./features/resume/ResumeCard";
import { keepNavigation, recordVisits } from "./features/resume/persist";
import { cancelRestore, RESTORE_WAIT, restoreOnOpen, useResume } from "./features/resume/store";
import { devParam } from "./lib/devParams";

export function App() {
  // Subscribing here re-renders the whole tree when the language changes (no restart).
  useLocale((s) => s.locale);
  const init = useWorkspace((s) => s.init);
  const projects = useWorkspace((s) => s.projects);
  const selectedSpecId = useWorkspace((s) => s.selectedSpecId);
  const open = useSpecView((s) => s.open);
  const right = useRightColumn();
  const prefsOpen = useWorkspace((s) => s.prefsOpen);
  const setPrefsOpen = useWorkspace((s) => s.setPrefsOpen);
  const config = useWorkspace((s) => s.config);
  const showPrefs = prefsOpen && config !== null;
  const searchOpen = useSearch((s) => s.open);
  const selected = findSelected(projects, selectedSpecId);

  const blank = useResume((s) => s.blank);
  const starting = useResume((s) => s.starting);

  useEffect(() => {
    // `?open=` is a request like the command line's: it comes before "Ao abrir" (RES-02).
    if (devParam("open") !== null) cancelRestore();
    // Until "Ao abrir" is known the center column is empty; an answer that never comes ends that.
    const giveUp = setTimeout(cancelRestore, RESTORE_WAIT);
    void init()
      .catch(() => undefined)
      .then(() => restoreOnOpen())
      .finally(() => clearTimeout(giveUp));
    return () => clearTimeout(giveUp);
  }, [init]);
  // Filters, collapsed projects and palette recents as they were left; each visit is recorded
  // (RES-01, RES-07).
  useEffect(() => {
    void keepNavigation();
    return recordVisits();
  }, []);
  // "Ao abrir: Vazio" lasts until the reader goes somewhere.
  useEffect(() => {
    if ((selectedSpecId !== null || prefsOpen || searchOpen) && useResume.getState().blank) useResume.setState({ blank: false });
  }, [selectedSpecId, prefsOpen, searchOpen]);
  // The window never scrolls as a whole, whatever asked it to (RL-08).
  useEffect(() => pinDocument(), []);
  useLiveUpdates();

  // EDT-06: the window title shows the unsaved mark too.
  const dirtyName = useEditor((s) => (s.dirty && s.buffer ? s.buffer.name : null));
  useEffect(() => {
    setWindowTitle(dirtyName ? `• ${dirtyName} — ${t("app.name")}` : t("app.name"));
  }, [dirtyName]);

  // Screenshot demos: development builds only (the import is removed from production).
  useEffect(() => {
    if (import.meta.env.DEV) void import("./app/devHooks").then((d) => d.startDevHooks());
  }, []);
  usePaletteShortcut();

  // Ctrl+Shift+F opens the search (SRC); the palette (Ctrl+K) reaches it too.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        // Opening the search replaces the center column: same guard as any navigation.
        guard(() => useSearch.getState().setOpen(true));
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  // Closing the window with unsaved changes asks first (SAV-06).
  useEffect(() => onWindowClose(hasUnsaved, (close) => guard(close)), []);
  useCliNavigation();
  // Lint counts and the open copy's problems (LNT-04, LNT-05).
  useProblemUpdates();
  useChangedUpdates();
  // Alt+←/→ and the mouse side buttons (REF-07).
  useEffect(() => installNavigationKeys(window), []);
  // Alt+Home: back to "Precisa de mim" from anywhere (A2b).
  useEffect(() => installHomeKey(window), []);
  // Ctrl+=, Ctrl+-, Ctrl+0: the zoom of the app (ZOM-01).
  useEffect(() => installZoomKeys(window), []);
  // `?` opens the shortcut sheet (B4c, KTS-03).
  useEffect(() => installSheetKey(window), []);
  const canBack = useNavigation((s) => s.back.length > 0);
  const canForward = useNavigation((s) => s.forward.length > 0);

  useEffect(() => {
    void open(selectedSpecId);
  }, [open, selectedSpecId]);
  // A spec picked in the sidebar drawer of a narrow window closes the drawer (B7).
  useEffect(() => {
    if (useColumns.getState().open === "side") useColumns.getState().setOpen(null);
  }, [selectedSpecId]);

  return (
    <Shell
      top={
        <TopBar
          crumbs={selected ? { project: selected.project.alias ?? selected.project.name, spec: selected.spec.folder } : undefined}
          actions={selected && !showPrefs && !searchOpen ? <InstanceBadge /> : null}
          onPreferences={() => guard(() => setPrefsOpen(!prefsOpen))}
          onFind={() => usePalette.getState().setOpen(true)}
          navigation={{
            canBack,
            canForward,
            onBack: () => useNavigation.getState().goBack(),
            onForward: () => useNavigation.getState().goForward(),
          }}
        />
      }
      side={<Sidebar />}
      main={
        <>
          <Notice />
          {searchOpen ? <SearchPanel /> : showPrefs ? <Preferences config={config} /> : selected ? <SpecView /> : starting ? <Starting /> : blank ? <OpenEmpty /> : <QueueView before={<ResumeCard />} />}
        </>
      }
      right={selected && right.kind && !showPrefs && !searchOpen ? <SpecRight /> : undefined}
      rightWidth={right.width}
      onRightClosed={closeAsked}
      status={<WorkspaceStatus />}
      overlays={
        <>
          {/* Under the palette: Ctrl+K over the sheet stacks the palette on top. */}
          <ShortcutSheet />
          <Palette />
          <UnsavedDialog />
          <ConflictDialog />
          <ExportDialog />
          <CopyContextDialog />
          <CliPicker />
        </>
      }
    />
  );
}
