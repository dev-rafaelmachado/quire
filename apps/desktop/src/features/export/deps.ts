// The real outside of the export builder: Shiki and Mermaid of the app, images by the backend.
import { commands } from "../../lib/ipc";
import { highlightLight } from "../../lib/markdown/highlight";
import { renderMermaidForExport } from "../../lib/markdown/mermaid";
import { type ExportDeps, UI_FONT } from "./build";

export function appDeps(instanceId: number): ExportDeps {
  return {
    mermaid: (code) => renderMermaidForExport(code, UI_FONT),
    highlight: (code, lang) => highlightLight(code, lang),
    image: (name) =>
      commands
        .exportImage(instanceId, name)
        .then((r) => (r.kind === "embedded" ? r.url : r.kind === "omitted" ? { omitted: r.reason } : null))
        .catch(() => null),
  };
}
