// The history of the open spec, in place of the file (HIS-01..HIS-04, HIS-06): the commits on
// the left, and on the right a commit, a file in a commit (read-only, as in the Ler mode) or a
// comparison. Never editable; "Voltar à versão atual" returns to the file on disk.
import { History, X } from "lucide-react";
import { useMemo } from "react";
import { DiffView } from "../../lib/diff/DiffView";
import { t } from "../../lib/i18n";
import type { CmdError, Commit } from "../../lib/ipc";
import { buildDoc, toHast } from "../../lib/markdown/pipeline";
import { Markdown } from "../../lib/markdown/Markdown";
import { Button, cx, ErrorText, IconButton } from "../../ui";
import { formatWhen } from "../logs-view/format";
import { useSpecView } from "../spec-view/store";
import { commitDate, type FileDiff, useHistory } from "./store";

const NO_SECTIONS: ReadonlySet<string> = new Set();

function when(c: Commit): string {
  return formatWhen(commitDate(c.time));
}

/** The errors that can pass: by waiting, by bringing the content or with a newer `git`. */
const CAN_RETRY = [
  "git_timeout",
  "git_failed",
  "cancelled",
  "content_not_local",
  "partial_clone_old_git",
  "clone_not_checked",
  "git_config_includes",
  "git_config_not_checked",
];

/** An error with "Tentar de novo" for the ones that can pass (HIS-06). */
function Failure({ error, onRetry }: { error: CmdError; onRetry: () => void }) {
  const retry = CAN_RETRY.includes(error.code);
  return (
    <div role="alert" className="flex flex-wrap items-center gap-2 px-3 py-2 text-[13px] text-warn">
      <ErrorText error={error} />
      {retry ? (
        <Button onClick={onRetry} className="h-7 px-2 text-[12px]">
          {t("history.retry")}
        </Button>
      ) : null}
    </div>
  );
}

function CommitList() {
  const commits = useHistory((s) => s.commits);
  const selected = useHistory((s) => s.selected);
  const more = useHistory((s) => s.more);
  const partial = useHistory((s) => s.partial);
  const shallow = useHistory((s) => s.shallow);
  const loading = useHistory((s) => s.listLoading);
  const error = useHistory((s) => s.listError);
  const instanceId = useHistory((s) => s.instanceId);
  const pane = useHistory((s) => s.pane);
  const { toggleSelect, openCommit, loadMore, retryList, compareSelected, compareWithDisk } = useHistory.getState();
  return (
    <div className="flex min-h-0 w-[360px] flex-none flex-col border-r border-line">
      <div className="flex flex-wrap gap-2 border-b border-line px-3 py-2">
        <Button disabled={selected.length !== 2} onClick={() => void compareSelected()} className="h-7 px-2 text-[12px]">
          {t("history.compareTwo")}
        </Button>
        <Button disabled={selected.length !== 1} onClick={() => selected[0] && void compareWithDisk(selected[0])} className="h-7 px-2 text-[12px]">
          {t("history.compareDisk")}
        </Button>
      </div>
      {partial ? (
        <div role="status" className="flex items-center gap-2 px-3 py-2 text-[12px] text-warn">
          {t("history.partial")}
          <Button onClick={() => void retryList()} className="h-6 px-2 text-xs">
            {t("history.retry")}
          </Button>
        </div>
      ) : null}
      {error ? <Failure error={error} onRetry={() => void retryList()} /> : null}
      <ul aria-label={t("history.commits")} className="m-0 min-h-0 flex-1 list-none overflow-y-auto p-0">
        {commits.map((c) => {
          const active = pane.kind === "commit" && pane.detail?.commit.hash === c.hash;
          return (
            <li key={c.hash} className={cx("flex items-start gap-2 border-b border-line px-3 py-2", active ? "bg-raise" : null)}>
              <input
                type="checkbox"
                className="mt-1"
                aria-label={t("history.select", { hash: c.short })}
                checked={selected.includes(c.hash)}
                onChange={() => toggleSelect(c.hash)}
              />
              <button type="button" className="min-w-0 flex-1 text-left" onClick={() => instanceId !== null && void openCommit(instanceId, c.hash)}>
                <span className="block truncate text-[13px]">{c.subject}</span>
                <span className="block font-code text-xs text-muted">
                  <span className="text-acc">{c.short}</span> · {when(c)} · {c.author}
                </span>
              </button>
            </li>
          );
        })}
        {!loading && !error && commits.length === 0 ? <li className="px-3 py-3 text-[13px] text-muted">{t("history.empty")}</li> : null}
        {loading ? <li className="px-3 py-3 text-[13px] text-muted">{t("history.loading")}</li> : null}
        {shallow && !more ? <li className="px-3 py-2 text-[12px] text-muted">{t("history.shallow")}</li> : null}
      </ul>
      {more && !loading ? (
        <div className="border-t border-line px-3 py-2">
          <Button onClick={() => void loadMore()} className="h-7 w-full text-[12px]">
            {t("history.more")}
          </Button>
        </div>
      ) : null}
    </div>
  );
}

function Diffs({ files }: { files: FileDiff[] }) {
  if (files.length === 0) return <p className="m-0 text-[13px] text-muted">{t("history.noChanges")}</p>;
  return (
    <div className="flex flex-col gap-4">
      {files.map((f) => (
        <section key={f.name} aria-label={f.name}>
          <h3 className="m-0 mb-1.5 flex items-center gap-2 font-code text-[12.5px]">
            {f.name}
            <span className="font-sans text-xs text-muted">{t(`history.status.${f.status}` as "history.status.modified")}</span>
          </h3>
          {f.notLocal ? (
            <p role="note" className="m-0 text-[13px] text-warn">
              {t("history.notLocal")}
            </p>
          ) : (
            <DiffView after={f.after ?? ""} before={f.before ?? ""} label={t("history.diffLabel", { file: f.name })} />
          )}
        </section>
      ))}
    </div>
  );
}

