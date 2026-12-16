// "Copiar contexto" (SKI-44): the preview of the finished text of a task or of the spec, built
// and filtered by the core. Opening, refreshing and cancelling never touch the clipboard; only
// "Copiar" writes, exactly the text on screen, and only while it still matches its source.
import { create } from "zustand";
import { writeClipboard } from "../../lib/clipboard";
import { getLocale } from "../../lib/i18n";
import { asCmdError, type CmdError, commands, type ContextOptions, type ContextTarget, type CopyContext } from "../../lib/ipc";

export interface ContextRequest {
  instanceId: number;
  target: ContextTarget;
  /** How the title names it: the task id, or the key (or folder) of the spec. */
  name: string;
}

/** `refused`: the clipboard did not take the text (CTX-08). `failed`: there is no text. */
type Phase = "building" | "ready" | "copying" | "copied" | "refused" | "failed";

interface CopyContextState {
  request: ContextRequest | null;
  phase: Phase;
  preview: CopyContext | null;
  /** The source changed after the preview: refresh and review again before copying (CTX-05). */
  stale: boolean;
  /** Off in every preview (CTX-02). */
  absolutePath: boolean;
  error: CmdError | null;
  show: (request: ContextRequest) => void;
  setAbsolutePath: (on: boolean) => void;
  /** Builds the text again from disk: "Atualizar prévia" and "Tentar de novo". */
  refresh: () => Promise<void>;
  /** Asks whether the text on screen still matches its source, after something changed. */
  verify: () => Promise<void>;
  copy: () => Promise<void>;
  close: () => void;
}

const CLOSED = { request: null, phase: "building", preview: null, stale: false, absolutePath: false, error: null } as const;

/** Counts the previews built: an answer that belongs to an earlier one is dropped. */
let round = 0;
/** What the text on screen was built with, so the check compares like with like. */
let builtWith: ContextOptions | null = null;
/** Something changed while the text was being built. */
let changed = false;

export const useCopyContext = create<CopyContextState>((set, get) => {
  /** Whether the text on screen can still be copied. A failed check counts as "no". */
  const isCurrent = async (request: ContextRequest, options: ContextOptions, version: string): Promise<boolean> => {
    try {
      return (await commands.copyContextCurrent(request.instanceId, request.target, options, version)).kind === "current";
    } catch {
      return false;
    }
  };

  const build = async (): Promise<void> => {
    const { request, absolutePath } = get();
    if (!request) return;
    const mine = ++round;
    const options: ContextOptions = { locale: getLocale(), absolutePath };
    builtWith = null;
    changed = false;
    set({ phase: "building", preview: null, stale: false, error: null });
    try {
      const preview = await commands.copyContext(request.instanceId, request.target, options);
      if (mine !== round) return;
      builtWith = options;
      set({ phase: "ready", preview });
      if (changed) await get().verify();
    } catch (e) {
      if (mine === round) set({ phase: "failed", error: asCmdError(e) });
    }
  };

  return {
    ...CLOSED,
    show: (request) => {
      set({ ...CLOSED, request });
      void build();
    },
    setAbsolutePath: (on) => {
      if (get().phase === "copied" || get().phase === "copying") return;
      set({ absolutePath: on });
      void build();
    },
    refresh: build,
    verify: async () => {
      const { request, phase, preview, stale } = get();
      changed = true;
      if (!request || !preview || !builtWith || stale || (phase !== "ready" && phase !== "refused")) return;
      const mine = round;
      const current = await isCurrent(request, builtWith, preview.version);
      if (mine === round && !current && get().phase !== "copied") set({ stale: true });
    },
    copy: async () => {
      const { request, phase, preview, stale } = get();
      if (!request || !preview || !builtWith || stale || (phase !== "ready" && phase !== "refused")) return;
      const mine = round;
      set({ phase: "copying" });
      const current = await isCurrent(request, builtWith, preview.version);
      // Cancelled meanwhile: the clipboard keeps what it had (CTX-04).
      if (mine !== round) return;
      if (!current || get().stale) {
        set({ phase: "ready", stale: true });
        return;
      }
      try {
        await writeClipboard(preview.text);
        if (mine === round) set({ phase: "copied" });
      } catch {
        if (mine === round) set({ phase: "refused" });
      }
    },
    close: () => {
      round++;
      builtWith = null;
      set(CLOSED);
    },
  };
});
