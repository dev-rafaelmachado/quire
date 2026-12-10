import { CircleAlert, Eye, Info, X } from "lucide-react";
import { useEffect, useRef } from "react";
import { t } from "../../lib/i18n";
import { Button, ErrorText, IconButton } from "../../ui";
import { type SeenMessage, useSeen } from "./store";

function text(m: SeenMessage): string {
  switch (m.kind) {
    case "done": {
      const { action, changed, unavailable } = m.bulk;
      const main = changed === 0 ? t("seen.nothingChanged") : t(action === "unseen" ? "seen.unseenDone" : "seen.allSeenDone", { n: changed });
      return unavailable > 0 ? `${main} ${t("seen.unavailable", { n: unavailable })}` : main;
    }
    case "undone":
      return t("seen.undone");
    case "undoGone":
      return t("seen.undoGone");
    case "off":
      return t("seen.off");
    case "failed":
      return t("seen.failed");
  }
}

function focusMenu() {
  const menu = document.querySelector<HTMLElement>("[data-seen-menu]");
  menu?.focus();
}

/** The outcome of a "Visto" action, with "Desfazer" while it can still be undone (SEEN-07), and
 *  the failure when the write did not go through (SEEN-08). The focus lands on it after the
 *  action and goes back to the "Visto" button after an undo. */
export function SeenBar({ instanceId, file }: { instanceId: number | undefined; file: string | null }) {
  const message = useSeen((s) => s.message);
  const busy = useSeen((s) => s.busy);
  const pair = useSeen((s) => s.pair);
  const newerDismissed = useSeen((s) => s.newerDismissed);
  const first = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (!message) return;
    if (message.kind === "undone" || message.kind === "undoGone") focusMenu();
    else first.current?.focus();
  }, [message]);
  const newer = pair !== null && !newerDismissed && pair.info.newer && pair.instanceId === instanceId && pair.name === file;
  const close = () => {
    useSeen.getState().dismiss();
    focusMenu();
  };
  return (
    <>
      {message?.kind === "failed" ? (
        <div role="alert" className="flex flex-none flex-wrap items-center gap-2 border-b border-line bg-err-bg px-6 py-1.5 text-[12.5px] text-err">
          <CircleAlert aria-hidden="true" className="size-4 flex-none" />
          <span className="min-w-0 flex-1">
            {text(message)} <ErrorText error={message.error} />
          </span>
          <IconButton ref={first} label={t("seen.dismiss")} icon={<X className="size-3.5" />} onClick={close} className="size-6 text-err" />
        </div>
      ) : message ? (
        <div role="status" data-seen-bar className="flex flex-none flex-wrap items-center gap-2 border-b border-line bg-acc-bg px-6 py-1.5 text-[12.5px] text-acc">
          <Eye aria-hidden="true" className="size-4 flex-none" />
          <span className="min-w-0 flex-1">{text(message)}</span>
          {message.kind === "done" && message.bulk.changed > 0 ? (
            <Button ref={first} disabled={busy} onClick={() => void useSeen.getState().undo()}>
              {t("seen.undo")}
            </Button>
          ) : null}
          <IconButton
            ref={message.kind === "done" && message.bulk.changed > 0 ? null : first}
            label={t("seen.dismiss")}
            icon={<X className="size-3.5" />}
            onClick={close}
            className="size-6 text-acc"
          />
        </div>
      ) : null}
      {newer && file !== null ? (
        <div role="status" className="flex flex-none items-center gap-2 border-b border-line bg-warn-bg px-6 py-1.5 text-[12.5px] text-warn">
          <Info aria-hidden="true" className="size-4 flex-none" />
          <span className="min-w-0 flex-1">{t("seen.newer", { file })}</span>
          <IconButton label={t("seen.dismiss")} icon={<X className="size-3.5" />} onClick={() => useSeen.getState().dismissNewer()} className="size-6 text-warn" />
        </div>
      ) : null}
    </>
  );
}
