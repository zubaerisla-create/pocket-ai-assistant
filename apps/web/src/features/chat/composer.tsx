"use client";

import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { ArrowUpIcon, GlobeIcon, MicIcon, StopIcon, WaveIcon } from "@/components/ui/icons";
import { useDictation } from "./voice";

type Props = {
  /** False when no AI model is available. */
  ready: boolean;
  /** A warning about the chosen model. */
  notice?: string | null;
  busy: boolean;
  useInternet: boolean;
  onInternet: (on: boolean) => void;
  onSend: (text: string) => void;
  onStop: () => void;
  onLive: () => void;
};

const MAX_HEIGHT_PX = 200;
const round =
  "inline-flex size-9 shrink-0 items-center justify-center rounded-full disabled:cursor-not-allowed disabled:opacity-30";
const chip =
  "inline-flex h-9 items-center gap-1.5 rounded-full border border-border px-3 text-sm text-muted hover:bg-hover";

export function Composer(props: Props) {
  const { ready, notice, busy, useInternet, onInternet, onSend, onStop, onLive } = props;
  const [text, setText] = useState("");
  const [language, setLanguage] = useState("bn-BD");
  const dictation = useDictation(language, (heard) => setText((old) => (old ? `${old} ${heard}` : heard)));
  const box = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    if (!box.current) return;
    box.current.style.height = "auto";
    box.current.style.height = `${Math.min(box.current.scrollHeight, MAX_HEIGHT_PX)}px`;
  }, [text]);

  function submit() {
    if (busy || !ready || !text.trim()) return;
    onSend(text.trim());
    setText("");
  }

  function onKeyDown(event: KeyboardEvent) {
    // While someone is still composing a letter (as in Bangla), Enter only confirms it.
    if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing) return;
    // On phones Enter adds a line; the send button sends.
    if (window.matchMedia?.("(pointer: coarse)").matches) return;
    event.preventDefault();
    submit();
  }

  return (
    <div className="flex flex-col gap-2">
      <form
        className="flex flex-col gap-1 rounded-[28px] border border-border bg-surface px-3 pt-3 pb-2 shadow-[0_2px_12px_rgba(0,0,0,0.06)]"
        onSubmit={(event) => {
          event.preventDefault();
          submit();
        }}
      >
        <textarea
          ref={box}
          aria-label="Message"
          placeholder="Ask anything"
          rows={1}
          maxLength={16000}
          value={text}
          onChange={(event) => setText(event.target.value)}
          onKeyDown={onKeyDown}
          className="max-h-[200px] resize-none bg-transparent px-2 text-base outline-none placeholder:text-muted"
        />
        <div className="flex items-center gap-1.5">
          <label className={`${chip} cursor-pointer has-[:checked]:border-accent has-[:checked]:text-accent`}>
            <input
              type="checkbox"
              checked={useInternet}
              onChange={(event) => onInternet(event.target.checked)}
              className="sr-only"
            />
            <GlobeIcon className="size-[18px]" />
            <span className="max-sm:sr-only">Internet</span>
          </label>
          <span className="flex-1" />
          <select
            aria-label="Voice language"
            value={language}
            disabled={dictation.listening}
            onChange={(event) => setLanguage(event.target.value)}
            className="h-9 rounded-full bg-transparent px-1 text-sm text-muted outline-none"
          >
            <option value="bn-BD">বাংলা</option>
            <option value="en-US">English</option>
          </select>
          <button
            type="button"
            aria-label={dictation.listening ? "Stop listening" : "Speak"}
            aria-pressed={dictation.listening}
            onClick={dictation.toggle}
            className={`${round} text-muted hover:bg-hover aria-pressed:bg-danger aria-pressed:text-white`}
          >
            <MicIcon className="size-[18px]" />
          </button>
          {busy ? (
            <button type="button" aria-label="Stop" onClick={onStop} className={`${round} bg-text text-bg`}>
              <StopIcon />
            </button>
          ) : text.trim() ? (
            <button type="submit" aria-label="Send" disabled={!ready} className={`${round} bg-text text-bg`}>
              <ArrowUpIcon className="size-[18px]" />
            </button>
          ) : (
            <button
              type="button"
              aria-label="Live talk"
              disabled={!ready}
              onClick={onLive}
              className={`${round} bg-text text-bg`}
            >
              <WaveIcon className="size-[18px]" />
            </button>
          )}
        </div>
      </form>
      {dictation.problem && (
        <p role="alert" className="text-sm text-danger">
          {dictation.problem}
        </p>
      )}
      <p className="text-center text-xs text-muted">{notice ?? "AI can make mistakes. Check important facts."}</p>
    </div>
  );
}
