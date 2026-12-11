// How the core's reading of free text is shown (STA-12, STA-16): the core decides the category
// of a note and the tone of a status from the preset's vocabulary; this file only maps those
// values to a tone, an icon and a label. No screen matches status words on its own.
import type { ReactNode } from "react";
import { Ban, Check, CircleDot, HelpCircle, Hourglass, Info, UserRound } from "lucide-react";
import { t } from "../../lib/i18n";
import type { NoteCategory, StatusTone } from "../../lib/ipc";
import { Chip, type Tone, tooltipProps } from "../../ui";

const icon = (Icon: typeof Ban) => <Icon aria-hidden="true" className="size-3 flex-none" />;

export const NOTE: Record<NoteCategory, { tone: Tone; icon: ReactNode }> = {
  blocked: { tone: "warn", icon: icon(Ban) },
  review: { tone: "acc", icon: icon(UserRound) },
  ci: { tone: "neutral", icon: icon(Hourglass) },
  other: { tone: "neutral", icon: icon(Info) },
};

// Every tone has an icon, "não reconhecido" included: the same "?" as an unknown gate result.
export const STATUS: Record<StatusTone, { tone: Tone; icon: ReactNode }> = {
  stopped: { tone: "warn", icon: icon(Ban) },
  review: { tone: "acc", icon: icon(UserRound) },
  done: { tone: "ok", icon: icon(Check) },
  active: { tone: "neutral", icon: icon(CircleDot) },
  unrecognized: { tone: "neutral", icon: icon(HelpCircle) },
};

export function noteCategoryText(category: NoteCategory): string {
  return t(`tasks.noteCategory.${category}` as "tasks.noteCategory.other");
}

/** The note of a task, toned by the category the core gave it; the text is always the original. */
export function NoteBadge({ note, category }: { note: string; category: NoteCategory | null }) {
  const look = NOTE[category ?? "other"];
  const label = noteCategoryText(category ?? "other");
  return (
    <Chip tone={look.tone} icon={look.icon} className="max-w-full min-w-0 overflow-hidden">
      <span className="sr-only">{t("tasks.noteOf", { category: label })} </span>
      <span className="min-w-0 truncate" {...tooltipProps(`${label}: ${note}`)}>
        {note}
      </span>
    </Chip>
  );
}
