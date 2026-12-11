// How references look in the Ler mode (REF-04, REF-08): a real button that follows the
// reference, or a broken reference with its reason for screen readers and no action.
import { createContext, type MouseEvent, type ReactNode, useContext } from "react";
import { t } from "../../lib/i18n";
import type { ResolvedRef } from "../../lib/ipc";
import { tooltipProps } from "../../ui/Tooltip";
import { CodeRef } from "./CodeRef";

export interface RefsValue {
  byKey: ReadonlyMap<string, ResolvedRef>;
  follow: (ref: ResolvedRef) => void;
  showUses: (key: string) => void;
}

const EMPTY: RefsValue = { byKey: new Map(), follow: () => undefined, showUses: () => undefined };

/** The references of the rendered file; empty outside a spec view. */
export const RefsContext = createContext<RefsValue>(EMPTY);

/** The translated reason of a broken reference. */
export function brokenReason(ref: ResolvedRef): string {
  const code = ref.target.broken ?? "missing_definition";
  return t(`references.broken.${code}` as "references.broken.missing_definition", { n: ref.target.fileLines ?? 0 });
}

/** `span[data-ref]` of the annotated document. */
export function RefSpan({ refKey, children }: { refKey: string; children: ReactNode }) {
  const { byKey, follow } = useContext(RefsContext);
  const ref = byKey.get(refKey);
  if (!ref) return <>{children}</>;
  if (ref.target.kind === "broken") {
    const reason = brokenReason(ref);
    return (
      <span className="ref-broken" title={reason}>
        {children}
        <span className="sr-only">{t("references.brokenLabel", { reason })}</span>
      </span>
    );
  }
  if (ref.target.kind === "file" && ref.target.specFile === null && ref.target.path !== null) {
    // A path in the repository, outside the spec folder (REF-09).
    return (
      <CodeRef path={ref.target.path} line={ref.target.lines[0] ?? null}>
        {children}
      </CodeRef>
    );
  }
  const label =
    ref.target.kind === "specs" && ref.target.specs.length > 1
      ? t("references.chooseFor", { key: ref.key, n: ref.target.specs.length })
      : ref.target.kind === "decision"
        ? t("references.usesOf", { key: ref.key })
        : t("references.follow", { key: ref.key });
  return (
    <button type="button" className="ref-link" aria-label={label} {...tooltipProps(label)} onClick={() => follow(ref)}>
      {children}
    </button>
  );
}

/** `span[data-def]`: the id of a criterion, which opens "Referenciado em" (REF-05). */
export function DefChip({ refKey }: { refKey: string }) {
  const { showUses } = useContext(RefsContext);
  return (
    <button type="button" className="ref-def" aria-label={t("references.idChip", { key: refKey })} {...tooltipProps(t("references.idChip", { key: refKey }))} onClick={() => showUses(refKey)}>
      {refKey}
    </button>
  );
}

/** A relative link of the document: followed inside the app when it resolves (REF-04). */
export function RefAnchor({ href, children }: { href: string; children: ReactNode }) {
  const { byKey, follow } = useContext(RefsContext);
  const ref = byKey.get(href);
  const onClick = (e: MouseEvent<HTMLAnchorElement>) => {
    e.preventDefault();
    if (ref && ref.target.kind === "file") follow(ref);
  };
  if (ref?.target.kind === "broken") {
    const reason = brokenReason(ref);
    return (
      <a href={href} className="ref-broken" {...tooltipProps(reason)} onClick={onClick}>
        {children}
        <span className="sr-only">{t("references.brokenLabel", { reason })}</span>
      </a>
    );
  }
  return (
    <a href={href} {...tooltipProps(href)} onClick={onClick}>
      {children}
    </a>
  );
}
