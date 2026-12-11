import { ChevronDown, ChevronRight, CircleX, History, TriangleAlert, X } from "lucide-react";
import { Fragment, useEffect, useId, useState } from "react";
import { t } from "../../lib/i18n";
import { events, type ResumeCopy, type ResumeItem } from "../../lib/ipc";
import { Button, Chip, cx, ErrorText, tooltipProps } from "../../ui";
import { type ItemProps, useRovingFocus } from "../../ui/roving";
import { type HomeFit, useHomeFit } from "../queue/home";
import { copyLabel } from "../queue/model";
import { ago, tabLabel } from "../spec-view/labels";
import { useResume } from "./store";

const RELOAD_DELAY = 300;
/** Recents under "Continuar" before "Ver mais": the queue stays in view at 960x700 (A2c), and in a
 *  shorter window (a higher zoom) fewer of them (T31). All the recents kept (8 by default) are
 *  still a click away. */
export const VISIBLE_RECENTS = 4;
const RECENTS_BY_FIT: Readonly<Record<HomeFit, number>> = { full: VISIBLE_RECENTS, short: 2, compact: 0 };

function idOf(item: ResumeItem): string {
  return `${item.project}\u0000${item.spec}`;
}

/** The spec as the reader knows it: its title, else its folder. */
function nameOf(item: ResumeItem): string {
  return item.target.state === "available" ? (item.target.found.title ?? item.spec) : item.spec;
}

/** "acme_billing · feat/retry · acme_billing-wt/retry · aba tasks". */
function whereOf(item: ResumeItem, found: ResumeCopy): string {
  const parts = [item.projectName, copyLabel(found.copy)];
  if (item.file !== null) parts.push(t("resume.tab", { tab: tabLabel(item.file) }));
  return parts.join(" · ");
}

function itemLabel(item: ResumeItem, now: number): string {
  const when = ago(item.at, now, t);
  if (item.target.state === "gone") return t("resume.goneLabel", { spec: item.spec, project: item.projectName, ago: when });
  return t("resume.itemLabel", { spec: nameOf(item), where: whereOf(item, item.target.found), ago: when });
}

/** The copy that is gone, shortened to its folder (the title names the spec already), with line
 *  breaks offered only after `/` and `-`: "…/ACME-101-invoice-retry" never breaks mid-word unless
 *  a single piece is wider than the column. The whole path is in the tooltip and read aloud. */
function GonePath({ path }: { path: string }) {
  const folder = path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;
  const pieces = `…/${folder}`.split(/(?<=[/-])/);
  return (
    <span data-gone-path className="font-code text-xs [overflow-wrap:anywhere]" {...tooltipProps(path)}>
      <span aria-hidden="true">
        {pieces.map((p, i) => (
          <Fragment key={i}>
            {p}
            {i < pieces.length - 1 ? <wbr /> : null}
          </Fragment>
        ))}
      </span>
      <span className="sr-only">{path}</span>
    </span>
  );
}

/** "Não está mais disponível" (RES-04): the copy is gone, nothing was opened; the other copies
 *  of the same spec in the same project are offered, never followed on their own. */
function Gone({ item, alternatives }: { item: ResumeItem; alternatives: ResumeCopy[] }) {
  const open = useResume((s) => s.open);
  const forget = useResume((s) => s.forget);
  return (
    <div role="group" aria-label={t("resume.goneGroup", { spec: item.spec })} className="mt-1 mb-1 ml-3 flex flex-col gap-2 border-l border-line pl-3 text-[12.5px]">
      <p className="m-0 text-muted">
        {t("resume.goneHint")} <GonePath path={item.copy} />
      </p>
      {alternatives.length > 0 ? (
        <>
          <p className="m-0 text-muted">{t("resume.alternatives", { n: alternatives.length })}</p>
          <div className="flex flex-wrap gap-1.5">
            {alternatives.map((a) => (
              <Button key={a.copy.path} className="h-7" onClick={() => open(item, a.copy)} {...tooltipProps(a.copy.path)}>
                {t("resume.openCopy", { copy: copyLabel(a.copy) })}
              </Button>
            ))}
          </div>
        </>
      ) : (
        <p className="m-0 text-muted">{t("resume.noAlternatives")}</p>
      )}
      <div>
        <Button variant="ghost" className="h-7" icon={<X aria-hidden="true" className="size-3.5" />} onClick={() => void forget(item)}>
          {t("resume.remove")}
        </Button>
      </div>
    </div>
  );
}

