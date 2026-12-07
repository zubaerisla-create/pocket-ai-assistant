"use client";

import type { Activity, Conversation, MessageView, Step } from "@assistant/api-client";
import { useRouter } from "next/navigation";
import { useCallback, useEffect, useRef, useState } from "react";
import { ApiFailure, post } from "@/lib/browser-api";
import { followAnswer, sendMessage, stopAnswer, type StreamEnd, type StreamHandlers } from "./chat-stream";

export type ChatMessage = Pick<MessageView, "id" | "role" | "text" | "status"> & {
  note?: string;
  activity?: Activity | null;
  rating?: number | null;
  /** False until the server gave the answer its id. */
  saved?: boolean;
};

/** A step with the same id replaces the older one. */
export function withStep(activity: Activity | null | undefined, step: Step): Activity {
  const steps = activity?.steps ?? [];
  const at = steps.findIndex((old) => old.id === step.id);
  return {
    sources: activity?.sources ?? [],
    steps: at === -1 ? [...steps, step] : steps.map((old, index) => (index === at ? step : old)),
  };
}

function noteFor(end: StreamEnd): string | undefined {
  if (end.status === "failed") return end.message;
  if (end.status === "cancelled") return "Stopped";
  return end.cutShort ? "The answer reached its length limit." : undefined;
}

export function useChat(initialId: string | null, initial: MessageView[]) {
  const router = useRouter();
  const [messages, setMessages] = useState<ChatMessage[]>(initial);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  const conversationId = useRef(initialId);
  const generationId = useRef<string | null>(null);
  const stopWanted = useRef(false);
  // Text waits here, so the screen is drawn at most once per frame.
  const waiting = useRef("");
  const frame = useRef(0);

  const changeLast = useCallback((change: (last: ChatMessage) => ChatMessage) => {
    setMessages((all) => all.map((message, at) => (at === all.length - 1 ? change(message) : message)));
  }, []);

  const flush = useCallback(() => {
    cancelAnimationFrame(frame.current);
    frame.current = 0;
    const text = waiting.current;
    waiting.current = "";
    if (text) changeLast((last) => ({ ...last, text: last.text + text }));
  }, [changeLast]);

  const run = useCallback(
    async (start: (handlers: StreamHandlers) => Promise<StreamEnd>) => {
      const end = await start({
        onStart: (id, answerId) => {
          generationId.current = id;
          if (answerId) changeLast((last) => ({ ...last, id: answerId, saved: true }));
          if (stopWanted.current) void stopAnswer(id).catch(() => undefined);
        },
        onStep: (step) => changeLast((last) => ({ ...last, activity: withStep(last.activity, step) })),
        onSources: (sources) =>
          changeLast((last) => ({ ...last, activity: { steps: last.activity?.steps ?? [], sources } })),
        onText: (text, replace) => {
          if (replace) {
            waiting.current = "";
            changeLast((last) => ({ ...last, text }));
          } else {
            waiting.current += text;
            frame.current ||= requestAnimationFrame(flush);
          }
        },
      });
      flush();
      changeLast((last) => ({ ...last, status: end.status, note: noteFor(end) }));
    },
    [changeLast, flush],
  );

  const finish = useCallback(() => {
    generationId.current = null;
    stopWanted.current = false;
    setBusy(false);
  }, []);

  // After a reload, join the answer that is still being written.
  const joined = useRef(false);
  useEffect(() => {
    const last = initial.at(-1);
    if (joined.current || !last?.generation_id) return;
    joined.current = true;
    const id = last.generation_id;
    generationId.current = id;
    setBusy(true);
    changeLast((message) => ({ ...message, text: "" }));
    run((handlers) => followAnswer(id, handlers))
      .catch(() => setProblem("Could not load the answer. Please reload."))
      .finally(finish);
  }, [initial, run, finish, changeLast]);

  async function submit(text: string, modelId: string, useNews: boolean, spoken = false) {
    setBusy(true);
    setProblem("");
    const before = messages;
    setMessages([
      ...before,
      { id: crypto.randomUUID(), role: "user", text, status: "complete", saved: false },
      { id: crypto.randomUUID(), role: "assistant", text: "", status: "running", saved: false },
    ]);
    try {
      if (!conversationId.current) {
        conversationId.current = (await post<Conversation>("/conversations")).id;
      }
      const id = conversationId.current;
      await run((handlers) => sendMessage(id, { text, model_id: modelId, use_news: useNews, spoken }, handlers));
      if (!initialId) window.history.replaceState(null, "", `/c/${id}`);
      router.refresh();
    } catch (error) {
      if (!(error instanceof ApiFailure)) throw error;
      setMessages(before);
      setProblem(error.message);
    } finally {
      finish();
    }
  }

  function stop() {
    stopWanted.current = true;
    if (generationId.current) {
      stopAnswer(generationId.current).catch(() => setProblem("Could not stop. Please try again."));
    }
  }

  return { messages, busy, problem, submit, stop };
}
