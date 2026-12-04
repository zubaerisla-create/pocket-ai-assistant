"use client";

import type { ModelInfo } from "@assistant/api-client";
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { Button } from "@/components/ui/button";
import { useDictation } from "./voice";

type Props = {
  models: ModelInfo[];
  modelId: string;
  onModel: (id: string) => void;
  busy: boolean;
  useInternet: boolean;
  onInternet: (on: boolean) => void;
  onSend: (text: string) => void;
  onStop: () => void;
  onLive: () => void;
};

const MAX_HEIGHT_PX = 220;

export function Composer(props: Props) {
  const { models, modelId, onModel, busy, useInternet, onInternet, onSend, onStop, onLive } = props;
  const [text, setText] = useState("");
  const [language, setLanguage] = useState("bn-BD");
  const dictation = useDictation(language, (heard) => setText((old) => (old ? `${old} ${heard}` : heard)));
  const box = useRef<HTMLTextAreaElement>(null);
  const notice = models.find((model) => model.id === modelId)?.notice;

  useEffect(() => {
    if (!box.current) return;
    box.current.style.height = "auto";
    box.current.style.height = `${Math.min(box.current.scrollHeight, MAX_HEIGHT_PX)}px`;
  }, [text]);

  function submit() {
    if (busy || !modelId || !text.trim()) return;
    onSend(text.trim());
    setText("");
  }

  function onKeyDown(event: KeyboardEvent) {
    // While someone is still composing a letter (as in Bangla), Enter only confirms it.
    if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing) return;
    event.preventDefault();
    submit();
  }

  return (
    <div className="flex flex-col gap-2">
      <form
        className="flex flex-col gap-2 rounded-composer border border-border bg-surface p-3"
        onSubmit={(event) => {
          event.preventDefault();
          submit();
        }}
      >
        <textarea
          ref={box}
          aria-label="Message"
          placeholder="Message…"
          rows={1}
          maxLength={16000}
          value={text}
          onChange={(event) => setText(event.target.value)}
          onKeyDown={onKeyDown}
          className="resize-none bg-transparent px-1 outline-none"
        />
        <div className="flex flex-wrap items-center gap-3">
          <select
            aria-label="AI model"
            value={modelId}
            onChange={(event) => onModel(event.target.value)}
            disabled={models.length === 0}
            className="min-w-0 rounded-control bg-surface py-1 text-sm text-muted"
          >
            {models.length === 0 && <option value="">No AI is available</option>}
            {models.map((model) => (
              <option key={model.id} value={model.id}>
                {model.provider} · {model.name}
              </option>
            ))}
          </select>
          <label className="flex items-center gap-1 text-sm text-muted">
            <input type="checkbox" checked={useInternet} onChange={(event) => onInternet(event.target.checked)} /> Internet
          </label>
          <span className="flex items-center gap-1 text-sm text-muted">
            <button type="button" aria-pressed={dictation.listening} onClick={dictation.toggle} className="underline">
              {dictation.listening ? "Listening… stop" : "Speak"}
            </button>
            <select
              aria-label="Voice language"
              value={language}
              disabled={dictation.listening}
              onChange={(event) => setLanguage(event.target.value)}
              className="bg-surface"
            >
              <option value="bn-BD">বাংলা</option>
              <option value="en-US">English</option>
            </select>
          </span>
          <button
            type="button"
            disabled={busy || !modelId}
            onClick={onLive}
            className="text-sm text-muted underline disabled:opacity-45"
          >
            Live talk
          </button>
          <span className="flex-1" />
          {busy ? (
            <Button look="quiet" onClick={onStop}>
              Stop
            </Button>
          ) : (
            <Button type="submit" disabled={!modelId || !text.trim()}>
              Send
            </Button>
          )}
        </div>
      </form>
      {dictation.problem && (
        <p role="alert" className="text-sm text-danger">
          {dictation.problem}
        </p>
      )}
      <p className="text-center text-sm text-muted">{notice ?? "AI can make mistakes. Check important facts."}</p>
    </div>
  );
}