function backToCurrent(file: string | null) {
  useHistory.getState().close();
  if (file) useSpecView.getState().selectTab(file);
}

function Pane() {
  const pane = useHistory((s) => s.pane);
  const loading = useHistory((s) => s.paneLoading);
  const error = useHistory((s) => s.paneError);
  const { retryPane, openFile } = useHistory.getState();
  const fileDoc = useMemo(() => (pane.kind === "file" && pane.text !== null ? buildDoc(toHast(pane.text)) : null), [pane]);
  if (error) return <Failure error={error} onRetry={() => void retryPane()} />;
  if (loading) return <p className="m-0 px-1 text-[13px] text-muted">{t("history.loading")}</p>;
  switch (pane.kind) {
    case "none":
      return <p className="m-0 text-[13px] text-muted">{t("history.hint")}</p>;
    case "commit": {
      const d = pane.detail;
      if (!d) return null;
      const specFiles: FileDiff[] = d.specFiles.map((f) => ({
        name: f.path.slice(f.path.lastIndexOf("/") + 1),
        // A side that is not on this machine is `null` too, so there the status comes from the list.
        status: f.notLocal
          ? (d.files.find((c) => c.path === f.path)?.status ?? "modified")
          : f.before === null
            ? "added"
            : f.after === null
              ? "deleted"
              : "modified",
        before: f.before,
        after: f.after,
        notLocal: f.notLocal,
      }));
      return (
        <div className="flex flex-col gap-4">
          <header>
            <h2 className="m-0 text-[16px] font-semibold">{d.commit.subject}</h2>
            <p className="m-0 mt-1 font-code text-[12px] text-muted">
              <span className="text-acc">{d.commit.hash}</span> · {when(d.commit)} · {d.commit.author}
            </p>
            {d.body.trim() ? <pre className="m-0 mt-2 font-sans text-[13px] whitespace-pre-wrap text-muted">{d.body.trim()}</pre> : null}
          </header>
          <section aria-label={t("history.changed")}>
            <h3 className="m-0 mb-1 text-[11px] font-semibold tracking-[.04em] text-faint uppercase">{t("history.changed")}</h3>
            <ul className="m-0 list-none p-0 font-code text-[12px]">
              {d.files.map((f) => (
                <li key={f.path}>
                  <span className="inline-block w-24 font-sans text-xs text-muted">{t(`history.status.${f.status}` as "history.status.modified")}</span>
                  {f.oldPath ? `${f.oldPath} → ` : ""}
                  {f.path}
                </li>
              ))}
            </ul>
          </section>
          <div className="flex flex-wrap gap-2">
            {specFiles
              .filter((f) => f.after !== null)
              .map((f) => (
                <Button key={f.name} onClick={() => void openFile(d.commit, f.name)} className="h-7 px-2 text-[12px]">
                  {t("history.viewAt", { file: f.name, hash: d.commit.short })}
                </Button>
              ))}
          </div>
          <Diffs files={specFiles} />
        </div>
      );
    }
    case "file":
      return (
        <div>
          <div role="note" className="mb-6 flex flex-wrap items-center gap-3 rounded-[var(--radius-md)] border border-line bg-panel px-3 py-2 text-[13px]">
            <History aria-hidden="true" className="size-4 text-acc" />
            <span>
              {t("history.fileBanner", { file: pane.file })} <span className="font-code text-acc">{pane.commit.short}</span> · {when(pane.commit)}
            </span>
            <span className="flex-1" />
            <Button onClick={() => backToCurrent(pane.file)} className="h-7 px-2 text-[12px]">
              {t("history.backToCurrent")}
            </Button>
          </div>
          {fileDoc ? <Markdown doc={fileDoc} collapsed={NO_SECTIONS} onToggle={() => undefined} /> : <p className="m-0 text-muted">{t("history.fileAbsent")}</p>}
        </div>
      );
    case "compare":
      return (
        <div className="flex flex-col gap-4">
          <h2 className="m-0 text-[15px] font-semibold">
            {pane.to
              ? t("history.compareTitle", { from: pane.from.short, to: pane.to.short })
              : t("history.compareDiskTitle", { from: pane.from.short })}
          </h2>
          {pane.files ? <Diffs files={pane.files} /> : null}
        </div>
      );
  }
}

export function HistoryView() {
  const file = useSpecView((s) => s.file);
  return (
    <section aria-label={t("history.title")} className="flex min-h-0 flex-1 flex-col">
      <header className="flex items-center gap-2 border-b border-line px-4 py-2">
        <History aria-hidden="true" className="size-4 text-muted" />
        <h2 className="m-0 flex-1 text-[13px] font-semibold">{t("history.title")}</h2>
        <Button onClick={() => backToCurrent(file)} className="h-7 px-2 text-[12px]">
          {t("history.backToCurrent")}
        </Button>
        <IconButton label={t("history.close")} icon={<X className="size-4" />} onClick={() => useHistory.getState().close()} />
      </header>
      <div className="flex min-h-0 flex-1">
        <CommitList />
        <div className="min-h-0 min-w-0 flex-1 overflow-y-auto px-8 py-6">
          <Pane />
        </div>
      </div>
    </section>
  );
}
