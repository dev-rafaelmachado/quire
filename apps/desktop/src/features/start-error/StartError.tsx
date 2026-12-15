import { CircleX, X } from "lucide-react";
import { useId } from "react";
import { applyConfiguredTheme } from "../../app/theme";
import { type MessageKey, t } from "../../lib/i18n";
import { errorText } from "../../lib/i18n/errors";
import { applyConfiguredLanguage } from "../../lib/i18n/locale";
import type { StartErrorView } from "../../lib/ipc";
import { closeWindow } from "../../lib/window";
import { Button, ErrorDetail } from "../../ui";

declare global {
  interface Window {
    /** Set by the shell before the page loads when the app could not start (`start_error.rs`). */
    __QUIRE_START_ERROR__?: StartErrorView;
  }
}

/** Why the app could not start, or `null` when it did. */
export function startError(): StartErrorView | null {
  return window.__QUIRE_START_ERROR__ ?? null;
}

/** The language and the theme of the config, read before the start stopped. */
export function applyStartError(view: StartErrorView): void {
  applyConfiguredLanguage(view.language);
  applyConfiguredTheme(view.theme);
}

/** What to do, when it is not what every refusal of QUIRE_INDEX asks for. */
const FIX: Readonly<Record<string, MessageKey>> = {
  index_env_outside_profile: "startError.fixProfile",
  no_data_dir: "startError.fixNoDataDir",
  index_open: "startError.fixIndexOpen",
};

/** In place of the app when it could not start (MSG-02): nothing of the app runs behind it, so
 *  it only says why and closes. */
export function StartError({ view }: { view: StartErrorView }) {
  const { code } = view.error;
  const title = useId();
  const about = useId();
  return (
    <main aria-labelledby={title} className="flex h-full flex-col gap-4 overflow-y-auto px-8 py-7">
      <header className="flex items-center gap-2.5">
        <CircleX aria-hidden="true" className="size-5 flex-none text-err" />
        <h1 id={title} className="m-0 text-lg font-semibold">
          {t("startError.title")}
        </h1>
      </header>
      <div id={about} className="flex flex-col gap-3 leading-relaxed">
        <p className="m-0">{t("errors.cause", { cause: errorText(view.error) })}</p>
        {view.path || view.place ? (
          <dl className="m-0 grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 rounded-[var(--radius-md)] border border-line bg-panel px-3 py-2">
            {view.path ? <Place label={t("startError.path")} path={view.path} /> : null}
            {view.place ? <Place label={t(code === "index_env_in_repository" ? "startError.repository" : "startError.leadsTo")} path={view.place} /> : null}
          </dl>
        ) : null}
        <p className="m-0">{t(FIX[code] ?? "startError.fixIndexEnv")}</p>
      </div>
      <div className="text-xs">
        <ErrorDetail error={view.error} />
      </div>
      <footer className="mt-auto flex justify-end">
        <Button autoFocus aria-describedby={about} icon={<X aria-hidden="true" className="size-3.5" />} onClick={closeWindow}>
          {t("startError.close")}
        </Button>
      </footer>
    </main>
  );
}

function Place({ label, path }: { label: string; path: string }) {
  return (
    <>
      <dt className="text-muted">{label}</dt>
      <dd className="m-0 font-code text-xs leading-[inherit] break-all">{path}</dd>
    </>
  );
}
