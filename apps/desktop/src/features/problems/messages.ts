// Lint messages in the language of the interface, from the rule and its parameters (TD-29):
// the backend never sends prose (DEB-02).
import { t } from "../../lib/i18n";
import type { Problem } from "../../lib/ipc";

export function problemMessage(p: Problem): string {
  const get = (k: string) => p.params[k] ?? "";
  const reason = () => t(`references.broken.${get("reason")}` as "references.broken.missing_file", { lines: Number(get("lines")) || 0 });
  switch (p.rule) {
    case "duplicate-id":
      return t("problems.rule.duplicateId", { id: get("id"), first: get("first") });
    case "unknown-id":
      return t("problems.rule.unknownId", { id: get("id") });
    case "unknown-dependency":
      return t("problems.rule.unknownDependency", { task: get("task"), dependency: get("dependency") });
    case "criterion-without-task":
      return t("problems.rule.criterionWithoutTask", { id: get("id") });
    case "task-without-requirement":
      return t("problems.rule.taskWithoutRequirement", { task: get("task") });
    case "task-without-done-when":
      return t("problems.rule.taskWithoutDoneWhen", { task: get("task") });
    case "broken-reference":
      return t("problems.rule.brokenReference", { key: get("key"), reason: reason() });
    case "dead-link":
      return t("problems.rule.deadLink", { target: get("target"), reason: reason() });
    case "progress-mismatch":
      return t("problems.rule.progressMismatch", { phase: get("phase"), summary: get("summary"), tasks: get("tasks") });
    case "criterion-without-evidence":
      return t("problems.rule.criterionWithoutEvidence", { id: get("id") });
  }
}
