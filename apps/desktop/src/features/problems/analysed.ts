// Which text the result of the lint is of (LED-03). The lint reads the disk and says which version
// of each file it read; the editor says which version its text came from.
import type { CmdError, LintReport, Problem } from "../../lib/ipc";
import { useEditor } from "../editor/store";
import { useProblems } from "./store";

/** The version of `name` the lint read, or undefined when it read no such file. */
export function versionOf(report: LintReport, name: string): string | undefined {
  return report.files.find((f) => f.name === name)?.fingerprint;
}

export function ofFile(report: LintReport, name: string): Problem[] {
  return report.problems.filter((p) => p.file === name);
}

export interface Lint {
  /** The last result for the copy being edited. */
  report: LintReport | null;
  error: CmdError | null;
  loading: boolean;
  /** Version of the open file in `report`. */
  version: string | undefined;
  /** The text on screen is not the one the lint read. */
  stale: boolean;
  /** Shown without colour: stale, being checked again, or the check failed. */
  muted: boolean;
}

/** The result of the lint as the file being edited sees it. */
export function useLint(): Lint {
  const buffer = useEditor((s) => s.buffer);
  const dirty = useEditor((s) => s.dirty);
  const mine = useProblems((s) => buffer !== null && s.instanceId === buffer.instanceId);
  const report = useProblems((s) => (mine ? s.report : null));
  const error = useProblems((s) => (mine ? s.error : null));
  const loading = useProblems((s) => mine && s.loading);
  const version = report && buffer ? versionOf(report, buffer.name) : undefined;
  const base = buffer?.base ?? null;
  const stale = report !== null && (dirty || (version !== undefined && base !== null && version !== base));
  return { report, error, loading, version, stale, muted: stale || loading || error !== null };
}