function Row({ item, props, now, first, folded = false }: { item: ResumeItem; props: ItemProps; now: number; first: boolean; folded?: boolean }) {
  const open = useResume((s) => s.open);
  // The first recent shows why it cannot continue; the others say so on a click, and so does the
  // first one in a short window (`folded`), where the offer would push the queue out of view.
  const [expanded, setExpanded] = useState(false);
  const target = item.target;
  const gone = target.state === "gone";
  const foldable = gone && (!first || folded);
  const showGone = gone && (foldable ? expanded : true);
  const where =
    target.state === "available"
      ? whereOf(item, target.found)
      : first && foldable && target.alternatives.length > 0
        ? `${item.projectName} · ${t("resume.otherCopies", { n: target.alternatives.length })}`
        : item.projectName;
  const goneChip = (
    <Chip tone="warn" icon={<TriangleAlert aria-hidden="true" className="size-3" />}>
      {t("resume.gone")}
    </Chip>
  );
  return (
    <li className={first ? "rounded-[var(--radius-md)] border border-line bg-panel p-1" : undefined}>
      <button
        type="button"
        {...props}
        aria-label={itemLabel(item, now)}
        aria-expanded={foldable ? expanded : undefined}
        onClick={() => (target.state === "available" ? open(item, target.found.copy) : setExpanded(!expanded))}
        className={`flex w-full flex-col gap-0.5 rounded-[var(--radius-md)] px-3 text-left hover:bg-raise focus-visible:bg-raise ${first ? "py-2" : "py-1"}`}
      >
        <span className="flex min-w-0 items-center gap-2">
          {foldable ? expanded ? <ChevronDown aria-hidden="true" className="size-3.5 flex-none text-muted" /> : <ChevronRight aria-hidden="true" className="size-3.5 flex-none text-muted" /> : null}
          <span className={first ? "min-w-0 flex-1 truncate text-[14px] font-semibold" : "max-w-[55%] min-w-0 flex-none truncate text-[13px]"}>{nameOf(item)}</span>
          {/* A recent is one line, so the first card of the queue still shows at 960x700 (Iris, T13 r2). */}
          {first ? null : <span className="min-w-0 flex-1 truncate font-code text-xs text-muted">{where}</span>}
          {target.state === "available" && target.found.issueKey && !nameOf(item).includes(target.found.issueKey) ? (
            <span className="flex-none font-code text-xs text-muted">{target.found.issueKey}</span>
          ) : null}
          {gone && !first ? goneChip : null}
          <span className="flex-none text-xs text-muted">{ago(item.at, now, t)}</span>
        </span>
        {/* In the first card the notice sits under the name, so the name keeps the line (T23: at
            200% in 960x700 it shared it and cut to "ACME-101-inv…"). The project wraps to a line
            of its own when both do not fit, and only then truncates. */}
        {first ? (
          <span data-resume-meta className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 pl-0.5">
            {gone ? goneChip : null}
            <span className="max-w-full min-w-0 truncate font-code text-xs text-muted">{where}</span>
          </span>
        ) : null}
      </button>
      {showGone ? <Gone item={item} alternatives={target.alternatives} /> : null}
    </li>
  );
}

