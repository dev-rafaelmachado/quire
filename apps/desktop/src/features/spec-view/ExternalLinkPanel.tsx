// The panel of a link C4a left out of the spec (C4b, SCU-01 to SCU-04): where the link is, where
// it leads, and what the session allows for that destination. Nothing of the destination is
// read before "Abrir para leitura"; editing needs "Permitir edição" for the same destination.
// The backend keeps and checks the choice (SCU-05): these buttons only ask for it.
import { ArrowRight, CornerDownLeft, Eye, FileQuestion, Link2Off, Lock, LockOpen, Pencil, SquareArrowOutUpRight } from "lucide-react";
import { Fragment, type ReactNode, useEffect } from "react";
import { create } from "zustand";
import { t } from "../../lib/i18n";
import type { Access, ExternalLink } from "../../lib/ipc";
import { Button, cx, ErrorText } from "../../ui";
import { useEditor } from "../editor/store";
import { guard } from "../unsaved/store";
import { useSpecView } from "./store";

type Shown = "closed" | Access;

function shownAccess(link: ExternalLink): Shown {
  return link.access ?? "closed";
}

const ICON = "size-4 flex-none";

function title(link: ExternalLink): { icon: ReactNode; text: string } {
  switch (link.state) {
    case "external":
      return { icon: <SquareArrowOutUpRight aria-hidden="true" className={cx(ICON, "text-warn")} />, text: t("specView.external.title") };
    case "broken":
      return { icon: <Link2Off aria-hidden="true" className={cx(ICON, "text-warn")} />, text: t("specView.external.brokenTitle") };
    case "notAFile":
      return { icon: <FileQuestion aria-hidden="true" className={cx(ICON, "text-muted")} />, text: t("specView.external.notAFileTitle") };
    case "internal":
      return { icon: <CornerDownLeft aria-hidden="true" className={cx(ICON, "text-muted")} />, text: t("specView.external.internalTitle") };
  }
}

function note(link: ExternalLink): string {
  if (link.state === "broken") return t(link.changed ? "specView.external.changedNoteBroken" : "specView.external.brokenNote");
  if (link.state === "notAFile") return t("specView.external.notAFileNote");
  if (link.state === "internal") return t("specView.external.internalNote");
  if (link.changed) return t("specView.external.changedNote");
  const access = shownAccess(link);
  if (access === "read") return t(link.editable ? "specView.external.readNote" : "specView.external.editOnlyMarkdown");
  if (access === "edit") return t("specView.external.editNote");
  return t("specView.external.closedNote");
}

function stateText(access: Shown): string {
  if (access === "read") return t("specView.external.state.read");
  if (access === "edit") return t("specView.external.state.edit");
  return t("specView.external.state.closed");
}

function stateIcon(access: Shown): ReactNode {
  if (access === "read") return <Eye aria-hidden="true" className="size-3.5 flex-none" />;
  if (access === "edit") return <LockOpen aria-hidden="true" className="size-3.5 flex-none" />;
  return <Lock aria-hidden="true" className="size-3.5 flex-none" />;
}

/** A path that wraps after its separators: a long destination breaks between folders, and in
 *  the middle of a name only when that name alone is wider than the column. */
function PathText({ path }: { path: string }) {
  const pieces = path.split(/(?<=[\\/])/);
  return (
    <dd className="m-0 font-code [overflow-wrap:anywhere]">
      {pieces.map((p, i) => (
        <Fragment key={i}>
          {p}
          {i < pieces.length - 1 ? <wbr /> : null}
        </Fragment>
      ))}
    </dd>
  );
}

/** The row of choices of the panel shown. One panel at a time: the full one, or the strip above
 *  the editor; a choice can swap one for the other, so the row is kept here, not in a ref of
 *  the instance that was clicked. */
let actionsRow: HTMLDivElement | null = null;
const keepActions = (el: HTMLDivElement | null) => {
  actionsRow = el;
};

/** After a choice the button used goes away (or was disabled while waiting): focus goes to the
 *  first choice of the new state, not to the start of the document. Once the choice is applied
 *  and React has drawn it; and only when the focus was lost or is still in the row, so a user
 *  who moved on meanwhile keeps their place. */
function focusActions() {
  setTimeout(() => {
    const active = document.activeElement;
    if (!actionsRow || (active && active !== document.body && !actionsRow.contains(active))) return;
    actionsRow.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
  }, 0);
}

/** What the live region says now; `seq` makes the same sentence said twice heard twice. */
const useAccessLive = create<{ message: { text: string; seq: number } | null }>(() => ({ message: null }));
let liveSeq = 0;

/** Says that editing `name` was allowed (AJU-07), once its editor is open: the editor takes the
 *  focus then, and a screen reader drops what it was saying when the focus moves. */
function announceEditing(name: string) {
  const stop = useEditor.subscribe((s) => {
    if (s.mode !== "read" && s.buffer?.name === name && s.getText === null) return;
    stop();
    if (s.mode === "read" || s.buffer?.name !== name) return;
    setTimeout(() => {
      const { link } = useSpecView.getState();
      if (link?.name !== name || link.access !== "edit") return;
      useAccessLive.setState({ message: { text: t("specView.external.editAllowed", { name }), seq: ++liveSeq } });
    }, 0);
  });
}

