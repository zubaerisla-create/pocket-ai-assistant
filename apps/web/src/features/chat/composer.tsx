"use client";

import type { ModelInfo } from "@assistant/api-client";
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { Button } from "@/components/ui/button";

type Props = {
  models: ModelInfo[];
  modelId: string;
  onModel: (id: string) => void;
  busy: boolean;
  onSend: (text: string) => void;
  onStop: () => void;
};

const MAX_HEIGHT_PX = 220;

export function Composer({ models, modelId, onModel, busy, onSend, onStop }: Props) {
  const [text, setText] = useState("");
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
        <div className="flex items-center justify-between gap-3">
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
      <p className="text-center text-sm text-muted">{notice ?? "AI can make mistakes. Check important facts."}</p>
    </div>
  );
}
