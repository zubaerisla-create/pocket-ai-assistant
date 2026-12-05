import { Button } from "@/components/ui/button";
import type { useLive } from "./use-live";

const LABELS = { off: "", listening: "Listening… speak now", thinking: "Thinking…", speaking: "Speaking…" };

export function LivePanel({ live }: { live: ReturnType<typeof useLive> }) {
  const listening = live.phase === "listening";
  return (
    <section
      aria-label="Live talk"
      className="flex flex-col items-center gap-4 rounded-composer border border-border bg-surface p-4"
    >
      <span
        aria-hidden="true"
        className={`h-16 w-16 rounded-full bg-accent ${listening ? "motion-safe:animate-pulse" : "opacity-45"}`}
      />
      <p role="status" className="font-medium">
        {LABELS[live.phase]}
      </p>
      <div className="flex flex-wrap items-center justify-center gap-3">
        <select
          aria-label="Voice language"
          value={live.language}
          disabled={!listening}
          onChange={(event) => live.changeLanguage(event.target.value)}
          className="bg-surface text-sm text-muted"
        >
          <option value="en-US">English</option>
          <option value="bn-BD">বাংলা</option>
        </select>
        {!listening && (
          <Button look="quiet" onClick={live.interrupt}>
            Interrupt
          </Button>
        )}
        <Button look="danger" onClick={live.stop}>
          End
        </Button>
      </div>
      <p className="text-center text-sm text-muted">
        {live.serverHears
          ? "Your voice is turned into text on our own server."
          : "Chrome sends your voice to Google."}
      </p>
    </section>
  );
}