/** The polite live region of the choices. Apart from the panel: the choice swaps the full panel
 *  for the strip, and a region that comes with its text already in it may not be read. */
export function AccessLive() {
  const message = useAccessLive((s) => s.message);
  const editing = useSpecView((s) => (s.link?.access === "edit" ? s.link.name : null));
  useEffect(() => () => useAccessLive.setState({ message: null }), [editing]);
  return (
    <div data-access-live aria-live="polite" aria-atomic="true" className="sr-only">
      {message ? <span key={message.seq}>{message.text}</span> : null}
    </div>
  );
}

/** The link shown in the center column, with its choices. `compact` is the strip above the
 *  editor: same facts, no "open" actions. */
export function ExternalLinkPanel({ compact = false }: { compact?: boolean }) {
  const link = useSpecView((s) => s.link);
  const error = useSpecView((s) => s.linkError);
  const busy = useSpecView((s) => s.linkBusy);
  if (!link) return null;
  const head = title(link);
  const access = shownAccess(link);
  const external = link.state === "external";
  // A choice refused because the link now leads elsewhere: the note already says so ("O link
  // passou a apontar…"), so it is the one message, announced as the answer to the click.
  const repointed = error !== null && link.changed && (error.code === "external_changed" || error.code === "broken_link");

  // Each choice reloads the editor (the store asks the backend again), so its lock and reason
  // follow the access: the lock goes away only for the destination allowed.
  const openRead = async () => {
    await useSpecView.getState().chooseLink("read");
    focusActions();
  };
  // Editing opens the editor, which takes the focus (as "Editar" does); otherwise the panel keeps it.
  const allowEdit = async () => {
    const allowed = await useSpecView.getState().chooseLink("edit");
    const editor = useEditor.getState();
    if (allowed && editor.buffer?.name === link.name && editor.buffer.locked === null) {
      announceEditing(link.name);
      editor.setMode("edit");
      return;
    }
    focusActions();
  };
  const revoke = () =>
    guard(async () => {
      await useSpecView.getState().revokeLink();
      useEditor.getState().setMode("read");
      focusActions();
    });

  return (
    <section
      aria-label={t("specView.external.label", { name: link.name })}
      className={cx(
        "flex flex-none flex-col gap-2 border-b border-line bg-warn-bg/40",
        compact ? "px-6 py-2" : "px-6 py-4",
      )}
    >
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <h2 className="m-0 flex items-center gap-2 text-[14px] font-semibold">
          {head.icon}
          {head.text}
        </h2>
        {external ? (
          <span className="inline-flex items-center gap-1.5 rounded-[var(--radius-md)] bg-raise px-2 py-0.5 text-[12px] text-text">
            {stateIcon(access)}
            {t("specView.external.stateLabel", { state: stateText(access) })}
          </span>
        ) : null}
      </div>
      <dl className="m-0 grid grid-cols-[max-content_1fr] gap-x-3 gap-y-0.5 text-[12.5px]">
        <dt className="text-muted">{t("specView.external.origin")}</dt>
        <PathText path={link.origin} />
        {link.destination ? (
          <>
            <dt className="flex items-center gap-1 self-start text-muted">
              <ArrowRight aria-hidden="true" className="size-3 flex-none" />
              {t("specView.external.destination")}
            </dt>
            <PathText path={link.destination} />
          </>
        ) : null}
        {!compact && (!link.destination || link.written !== link.destination) ? (
          <>
            <dt className="text-muted">{t("specView.external.written")}</dt>
            <PathText path={link.written ?? t("specView.external.unknown")} />
          </>
        ) : null}
      </dl>
      <p role={repointed ? "alert" : "note"} className={cx("m-0 text-[12.5px]", link.changed || link.state === "broken" ? "text-warn" : "text-muted")}>
        {note(link)}
      </p>
      {/* A repointed link has no access: the choice starts over for the new destination. */}
      {external ? (
        <div ref={keepActions} className="flex flex-wrap gap-2">
          {access === "closed" ? (
            <Button icon={<Eye aria-hidden="true" className="size-4" />} disabled={busy} onClick={() => void openRead()}>
              {t("specView.external.openRead")}
            </Button>
          ) : null}
          {access === "read" && link.editable ? (
            <Button icon={<Pencil aria-hidden="true" className="size-4" />} disabled={busy} onClick={() => void allowEdit()}>
              {t("specView.external.allowEdit")}
            </Button>
          ) : null}
          {access !== "closed" ? (
            <Button variant="ghost" icon={<Lock aria-hidden="true" className="size-4" />} disabled={busy} onClick={revoke}>
              {t("specView.external.revoke")}
            </Button>
          ) : null}
        </div>
      ) : null}
      {error && !repointed ? (
        <p role="alert" className="m-0 text-[12.5px] text-warn">
          {t("specView.external.failed")} <ErrorText error={error} />
        </p>
      ) : null}
    </section>
  );
}
