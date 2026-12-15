// IPC layer: the only way the UI talks to the core (AGENTS.md). Everything here is typed by
// the bindings that tauri-specta generates from the Rust commands (TD-07); this file only
// gives the received shapes short names.
import type {
  CmdError,
  ConfigView_Serialize,
  FileContent_Serialize,
  FileEntry_Serialize,
  GateRun_Serialize,
  GatesView_Serialize,
  HeaderField_Serialize,
  InstanceSummary_Serialize,
  Lesson_Serialize,
  LessonsView_Serialize,
  PhaseView_Serialize,
  ProjectSummary_Serialize,
  ScanProgress_Serialize,
  SearchGroup_Serialize,
  SearchHit,
  SearchResults_Serialize,
  SpecDetail_Serialize,
  Blockers_Serialize,
  SpecSummary_Serialize,
  TaskDetail,
  Task_Serialize,
  TasksView_Serialize,
  ResolvedRef_Serialize,
  RefTarget_Serialize,
  RefUse_Serialize,
  SpecLink_Serialize,
  EvidenceChain_Serialize,
  ChainGate_Serialize,
  LintReport_Serialize,
  LintWarning_Serialize,
  CommitDetail_Serialize,
  Change_Serialize,
  FileVersions_Serialize,
  EditableFile_Serialize,
  WatchStatus_Serialize,
  UserStateInfo_Serialize,
  UserStateStatus_Serialize,
  Navigation_Serialize,
  QueueView_Serialize,
  QueueGroupView_Serialize,
  QueueCopy_Serialize,
  QueueReason_Serialize,
  CopyRef_Serialize,
  Signal_Serialize,
  Origin_Serialize,
  Resolution_Serialize,
  ReasonResolution_Serialize,
  PairResolutionView_Serialize,
  DivergenceView_Serialize,
  WaitingView_Serialize,
  UnrecognizedView_Serialize,
  ScanPathStatus_Serialize,
  NavigationPatch_Deserialize,
  Recent_Serialize,
  ResumeView_Serialize,
  ResumeItem_Serialize,
  ResumeCopy_Serialize,
  ResumeTarget_Serialize,
  SpecStatus_Serialize,
  TasksStatus_Serialize,
  GateStatus_Serialize,
  LastGate_Serialize,
  StartErrorView_Serialize,
} from "./bindings";

export { commands, events } from "./bindings";
export type { CmdError, Eol, FileKind, GateOutcome, NoteCategory, StatusTone, InstanceKind, ListFilter, PhaseState, ScanPhase, SettingsInput, TextFormat, StatusError, ExcludedFile, Exclusion } from "./bindings";
export type { CliOpen_Serialize as CliOpen, OrphanTemp_Serialize as OrphanTemp } from "./bindings";
export type { Bulk, BulkAction, FileSeen, NoBase, NoDiff, OpenOrigin, PairInfo, SeenState, Shown, SeenOutcome_Serialize as SeenOutcome } from "./bindings";
export type { CopyChanged_Serialize as CopyChanged, FileChanged_Serialize as FileChanged, SeenDiff_Serialize as SeenDiff } from "./bindings";
export type { OnOpenView } from "./bindings";
export type { Access, LinkState, ExternalLink_Serialize as ExternalLink } from "./bindings";
export type { SignalKind, QueueFilter, UnknownCause, ReasonTarget, PairTarget, PairResolution, CopyIdentity, ProjectOption, KindOption, ScanPathError } from "./bindings";
export type { CopyContext, ContextTarget, ContextOptions, ContextFreshness, Hidden, HiddenKind } from "./bindings";
export type { LineRange, PairSide, SpecMdProblem, SpecMdRelation, RequirementChanges_Serialize as RequirementChanges, RequirementDiff_Serialize as RequirementDiff, RequirementItem_Serialize as RequirementItem } from "./bindings";
export type { TargetKind, UsedKind, ChainTask, ChainValidation, LintCount, Problem, Rule, Severity, Commit, LogPage, ChangeStatus, Leak, LeakKind } from "./bindings";

export type ConfigView = ConfigView_Serialize;
export type ProjectSummary = ProjectSummary_Serialize;
export type SpecSummary = SpecSummary_Serialize;
export type InstanceSummary = InstanceSummary_Serialize;
export type SpecDetail = SpecDetail_Serialize;
export type Blockers = Blockers_Serialize;
export type FileEntry = FileEntry_Serialize;
export type FileContent = FileContent_Serialize;
export type HeaderField = HeaderField_Serialize;
export type TasksView = TasksView_Serialize;
export type PhaseView = PhaseView_Serialize;
export type Task = Task_Serialize;
export type { TaskDetail };
export type GatesView = GatesView_Serialize;
export type GateRun = GateRun_Serialize;
export type LessonsView = LessonsView_Serialize;
export type Lesson = Lesson_Serialize;
export type ScanProgress = ScanProgress_Serialize;
export type SearchResults = SearchResults_Serialize;
export type SearchGroup = SearchGroup_Serialize;
export type { SearchHit };
export type ResolvedRef = ResolvedRef_Serialize;
export type RefTarget = RefTarget_Serialize;
export type RefUse = RefUse_Serialize;
export type SpecLink = SpecLink_Serialize;
export type EvidenceChain = EvidenceChain_Serialize;
export type ChainGate = ChainGate_Serialize;
export type LintReport = LintReport_Serialize;
export type LintWarning = LintWarning_Serialize;
export type CommitDetail = CommitDetail_Serialize;
export type Change = Change_Serialize;
export type FileVersions = FileVersions_Serialize;
export type EditableFile = EditableFile_Serialize;
export type WatchStatus = WatchStatus_Serialize;
export type UserStateInfo = UserStateInfo_Serialize;
export type UserStateStatus = UserStateStatus_Serialize;
export type Navigation = Navigation_Serialize;
export type QueueView = QueueView_Serialize;
export type QueueGroupView = QueueGroupView_Serialize;
export type QueueCopy = QueueCopy_Serialize;
export type QueueReason = QueueReason_Serialize;
export type CopyRef = CopyRef_Serialize;
export type Signal = Signal_Serialize;
export type Origin = Origin_Serialize;
export type Resolution = Resolution_Serialize;
export type ReasonResolution = ReasonResolution_Serialize;
export type PairResolutionView = PairResolutionView_Serialize;
export type DivergenceView = DivergenceView_Serialize;
export type WaitingView = WaitingView_Serialize;
export type UnrecognizedView = UnrecognizedView_Serialize;
export type ScanPathStatus = ScanPathStatus_Serialize;
export type NavigationPatch = NavigationPatch_Deserialize;
export type Recent = Recent_Serialize;
export type ResumeView = ResumeView_Serialize;
export type ResumeItem = ResumeItem_Serialize;
export type ResumeCopy = ResumeCopy_Serialize;
export type ResumeTarget = ResumeTarget_Serialize;
export type SpecStatus = SpecStatus_Serialize;
export type TasksStatus = TasksStatus_Serialize;
export type GateStatus = GateStatus_Serialize;
export type LastGate = LastGate_Serialize;
export type StartErrorView = StartErrorView_Serialize;
export type { NextTask } from "./bindings";

/** Narrows a rejected command promise to the typed error the Rust side returns. */
export function asCmdError(e: unknown): CmdError {
  if (typeof e === "object" && e !== null && "code" in e && "message" in e) {
    const { code, message } = e as Record<"code" | "message", unknown>;
    if (typeof code === "string" && typeof message === "string") {
      return { code, message };
    }
  }
  return { code: "unknown", message: String(e) };
}
