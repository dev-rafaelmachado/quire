// Two copies of the spec side by side in the list, the diff of the chosen file on the right
// (HIS-07, wireframe 4). Read-only: it reads the disk, never the editor buffer.
import { Columns2, X } from "lucide-react";
import type { DiffPoint } from "../../lib/diff/codemirror";
import { DiffView } from "../../lib/diff/DiffView";
import { t } from "../../lib/i18n";
import type { InstanceSummary } from "../../lib/ipc";
import { Chip, cx, ErrorText, IconButton, type Tone } from "../../ui";
import { useEditor } from "../editor/store";
import { shortInstancePath, worktreeName } from "../spec-view/labels";
import { type CompareFile, type FileState, useCompare } from "./compare";
import { RequirementSummary } from "./RequirementSummary";

const TONE: Record<FileState, Tone> = { different: "warn", onlyLeft: "acc", onlyRight: "acc", binary: "neutral", same: "neutral" };

function name(i: InstanceSummary): string {
  return `${i.branch ?? t("specView.detached")} ${worktreeName(i)}`.trim();
}

function stateLabel(f: CompareFile): string {
  if (f.state === "different") return `±${f.changed}`;
  return t(`compare.state.${f.state}` as "compare.state.same");
}

function Body({ file, left, right, point }: { file: CompareFile; left: InstanceSummary; right: InstanceSummary; point: DiffPoint | null }) {
  switch (file.state) {
    case "same":
      return <p className="m-0 text-[13px] text-muted">{t("compare.identical", { file: file.name })}</p>;
    case "binary":
      return <p className="m-0 text-[13px] text-muted">{t("compare.binary", { file: file.name })}</p>;
    case "onlyLeft":
    case "onlyRight": {
      const where = file.state === "onlyLeft" ? left : right;
      return (
        <div className="flex flex-col gap-2">
          <p className="m-0 text-[13px] text-muted">{t("compare.onlyIn", { file: file.name, copy: name(where) })}</p>
          <DiffView after={file.right ?? ""} before={file.left ?? ""} label={t("history.diffLabel", { file: file.name })} />
        </div>
      );
    }
    case "different":
      return <DiffView after={file.right ?? ""} before={file.left ?? ""} label={t("history.diffLabel", { file: file.name })} point={point} />;
  }
}

export function CompareView() {
  const { left, right, files, selected, loading, error, jump } = useCompare();
  const dirty = useEditor((s) => s.dirty);
  if (!left || !right) return null;
  const current = files?.find((f) => f.name === selected) ?? null;
  const count = (s: FileState[]) => files?.filter((f) => s.includes(f.state)).length ?? 0;
  return (
    <section aria-label={t("compare.title")} className="flex min-h-0 flex-1 flex-col">
      <header className="flex items-center gap-2 border-b border-line px-4 py-2">
        <Columns2 aria-hidden="true" className="size-4 text-muted" />
        <h2 className="m-0 flex-1 truncate text-[13px] font-semibold" title={t("compare.heading", { left: name(left), right: name(right) })}>
          {t("compare.heading", { left: name(left), right: name(right) })}
        </h2>
        <IconButton label={t("compare.close")} icon={<X className="size-4" />} onClick={() => useCompare.getState().close()} />
      </header>
      {dirty ? (
        <p role="note" className="m-0 border-b border-line bg-warn-bg px-4 py-2 text-[12.5px] text-warn">
          {t("compare.unsaved")}
        </p>
      ) : null}
      <div className="flex min-h-0 flex-1">
        <div className="flex w-[300px] flex-none flex-col border-r border-line">
          {/* One scroller for the two copies, the summary and the files: each in its own would
              leave none of them room in a short window (SKI-55). */}
          <div className="min-h-0 flex-1 overflow-y-auto">
            {/* Branch and copy wrap instead of being cut: the two names are what tells the copies apart (T18). */}
            <dl className="m-0 border-b border-line px-3 py-2 text-xs">
              <dt className="text-faint">{t("compare.before")}</dt>
              <dd className="m-0 mb-1 font-code [overflow-wrap:anywhere]" title={left.path}>
                {name(left)} · {shortInstancePath(left.repoRoot)}
              </dd>
              <dt className="text-faint">{t("compare.after")}</dt>
              <dd className="m-0 font-code [overflow-wrap:anywhere]" title={right.path}>
                {name(right)} · {shortInstancePath(right.repoRoot)}
              </dd>
            </dl>
            <RequirementSummary />
            <h3 className="m-0 px-3 pt-2 pb-1 text-[11px] font-semibold tracking-[.04em] text-faint uppercase">
              {t("compare.filesHeading")}
            </h3>
            {error ? <ErrorText error={error} className="px-3 py-2 text-[13px] text-warn" /> : null}
            {loading ? <p className="m-0 px-3 py-2 text-[13px] text-muted">{t("compare.loading")}</p> : null}
            <ul aria-label={t("compare.files")} className="m-0 list-none p-0">
              {(files ?? []).map((f) => (
                <li key={f.name}>
                  <button
                    type="button"
                    aria-current={f.name === selected ? "true" : undefined}
                    className={cx("flex w-full items-center gap-2 px-3 py-1.5 text-left", f.name === selected ? "bg-raise" : "hover:bg-raise")}
                    onClick={() => useCompare.getState().select(f.name)}
                  >
                    <span className="min-w-0 flex-1 truncate font-code text-[12.5px]">{f.name}</span>
                    <Chip tone={TONE[f.state]} mono={f.state === "different"}>
                      {stateLabel(f)}
                    </Chip>
                  </button>
                </li>
              ))}
            </ul>
          </div>
          {files ? (
            <p role="status" className="m-0 border-t border-line px-3 py-2 text-[12px] text-muted">
              {t("compare.summary", { different: t("compare.different", { n: count(["different", "binary"]) }), same: t("compare.same", { n: count(["same"]) }), only: t("compare.only", { n: count(["onlyLeft", "onlyRight"]) }) })}
            </p>
          ) : null}
        </div>
        <div className="min-h-0 min-w-0 flex-1 overflow-y-auto px-8 py-6">{current ? <Body file={current} left={left} right={right} point={jump?.point ?? null} /> : null}</div>
      </div>
    </section>
  );
}
