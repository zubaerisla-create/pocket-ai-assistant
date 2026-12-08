"use client";

import type { Activity, Conversation, GuestStatus, MessageView, Step } from "@assistant/api-client";
import { useRouter } from "next/navigation";
import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { ApiFailure, post } from "@/lib/browser-api";
import {
  followAnswer,
  sendGuestMessage,
  sendMessage,
  stopAnswer,
  stopGuestAnswer,
  type StreamEnd,
  type StreamHandlers,
} from "./chat-stream";

const GUEST_CHAT_KEY = "pocket.guest.messages.v1";

export function clearGuestChat() {
  try {
    window.sessionStorage.removeItem(GUEST_CHAT_KEY);
  } catch {
    // Ignore storage errors in private browsing modes.
  }
}

function subscribeGuestStorage() {
  return () => {};
}

function readSavedGuestRaw(): string | null {
  try {
    return window.sessionStorage.getItem(GUEST_CHAT_KEY);
  } catch {
    return null;
  }
}

function parseGuestMessages(raw: string | null): ChatMessage[] {
  if (!raw) return [];
  try {
    const parsed = JSON.parse(raw) as unknown;
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (item): item is ChatMessage =>
        Boolean(item) &&
        typeof item === "object" &&
        typeof (item as ChatMessage).id === "string" &&
        ((item as ChatMessage).role === "user" || (item as ChatMessage).role === "assistant") &&
        typeof (item as ChatMessage).text === "string" &&
        typeof (item as ChatMessage).status === "string",
    );
  } catch {
    return [];
  }
}

function saveGuestMessages(messages: ChatMessage[]) {
  try {
    const stable = messages.filter((message) => message.status !== "running");
    if (stable.length === 0) window.sessionStorage.removeItem(GUEST_CHAT_KEY);
    else window.sessionStorage.setItem(GUEST_CHAT_KEY, JSON.stringify(stable));
  } catch {
    // Ignore storage quota or private mode errors.
  }
}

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

export function useChat(
  initialId: string | null,
  initial: MessageView[],
  guest: GuestStatus | null = null,
) {
  const router = useRouter();
  const isGuest = guest !== null;
  const guestLimit = guest?.limit ?? 0;
  const savedGuestRaw = useSyncExternalStore(subscribeGuestStorage, readSavedGuestRaw, () => null);
  const savedGuestMessages = useMemo(
    () => (isGuest && initial.length === 0 ? parseGuestMessages(savedGuestRaw) : []),
    [isGuest, initial.length, savedGuestRaw],
  );
  const [liveMessages, setLiveMessages] = useState<ChatMessage[]>(initial);
  const messages = liveMessages.length > 0 ? liveMessages : savedGuestMessages;
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  const [guestUsed, setGuestUsed] = useState(guest?.used ?? 0);
  const [showGate, setShowGate] = useState(false);
  const conversationId = useRef(initialId);
  const generationId = useRef<string | null>(null);
  const stopWanted = useRef(false);
  // Text waits here, so the screen is drawn at most once per frame.
  const waiting = useRef("");
  const frame = useRef(0);

  // Clear saved guest chat once logged in, and persist new guest messages in this tab.
  useEffect(() => {
    if (!isGuest) {
      clearGuestChat();
      return;
    }
    if (!busy && liveMessages.length > 0) saveGuestMessages(liveMessages);
  }, [isGuest, busy, liveMessages]);

  const changeLast = useCallback((change: (last: ChatMessage) => ChatMessage) => {
    setLiveMessages((all) => all.map((message, at) => (at === all.length - 1 ? change(message) : message)));
  }, []);

  const flush = useCallback(() => {
    cancelAnimationFrame(frame.current);
    frame.current = 0;
    const text = waiting.current;
    waiting.current = "";
    if (text) changeLast((last) => ({ ...last, text: last.text + text }));
  }, [changeLast]);

  const run = useCallback(
    async (start: (handlers: StreamHandlers) => Promise<StreamEnd>): Promise<{ end: StreamEnd; wrote: boolean }> => {
      let wrote = false;
      const end = await start({
        onStart: (id, answerId) => {
          generationId.current = id;
          if (answerId) changeLast((last) => ({ ...last, id: answerId, saved: true }));
          if (stopWanted.current) {
            const cancel = isGuest ? stopGuestAnswer(id) : stopAnswer(id);
            void cancel.catch(() => undefined);
          }
        },
        onStep: (step) => changeLast((last) => ({ ...last, activity: withStep(last.activity, step) })),
        onSources: (sources) =>
          changeLast((last) => ({ ...last, activity: { steps: last.activity?.steps ?? [], sources } })),
        onText: (text, replace) => {
          if (text.trim()) wrote = true;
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
      return { end, wrote };
    },
    [changeLast, flush, isGuest],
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

  const guestLocked = isGuest && guestUsed >= guestLimit;
  const guestRemaining = isGuest ? Math.max(0, guestLimit - guestUsed) : 0;

  async function submit(text: string, modelId: string, useNews: boolean, spoken = false) {
    if (guestLocked) {
      setShowGate(true);
      return;
    }
    setBusy(true);
    setProblem("");
    const before = messages;
    setLiveMessages([
      ...before,
      { id: crypto.randomUUID(), role: "user", text, status: "complete", saved: false },
      { id: crypto.randomUUID(), role: "assistant", text: "", status: "running", saved: false },
    ]);
    try {
      if (isGuest) {
        const history = before
          .filter((message) => (message.role === "user" || message.role === "assistant") && message.text.trim())
          .map((message) => ({ role: message.role as "user" | "assistant", text: message.text }));
        const { end, wrote } = await run((handlers) =>
          sendGuestMessage({ text, model_id: modelId, use_news: useNews, spoken, history }, handlers),
        );
        // Server refunds the slot only when an answer fails before writing anything.
        if (end.status === "complete" || wrote) {
          const nextUsed = Math.min(guestLimit, guestUsed + 1);
          setGuestUsed(nextUsed);
          if (nextUsed >= guestLimit) setShowGate(true);
        }
        return;
      }
      if (!conversationId.current) {
        conversationId.current = (await post<Conversation>("/conversations")).id;
      }
      const id = conversationId.current;
      await run((handlers) => sendMessage(id, { text, model_id: modelId, use_news: useNews, spoken }, handlers));
      if (!initialId) window.history.replaceState(null, "", `/c/${id}`);
      router.refresh();
    } catch (error) {
      if (!(error instanceof ApiFailure)) throw error;
      setLiveMessages(before);
      if (error.code === "guest_limit_reached") {
        setGuestUsed(guestLimit);
        setShowGate(true);
        setProblem("");
      } else {
        setProblem(error.message);
      }
    } finally {
      finish();
    }
  }

  function stop() {
    stopWanted.current = true;
    if (generationId.current) {
      const cancel = isGuest ? stopGuestAnswer(generationId.current) : stopAnswer(generationId.current);
      cancel.catch(() => setProblem("Could not stop. Please try again."));
    }
  }

  return {
    messages,
    busy,
    problem,
    isGuest,
    guestUsed,
    guestLimit,
    guestRemaining,
    guestLocked,
    showGate,
    openGate: () => setShowGate(true),
    closeGate: () => setShowGate(false),
    submit,
    stop,
  };
}
