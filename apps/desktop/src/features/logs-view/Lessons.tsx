import { X } from "lucide-react";
import type { Lesson, LessonsView } from "../../lib/ipc";
import { commands, type RefTarget } from "../../lib/ipc";
import { t } from "../../lib/i18n";
import { Chip, type Tone, tooltipProps } from "../../ui";
import { SkippedNotice } from "./GatesPanel";
import { useReferences } from "../references/store";
import { useSpecView } from "../spec-view/store";
import { displayed } from "../spec-view/labels";
import { useNavigation } from "../navigation/store";
import { CodeRef } from "../references/CodeRef";
import { useEffect, useState } from "react";

function signalTone(signal: string | null): Tone {
  if (!signal) return "neutral";
  if (/fail/.test(signal)) return "err";
  if (/gap/.test(signal) && signal.startsWith("ac")) return "acc";
  return "neutral";
}

function LessonCard({ lesson }: { lesson: Lesson }) {
  return (
    // Long scopes, paths and sources wrap inside the card instead of widening the column (RL-03).
    <article className="flex min-w-0 flex-col gap-2.5 rounded-[var(--radius-lg)] border border-line bg-panel p-3.5">
      <div className="flex flex-wrap items-center gap-2">
        {lesson.signal ? (
          <span aria-label={t("logs.signal", { signal: lesson.signal })}>
            <Chip mono tone={signalTone(lesson.signal)} icon={signalTone(lesson.signal) === "err" ? <X aria-hidden="true" className="size-3" /> : undefined}>
              {lesson.signal}
            </Chip>
          </span>
        ) : null}
        {lesson.scope ? <span className="min-w-0 font-code text-xs [overflow-wrap:anywhere] text-faint">{lesson.scope}</span> : null}
      </div>
      {lesson.text ? <p className="m-0 text-[13px] leading-relaxed [overflow-wrap:anywhere]">{lesson.text}</p> : null}
      {lesson.source && /^[A-Z]{2,5}-\d{2}$/.test(lesson.source.trim()) ? (
        // A requirement id leads to its criterion (REF-04).
        <button
          type="button"
          className="self-start text-left font-code text-xs break-all text-acc underline"
          aria-label={t("references.follow", { key: lesson.source.trim() })}
          {...tooltipProps(t("logs.source", { source: lesson.source }))}
          onClick={() => void useReferences.getState().followRequirement(lesson.source?.trim() ?? "")}
        >
          {lesson.source}
        </button>
      ) : lesson.source && /:\d+$/.test(lesson.source.trim()) ? (
        // A path:line: the spec's own file opens in its tab; code gets the actions (REF-09).
        <LessonPath source={lesson.source.trim()} />
      ) : lesson.source ? (
        <span className="font-code text-xs break-all text-acc" title={t("logs.source", { source: lesson.source })}>
          {lesson.source}
        </span>
      ) : null}
    </article>
  );
}

/** Lessons as cards: signal, scope, text and source (LOG-03). */
export function LessonCards({ lessons }: { lessons: readonly Lesson[] }) {
  if (lessons.length === 0) return <p className="m-0 text-muted">{t("logs.noLessons")}</p>;
  return (
    <div className="flex flex-col gap-2.5">
      {lessons.map((l, i) => (
        <LessonCard key={i} lesson={l} />
      ))}
    </div>
  );
}

/** Center of the lessons tab. */
export function LessonsPanel({ lessons }: { lessons: LessonsView }) {
  return (
    <>
      <SkippedNotice file="lessons.jsonl" skipped={lessons.skipped} lines={lessons.skippedLines} />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="max-w-[736px] px-10 pt-6 pb-24">
          <LessonCards lessons={lessons.lessons} />
        </div>
      </div>
    </>
  );
}

/** Right column of the gates tab (wireframe 3). */
export function LessonsAside({ lessons, onOpen }: { lessons: LessonsView; onOpen: () => void }) {
  return (
    <section aria-label={t("logs.lessons")} className="flex min-h-0 flex-1 flex-col">
      <div className="flex flex-none items-center gap-2 px-4 pt-4 pb-3">
        <h2 className="m-0 text-[11px] font-semibold tracking-[.06em] text-faint uppercase">{t("logs.lessons")}</h2>
        <Chip>{lessons.lessons.length}</Chip>
        <div className="flex-1" />
        <button type="button" onClick={onOpen} aria-label={t("logs.openLessons")} className="font-code text-xs text-acc hover:underline">
          {t("logs.lessonsFile")}
        </button>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto px-4 pb-4">
        <LessonCards lessons={lessons.lessons} />
      </div>
    </section>
  );
}

/** A lesson source that is a `path:line`, located by the backend. */
function LessonPath({ source }: { source: string }) {
  const [target, setTarget] = useState<RefTarget | null>(null);
  const detail = useSpecView((s) => s.detail);
  const specId = useSpecView((s) => s.specId);
  const instanceId = detail ? displayed(detail)?.id : undefined;
  useEffect(() => {
    if (instanceId === undefined) return;
    let live = true;
    commands
      .locateFileLine(instanceId, source)
      .then((t) => live && setTarget(t ?? null))
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [instanceId, source]);
  if (target?.kind === "file" && target.specFile !== null && specId !== null) {
    const file = target.specFile;
    return (
      <button
        type="button"
        className="self-start text-left font-code text-xs break-all text-acc underline"
        {...tooltipProps(t("logs.source", { source }))}
        onClick={() => useNavigation.getState().goTo({ specId, instanceId: instanceId ?? null, file, line: target.lines[0] ?? null, anchor: null })}
      >
        {source}
      </button>
    );
  }
  if (target?.kind === "file" && target.path !== null) {
    return (
      <span className="min-w-0 self-start font-code text-xs break-all">
        <CodeRef path={target.path} line={target.lines[0] ?? null}>
          {source}
        </CodeRef>
      </span>
    );
  }
  return (
    <span className="font-code text-xs break-all text-acc" title={t("logs.source", { source })}>
      {source}
    </span>
  );
}