/** "Continuar" and the recent specs, above the queue (A2c, RES-01). */
export function ResumeCard() {
  const view = useResume((s) => s.view);
  const error = useResume((s) => s.error);
  const load = useResume((s) => s.load);

  // Fresh on each visit to the home screen, and when the index changes (a copy may be gone).
  useEffect(() => {
    void load();
    let unlisten: (() => void) | null = null;
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | null = null;
    void events.specsChanged
      .listen(() => {
        if (timer !== null) return;
        timer = setTimeout(() => {
          timer = null;
          void load();
        }, RELOAD_DELAY);
      })
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      });
    return () => {
      cancelled = true;
      unlisten?.();
      if (timer !== null) clearTimeout(timer);
    };
  }, [load]);

  const [more, setMore] = useState(false);
  const moreId = useId();
  const fit = useHomeFit();
  const compact = fit === "compact";
  const visible = RECENTS_BY_FIT[fit];
  const items = view?.items ?? [];
  const [first, ...rest] = items;
  const hidden = Math.max(0, rest.length - visible);
  const shown = more ? rest : rest.slice(0, visible);
  const ids = (first ? [first, ...shown] : []).map(idOf);
  const roving = useRovingFocus<string>({ items: ids, selected: null, orientation: "vertical", loop: false, followFocus: false });
  const now = Date.now();

  // "Ver mais" stays beside the title in a compact window, where it takes no line
  // of its own and stays put once pressed, so the focus stays on it. A disclosure like
  // "Aguardando outra pessoa" in the queue.
  const besideTitle = visible === 0 && rest.length > 0;
  const toggle =
    hidden > 0 ? (
      <button
        type="button"
        aria-expanded={more}
        aria-controls={moreId}
        onClick={() => setMore(!more)}
        className={cx(
          "flex min-h-6 items-center gap-1 rounded-[var(--radius-md)] text-[12.5px] font-medium text-muted hover:bg-raise hover:text-text focus-visible:bg-raise",
          besideTitle ? "-my-0.5 px-2" : "mt-0.5 px-3",
        )}
      >
        {more ? <ChevronDown aria-hidden="true" className="size-3.5" /> : <ChevronRight aria-hidden="true" className="size-3.5" />}
        {more ? t("resume.showLess") : besideTitle ? t("resume.showRecents", { n: hidden }) : t("resume.showMore", { n: hidden })}
      </button>
    ) : null;

  if (view === null && error === null) return null;
  return (
    <section aria-labelledby="resume-title" className={compact ? "mb-4" : "mb-6"}>
      <div className="mb-2 flex items-center justify-between gap-3">
        <h2 id="resume-title" className="m-0 text-[13px] font-semibold text-muted">
          {t("resume.continue")}
        </h2>
        {besideTitle ? toggle : null}
      </div>
      {error ? (
        <p role="alert" className="m-0 flex items-center gap-2 text-[12.5px] text-err">
          <CircleX aria-hidden="true" className="size-4 flex-none" />
          <span className="text-text">
            {t("resume.loadFailed")} <ErrorText error={error} />
          </span>
          <Button onClick={() => void load()}>{t("queue.retry")}</Button>
        </p>
      ) : first === undefined ? (
        <div className="flex items-center gap-3 rounded-[var(--radius-md)] border border-dashed border-line px-4 py-3">
          <History aria-hidden="true" className="size-5 flex-none text-faint" />
          <div className="min-w-0">
            <p className="m-0 text-[13px] font-medium">{t("resume.empty")}</p>
            <p className="m-0 text-[12.5px] text-muted">{t("resume.emptyHint")}</p>
          </div>
        </div>
      ) : (
        <>
          <ul aria-label={t("resume.continue")} className="m-0 list-none p-0">
            <Row item={first} props={roving.item(idOf(first))} now={now} first folded={fit !== "full"} />
          </ul>
          {rest.length > 0 ? (
            <>
              {shown.length > 0 ? (
                <h3 id="resume-recents" className="m-0 mt-3 mb-1 px-3 text-[11px] font-semibold tracking-[.06em] text-muted uppercase">
                  {t("resume.recents")}
                </h3>
              ) : null}
              {/* Keep the list as the disclosure's target even when no recents are visible. */}
              <ul
                id={moreId}
                hidden={shown.length === 0}
                aria-labelledby={shown.length > 0 ? "resume-recents" : undefined}
                aria-label={shown.length > 0 ? undefined : t("resume.recents")}
                className={cx("m-0 list-none p-0", shown.length > 0 && "flex flex-col")}
              >
                {shown.map((item) => (
                  <Row key={idOf(item)} item={item} props={roving.item(idOf(item))} now={now} first={false} />
                ))}
              </ul>
              {besideTitle ? null : toggle}
            </>
          ) : null}
        </>
      )}
    </section>
  );
}

/** The center column at startup, until "Ao abrir" is known (RES-02): nothing, rather than the
 *  home screen for an instant before "Vazio" or the last spec. */
export function Starting() {
  return <div data-starting aria-busy="true" className="min-h-0 flex-1" />;
}

/** "Ao abrir: Vazio" (RES-02): nothing in the center column until the reader asks for it. */
export function OpenEmpty() {
  const goHome = useResume((s) => s.goHome);
  return (
    <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-2 px-10 text-center">
      <p className="m-0 text-sm font-medium">{t("resume.blankTitle")}</p>
      <p className="m-0 text-[12.5px] text-muted">{t("resume.blankHint")}</p>
      <Button className="mt-2" onClick={goHome}>
        {t("resume.goHome")}
      </Button>
    </div>
  );
}
