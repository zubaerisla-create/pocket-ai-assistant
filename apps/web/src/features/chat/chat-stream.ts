import type { SourceRef, Step } from "@assistant/api-client";
import { ApiFailure, csrfToken, request, send } from "@/lib/browser-api";
import { readEvents, type SseEvent } from "./sse";

export type StreamHandlers = {
  /** `answerId`: the saved answer's id, for rating it. */
  onStart: (generationId: string, answerId?: string) => void;
  onText: (text: string, replace: boolean) => void;
  /** A research step started or changed. */
  onStep?: (step: Step) => void;
  onSources?: (sources: SourceRef[]) => void;
};

export type StreamEnd =
  | { status: "complete"; cutShort: boolean }
  | { status: "cancelled" }
  | { status: "failed"; message: string };

const RECONNECT_WAITS_MS = [500, 1000, 2000, 4000, 8000];

export async function sendMessage(
  conversationId: string,
  body: { text: string; model_id: string; use_news: boolean; spoken?: boolean },
  handlers: StreamHandlers,
): Promise<StreamEnd> {
  const response = await request(`/conversations/${conversationId}/messages`, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      "X-CSRF-Token": await csrfToken(),
      "Idempotency-Key": crypto.randomUUID(),
    },
    body: JSON.stringify(body),
  });
  return follow(response, null, handlers);
}

export function followAnswer(generationId: string, handlers: StreamHandlers): Promise<StreamEnd> {
  return follow(null, generationId, handlers);
}

export async function sendGuestMessage(
  body: {
    text: string;
    model_id: string;
    use_news: boolean;
    spoken?: boolean;
    history: { role: "user" | "assistant"; text: string }[];
  },
  handlers: StreamHandlers,
): Promise<StreamEnd> {
  const response = await request("/guest/messages", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  return followOnce(response, handlers);
}

export function stopAnswer(generationId: string): Promise<void> {
  return send("POST", `/generations/${generationId}/cancel`, { loggedIn: true });
}

export function stopGuestAnswer(generationId: string): Promise<void> {
  return send("POST", `/guest/generations/${generationId}/cancel`);
}

/** Reads a single guest SSE stream until the answer ends. */
async function followOnce(response: Response, handlers: StreamHandlers): Promise<StreamEnd> {
  try {
    if (!response.body) throw new TypeError("no body");
    for await (const event of readEvents(response.body)) {
      if (event.name === "started") {
        const started = JSON.parse(event.data) as {
          generation_id: string;
          assistant_message_id?: string | null;
        };
        handlers.onStart(started.generation_id, started.assistant_message_id ?? undefined);
      }
      const end = handle(event, handlers);
      if (end) return end;
    }
  } catch (error) {
    if (error instanceof ApiFailure && error.code !== "offline" && error.code !== "unknown") throw error;
  }
  return { status: "failed", message: "Connection lost. Please try again." };
}

/** Reads until the answer ends. Reconnects when the connection drops. */
async function follow(
  first: Response | null,
  knownId: string | null,
  handlers: StreamHandlers,
): Promise<StreamEnd> {
  let response = first;
  let generationId = knownId;
  let lastEventId = "";
  let failures = 0;
  for (;;) {
    try {
      response ??= await request(`/generations/${generationId}/events`, {
        cache: "no-store",
        headers: lastEventId ? { "Last-Event-ID": lastEventId } : {},
      });
      if (!response.body) throw new TypeError("no body");
      for await (const event of readEvents(response.body)) {
        failures = 0;
        lastEventId = event.id;
        if (event.name === "started") {
          const started = JSON.parse(event.data) as {
            generation_id: string;
            assistant_message_id?: string | null;
          };
          generationId = started.generation_id;
          handlers.onStart(generationId, started.assistant_message_id ?? undefined);
        }
        const end = handle(event, handlers);
        if (end) return end;
      }
    } catch (error) {
      // The server refused: trying again will not help.
      if (error instanceof ApiFailure && error.code !== "offline" && error.code !== "unknown") throw error;
    }
    response = null;
    const wait = RECONNECT_WAITS_MS[failures++];
    if (!generationId || wait === undefined) {
      return { status: "failed", message: "Connection lost. Reload to see the answer." };
    }
    await new Promise((resolve) => setTimeout(resolve, wait));
  }
}

function handle(event: SseEvent, handlers: StreamHandlers): StreamEnd | null {
  switch (event.name) {
    case "delta":
    case "snapshot":
      handlers.onText((JSON.parse(event.data) as { text: string }).text, event.name === "snapshot");
      return null;
    case "step":
      handlers.onStep?.(JSON.parse(event.data) as Step);
      return null;
    case "sources":
      handlers.onSources?.((JSON.parse(event.data) as { items: SourceRef[] }).items);
      return null;
    case "completed":
      return {
        status: "complete",
        cutShort: (JSON.parse(event.data) as { finish_reason: string }).finish_reason === "output_limit",
      };
    case "cancelled":
      return { status: "cancelled" };
    case "error":
      return { status: "failed", message: (JSON.parse(event.data) as { message: string }).message };
    default:
      return null;
  }
}
