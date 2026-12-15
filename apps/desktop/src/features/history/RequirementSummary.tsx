// What changed by requirement between the two copies (SKI-55, DIF-01..DIF-06), above the files of
// the comparison. Each item opens the diff of `spec.md` at its place. It never says the copies are
// equal: it only speaks of the requirements and of `spec.md`.
import { TriangleAlert } from "lucide-react";
import { useId } from "react";
import type { DiffPoint } from "../../lib/diff/codemirror";
import { t } from "../../lib/i18n";
import type { PairSide, RequirementChanges, RequirementDiff } from "../../lib/ipc";
import { cx, ErrorText, tooltipProps } from "../../ui";
import { type Roving, useRovingFocus } from "../../ui/roving";
import { useCompare } from "./compare";

interface Item {
  key: string;
  id: string;
  /** The whole line, for the tooltip and the accessible name. */
  text: string;
  point: DiffPoint | null;
}

interface Group {
  name: "changed" | "added" | "removed" | "repeated";
  items: Item[];
}

/** The tab stop of "Ver spec.md", the last item of the summary. */
const OPEN_SPEC = "open-spec";

const branchName = (branch: string | null) => branch ?? t("specView.detached");

/** The groups with something in them, in the order of the screen. */
function groupsOf(diff: RequirementDiff, changes: RequirementChanges): Group[] {
  const branch = (side: PairSide) => branchName(side === "before" ? diff.beforeBranch : diff.afterBranch);
  const point = (after: number | undefined, before: number | undefined): DiffPoint | null => (after !== undefined ? { after } : before !== undefined ? { before } : null);
  const items = (name: "changed" | "added" | "removed"): Item[] =>
    changes[name].map((r) => ({ key: `${name}:${r.id}`, id: r.id, text: r.text, point: point(r.after?.first, r.before?.first) }));
  const groups: Group[] = [
    { name: "changed", items: items("changed") },
    { name: "added", items: items("added") },
    { name: "removed", items: items("removed") },
    {
      name: "repeated",
      items: changes.repeated.map((r) => {
        const text = t("compare.requirements.repeatedIn", { id: r.id, branch: r.repeatedIn.map(branch).join(", ") });
        // The second place is the one that repeats it.
        const after = r.repeatedIn.includes("after") ? r.after[1] : undefined;
        return { key: `repeated:${r.id}`, id: r.id, text, point: point(after?.first, (r.before[1] ?? r.before[0])?.first) };
      }),
    },
  ];
  return groups.filter((g) => g.items.length > 0);
}

function headline(changes: RequirementChanges): string {
  const counts = [
    changes.changed.length > 0 ? t("compare.requirements.changedCount", { n: changes.changed.length }) : null,
    changes.added.length > 0 ? t("compare.requirements.addedCount", { n: changes.added.length }) : null,
    changes.removed.length > 0 ? t("compare.requirements.removedCount", { n: changes.removed.length }) : null,
  ].filter((c) => c !== null);
  if (counts.length > 0) return counts.join(" · ");
  // A repeated id was left out: "nenhum requisito mudou" would say more than is known.
  const none = changes.repeated.length > 0 && changes.specMd !== "identical" ? t("compare.requirements.noneCompared") : t("compare.requirements.none");
  if (changes.specMd === "identical") return `${none} ${t("compare.requirements.identical")}`;
  if (changes.specMd === "layoutOnly") return `${none} ${t("compare.requirements.layoutOnly")}`;
  return none;
}

