import { AlertTriangle, FileText, RotateCw } from "lucide-react";
import { Component, type ErrorInfo, type ReactNode } from "react";
import { t } from "../../lib/i18n";
import { CodeBlock } from "../../lib/markdown/CodeBlock";
import { Button, cx, ErrorDetail } from "../../ui";

interface TabBoundaryProps {
  /** A new tab, file or copy starts clean: the failure belongs to what was shown. */
  resetKey: string;
  /** Name of what failed, for the message. */
  name: string;
  /** The raw text, for "Abrir como texto"; without it the action is not offered. */
  text?: string | null | undefined;
  /** Reads the file again before drawing it again. */
  onReload?: () => void;
  /** A side panel: a one-line message, no actions but reload. */
  compact?: boolean;
  /** Drawn inside the reading column, which already has the margins. */
  inColumn?: boolean;
  children: ReactNode;
}

interface TabBoundaryState {
  error: Error | null;
  asText: boolean;
}

/** Keeps a render error inside one tab or panel: the message, the file as plain text and a
 *  reload, while the tabs, the sidebar and the rest of the window stay up. */
export class TabBoundary extends Component<TabBoundaryProps, TabBoundaryState> {
  override state: TabBoundaryState = { error: null, asText: false };

  static getDerivedStateFromError(error: unknown): Partial<TabBoundaryState> {
    return { error: error instanceof Error ? error : new Error(String(error)) };
  }

  override componentDidCatch(error: unknown, info: ErrorInfo) {
    // Never hidden: the console keeps the error and where it happened.
    console.error("Quire: falha ao desenhar", this.props.name, error, info.componentStack);
  }

  override componentDidUpdate(prev: TabBoundaryProps) {
    if (prev.resetKey !== this.props.resetKey && (this.state.error || this.state.asText)) this.setState({ error: null, asText: false });
  }

  private reload = () => {
    this.props.onReload?.();
    this.setState({ error: null, asText: false });
  };

  override render() {
    const { error, asText } = this.state;
    const { name, text, compact, inColumn } = this.props;
    if (!error) return this.props.children;
    const margins = inColumn ? undefined : "px-10 pt-9 pb-24";
    // The tone is on the icon only, as in the other states of a tab. Drawing failed, which is not
    // a failed gate or save: `--warn`.
    const icon = <AlertTriangle aria-hidden="true" className="size-4 flex-none text-warn" />;
    const detail = <ErrorDetail error={{ code: "render", message: error.message }} />;
    const reload = (
      <Button icon={<RotateCw aria-hidden="true" className="size-4" />} onClick={this.reload}>
        {t("specView.crash.reload")}
      </Button>
    );
    if (compact) {
      return (
        <div role="alert" className="flex flex-col items-start gap-2 px-4 py-4 text-[12.5px]">
          <p className="m-0 flex items-center gap-2 font-medium">
            {icon}
            {t("specView.crash.panel")}
          </p>
          {detail}
          {reload}
        </div>
      );
    }
    if (asText && typeof text === "string") {
      return (
        <div className={margins}>
          <div className="mb-4 flex flex-wrap items-center gap-3">
            <p role="status" className="m-0 flex items-center gap-2 text-[12.5px] text-muted">
              {icon}
              {t("specView.crash.textNote", { name })}
            </p>
            {reload}
          </div>
          <div className="max-w-[960px]">
            <CodeBlock code={text} lang="" plain />
          </div>
        </div>
      );
    }
    return (
      <div className={margins}>
        <section
          role="alert"
          aria-labelledby="tab-crash-title"
          className={cx("flex max-w-[620px] flex-col items-start gap-3 rounded-[var(--radius-lg)] border border-line bg-panel px-6 py-5", inColumn && "mx-auto")}
        >
          <h2 id="tab-crash-title" className="m-0 flex items-center gap-2 text-[15px] font-semibold">
            {icon}
            {t("specView.crash.title")}
          </h2>
          <p className="m-0 text-[13px] text-muted">{t("specView.crash.hint", { name })}</p>
          <div className="text-[12.5px]">{detail}</div>
          <div className="flex flex-wrap gap-2">
            {typeof text === "string" ? (
              <Button icon={<FileText aria-hidden="true" className="size-4" />} onClick={() => this.setState({ asText: true })}>
                {t("specView.crash.asText")}
              </Button>
            ) : null}
            {reload}
          </div>
        </section>
      </div>
    );
  }
}
