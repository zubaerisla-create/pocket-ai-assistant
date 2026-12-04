"use client";

import type { MessageView, ModelInfo } from "@assistant/api-client";
import { useEffect, useRef, useState } from "react";
import { Composer } from "./composer";
import { LivePanel } from "./live-panel";
import { Markdown } from "./markdown";
import { Speaker } from "./speaker";
import { useChat, type ChatMessage } from "./use-chat";
import { useLive } from "./use-live";

const EXAMPLES = ["Plan my week", "Explain an idea simply", "Help me write an email"];
const NEAR_BOTTOM_PX = 80;

type Props = { conversationId: string | null; initial: MessageView[]; models: ModelInfo[] };

export function ChatView({ conversationId, initial, models }: Props) {
  const chat = useChat(conversationId, initial);
  const [modelId, setModelId] = useState(models[0]?.id ?? "");
  const [useInternet, setUseInternet] = useState(false);
  const scroller = useRef<HTMLDivElement>(null);
  const [follow, setFollow] = useState(true);

  useEffect(() => {
    if (follow) scroller.current?.scrollTo({ top: scroller.current.scrollHeight });
  }, [chat.messages, follow]);

  function send(text: string) {
    setFollow(true);
    void chat.submit(text, modelId, useInternet);
  }

  const live = useLive(chat.messages.at(-1), chat.busy, send, chat.stop);

  const composer = (
    <>
      {chat.problem && (
        <p role="alert" className="pb-2 text-danger">
          {chat.problem}
        </p>
      )}
      {live.problem && (
        <p role="alert" className="pb-2 text-sm text-danger">
          {live.problem}
        </p>
      )}
      {live.phase === "off" ? (
        <Composer
          models={models}
          modelId={modelId}
          onModel={setModelId}
          busy={chat.busy}
          useInternet={useInternet}
          onInternet={setUseInternet}
          onSend={send}
          onStop={chat.stop}
          onLive={live.start}
        />
      ) : (
        <LivePanel live={live} />
      )}
    </>
  );

  if (chat.messages.length === 0) {
    return (
      <div className="mx-auto flex w-full max-w-[720px] flex-1 flex-col justify-center gap-6 px-4">
        <div className="text-center">
          <h1 className="text-[28px] leading-9 font-semibold">How can I help today?</h1>
          <p className="text-muted">Ask a question or start a draft.</p>
        </div>
        <div>{composer}</div>
        <div className="flex flex-wrap justify-center gap-2">
          {EXAMPLES.map((example) => (
            <button
              key={example}
              type="button"
              disabled={!modelId}
              onClick={() => send(example)}
              className="rounded-control border border-border px-3 py-1 text-sm text-muted disabled:opacity-45"
            >
              {example}
            </button>
          ))}
        </div>
      </div>
    );
  }

  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      <div
        ref={scroller}
        className="min-h-0 flex-1 overflow-y-auto"
        onScroll={({ currentTarget: at }) =>
          setFollow(at.scrollHeight - at.scrollTop - at.clientHeight < NEAR_BOTTOM_PX)
        }
      >
        <div className="mx-auto flex max-w-[720px] flex-col gap-8 px-4 py-8">
          {chat.messages.map((message) => (
            <Message key={message.id} message={message} />
          ))}
        </div>
      </div>
      <div className="mx-auto w-full max-w-[720px] px-4 pb-3">
        {!follow && (
          <button
            type="button"
            onClick={() => setFollow(true)}
            className="mx-auto mb-2 block rounded-control border border-border bg-surface px-3 py-1 text-sm"
          >
            Jump to latest
          </button>
        )}
        {composer}
      </div>
      <p role="status" className="sr-only">
        {chat.busy ? "Answer started" : "Answer complete"}
      </p>
    </div>
  );
}

const SAVED_NOTES: Record<string, string> = {
  cancelled: "Stopped",
  failed: "The answer stopped early.",
  interrupted: "The answer stopped early.",
};

function Message({ message }: { message: ChatMessage }) {
  if (message.role === "user") {
    return (
      <div className="max-w-[85%] self-end rounded-composer bg-sidebar px-4 py-2 break-words whitespace-pre-wrap">
        {message.text}
      </div>
    );
  }
  const note = message.note ?? SAVED_NOTES[message.status];
  return (
    <div className="min-w-0 break-words">
      {message.text && <Markdown text={message.text} />}
      {message.status === "running" && !message.text && <p className="text-muted">Thinking…</p>}
      {note && <p className="pt-2 text-sm text-muted">{note}</p>}
      {message.status !== "running" && message.text && (
        <div className="flex gap-4">
          <CopyButton text={message.text} />
          <ListenButton text={message.text} />
        </div>
      )}
    </div>
  );
}

function ListenButton({ text }: { text: string }) {
  const [speaking, setSpeaking] = useState(false);
  const [problem, setProblem] = useState("");
  const speaker = useRef<Speaker | null>(null);

  useEffect(() => () => speaker.current?.close(), []);

  function toggle() {
    speaker.current?.close();
    if (speaking) {
      setSpeaking(false);
      return;
    }
    setProblem("");
    speaker.current = new Speaker(() => setSpeaking(false), setProblem);
    speaker.current.unlock();
    setSpeaking(speaker.current.say(text));
  }

  return (
    <>
      <button type="button" className="pt-2 text-sm text-muted underline" onClick={toggle}>
        {speaking ? "Stop reading" : "Listen"}
      </button>
      <span role="status" className="pt-2 text-sm text-muted">
        {problem}
      </span>
    </>
  );
}

function CopyButton({ text }: { text: string }) {
  const [label, setLabel] = useState("Copy");
  return (
    <button
      type="button"
      className="pt-2 text-sm text-muted underline"
      onClick={() =>
        navigator.clipboard.writeText(text).then(
          () => setLabel("Copied"),
          () => setLabel("Could not copy"),
        )
      }
    >
      {label}
    </button>
  );
}