function Row({ item, group, roving }: { item: Item; group: Group["name"]; roving: Roving<string> }) {
  const current = useCompare((s) => s.jump?.item === item.key);
  const { point } = item;
  return (
    <li>
      <button
        type="button"
        data-requirement={item.key}
        aria-current={current ? "true" : undefined}
        aria-label={group === "repeated" ? item.text : `${item.id} ${item.text}`}
        className={cx("flex min-h-7 w-full items-center gap-2 px-3 py-1 text-left text-[12.5px] -outline-offset-2", current ? "bg-raise" : "hover:bg-raise")}
        onClick={() => point && useCompare.getState().jumpTo(item.key, { ...point })}
        {...tooltipProps(item.text)}
        {...roving.item(item.key)}
      >
        {group === "repeated" ? (
          <span className="min-w-0 truncate">{item.text}</span>
        ) : (
          <>
            <span className="max-w-[50%] flex-none truncate font-code">{item.id}</span>
            <span className="min-w-0 flex-1 truncate text-muted">{item.text}</span>
          </>
        )}
      </button>
    </li>
  );
}

function Compared({ diff, changes }: { diff: RequirementDiff; changes: RequirementChanges }) {
  const id = useId();
  const groups = groupsOf(diff, changes);
  const jump = useCompare((s) => s.jump?.item ?? null);
  // Both cases have something in the line diff that no item shows.
  const elsewhere = changes.outsideChanged || changes.specMd === "layoutOnly";
  const items = [...groups.flatMap((g) => g.items.map((i) => i.key)), ...(elsewhere ? [OPEN_SPEC] : [])];
  const roving = useRovingFocus<string>({ items, selected: jump, orientation: "vertical", followFocus: false });
  return (
    <>
      <p data-requirement-counts className="m-0 px-3 pb-1 text-[12.5px]">
        {headline(changes)}
      </p>
      {groups.map((g) => (
        <div key={g.name}>
          <h4 id={`${id}-${g.name}`} className="m-0 px-3 pt-1 text-[12px] font-semibold text-muted">
            {t(`compare.requirements.${g.name}`)}
          </h4>
          <ul aria-labelledby={`${id}-${g.name}`} className="m-0 list-none p-0">
            {g.items.map((item) => (
              <Row key={item.key} item={item} group={g.name} roving={roving} />
            ))}
          </ul>
        </div>
      ))}
      {elsewhere ? (
        <p className="m-0 flex flex-wrap items-center gap-x-2 gap-y-1 px-3 pt-1 text-[12.5px]">
          {changes.outsideChanged ? (
            <span className="flex items-start gap-1.5 text-warn">
              <TriangleAlert aria-hidden="true" className="mt-0.5 size-3.5 flex-none" />
              {t("compare.requirements.outside")}
            </span>
          ) : null}
          <button type="button" className="min-h-7 text-acc hover:underline" onClick={() => useCompare.getState().select("spec.md")} {...roving.item(OPEN_SPEC)}>
            {t("compare.requirements.openSpec")}
          </button>
        </p>
      ) : null}
    </>
  );
}

function Outcome({ diff }: { diff: RequirementDiff }) {
  const { outcome } = diff;
  if (outcome.kind === "compared") return <Compared diff={diff} changes={outcome.changes} />;
  const reasons = outcome.kind === "noIds" ? [t("compare.requirements.noIds")] : outcome.unread.map((u) => t(`compare.requirements.${u.problem}`, { branch: branchName(u.branch) }));
  return (
    <>
      {reasons.map((reason, i) => (
        <p key={i} className="m-0 px-3 text-[12.5px] text-muted [overflow-wrap:anywhere]">
          {reason}
        </p>
      ))}
    </>
  );
}

export function RequirementSummary() {
  const id = useId();
  const { requirements, requirementsError } = useCompare();
  return (
    <section aria-labelledby={id} className="border-b border-line py-2">
      <h3 id={id} className="m-0 px-3 pb-1 text-[11px] font-semibold tracking-[.04em] text-faint uppercase">
        {t("compare.requirements.title")}
      </h3>
      {requirementsError ? (
        <ErrorText error={requirementsError} className="px-3 text-[12.5px] text-warn" />
      ) : requirements ? (
        <Outcome diff={requirements} />
      ) : (
        <p className="m-0 px-3 text-[12.5px] text-muted">{t("compare.requirements.loading")}</p>
      )}
    </section>
  );
}
