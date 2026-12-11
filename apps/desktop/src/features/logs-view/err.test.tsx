// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { t } from "../../lib/i18n";
import { Chip, SaveFailure } from "../../ui";
import { NoteBadge, STATUS } from "../spec-view/state";
import { OutcomeChip } from "./outcome";

afterEach(cleanup);

const chipOf = (text: string) => screen.getByText(text).closest("span.inline-flex") as HTMLElement;
const iconOf = (chip: HTMLElement) => chip.querySelector("svg")?.getAttribute("class") ?? "";

describe("failure colour (ERR-02, ERR-04)", () => {
  it("a failed gate and a task awaiting review differ by icon and word, not colour alone", () => {
    // The mixed fixture: one failed gate next to a task that waits for a person.
    render(
      <div>
        <OutcomeChip outcome="failed" />
        <Chip tone={STATUS.review.tone} icon={STATUS.review.icon}>
          {t("specView.statusTone.review")}
        </Chip>
      </div>,
    );
    const failed = chipOf(t("logs.outcome.failed"));
    const review = chipOf(t("specView.statusTone.review"));
    expect(failed.className).toContain("text-err");
    expect(review.className).not.toContain("text-err");
    expect(iconOf(failed)).toMatch(/lucide-x\b/);
    expect(iconOf(review)).not.toBe(iconOf(failed));
    expect(failed.textContent).not.toBe(review.textContent);
  });

  it("a blocked note keeps the warning colour", () => {
    render(<NoteBadge note="esperando o time de dados" category="blocked" />);
    const chip = screen.getByText("esperando o time de dados").closest("span.inline-flex") as HTMLElement;
    expect(chip.className).toContain("text-warn");
    expect(chip.className).not.toContain("text-err");
  });

  it("a failed save says so with an icon and a word", () => {
    render(<SaveFailure error={{ code: "write_read_only", message: "" }} />);
    const alert = screen.getByRole("alert");
    expect(alert.className).toContain("text-err");
    expect(alert.textContent).toContain(t("editor.saveFailed"));
    expect(alert.querySelector("svg")).not.toBeNull();
  });
});
