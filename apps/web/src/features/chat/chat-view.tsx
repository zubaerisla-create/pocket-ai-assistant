"use client";

import type { GuestStatus, MessageView, ModelInfo } from "@assistant/api-client";
import Link from "next/link";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import {
  ArrowDownIcon,
  CheckIcon,
  CloseIcon,
  CopyIcon,
  LockIcon,
  SpeakerIcon,
  StopIcon,
  ThumbDownIcon,
  ThumbUpIcon,
} from "@/components/ui/icons";
import { ApiFailure, send } from "@/lib/browser-api";
import { TopBar } from "@/features/conversations/sidebar-state";
import { ActivityPanel, linkCitations, SourceList } from "./activity";
import { Composer } from "./composer";
import { LivePanel } from "./live-panel";
import { Markdown } from "./markdown";
import { Speaker } from "./speaker";
import { useChat, type ChatMessage } from "./use-chat";
import { useLive } from "./use-live";

const EXAMPLES = ["Plan my week", "Explain an idea simply", "Help me write an email"];
const NEAR_BOTTOM_PX = 80;
// v2: Groq became the default, so older picks of the slow local model are dropped.
const MODEL_KEY = "pocket.model.v2";

function readSavedModel() {
  return window.localStorage.getItem(MODEL_KEY);
}

function onStorage(changed: () => void) {
  window.addEventListener("storage", changed);
  return () => window.removeEventListener("storage", changed);
}

type Props = {
  conversationId: string | null;
  initial: MessageView[];
  models: ModelInfo[];
  guest?: GuestStatus | null;
};

export function ChatView({ conversationId, initial, models, guest = null }: Props) {
  const chat = useChat(conversationId, initial, guest);
  // The chosen model stays chosen in new chats, which load a fresh page.
  const saved = useSyncExternalStore(onStorage, readSavedModel, () => null);
  const [picked, setPicked] = useState<string | null>(null);
  const modelId = [picked, saved, models[0]?.id].find((id) => id && models.some((model) => model.id === id)) ?? "";
  function chooseModel(id: string) {
    setPicked(id);
    window.localStorage.setItem(MODEL_KEY, id);
  }
  const [useInternet, setUseInternet] = useState(false);
  const scroller = useRef<HTMLDivElement>(null);
  const [follow, setFollow] = useState(true);

  useEffect(() => {
    if (follow) scroller.current?.scrollTo?.({ top: scroller.current.scrollHeight });
  }, [chat.messages, follow]);

  function send(text: string, spoken = false) {
    setFollow(true);
    void chat.submit(text, modelId, useInternet, spoken);
  }

  // Spoken questions get short, plain answers, so the voice starts sooner.
  const live = useLive(chat.messages.at(-1), chat.busy, (text) => send(text, true), chat.stop, chat.isGuest);

  useEffect(() => {
    if (chat.guestLocked && live.phase !== "off") live.stop();
  }, [chat.guestLocked, live]);

  const modelNotice = models.find((model) => model.id === modelId)?.notice;
  const guestNotice = chat.isGuest
    ? chat.guestUsed === 0
      ? `Try ${chat.guestLimit} messages free — no account needed.`
      : chat.guestRemaining === 1
        ? "1 free message left before login is required."
        : `${chat.guestRemaining} of ${chat.guestLimit} free messages left.`
    : null;

  const composer =
    chat.guestLocked && !chat.busy ? (
      <GuestLimitCard limit={chat.guestLimit} />
    ) : (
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
            onModel={chooseModel}
            ready={Boolean(modelId)}
            notice={modelNotice ?? guestNotice}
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

  const top = (
    <TopBar>
      {chat.isGuest && (
        <div className="flex flex-1 items-center justify-end gap-2">
          <span
            className={`rounded-full border px-2.5 py-1 text-xs font-medium ${
              chat.guestLocked
                ? "border-danger/40 text-danger"
                : "border-border text-muted"
            }`}
          >
            {chat.guestLocked ? (
              "Free limit reached"
            ) : (
              <>
                <span className="max-sm:hidden">
                  {chat.guestRemaining} of {chat.guestLimit} free messages left
                </span>
                <span className="sm:hidden">
                  {chat.guestRemaining}/{chat.guestLimit} free
                </span>
              </>
            )}
          </span>
          <Link
            href="/login"
            className="rounded-full border border-border bg-surface px-3.5 py-1.5 text-sm font-medium hover:bg-hover"
          >
            Log in
          </Link>
          <Link
            href="/register"
            className="rounded-full bg-accent px-3.5 py-1.5 text-sm font-medium text-on-accent hover:opacity-90"
          >
            Sign up
          </Link>
        </div>
      )}
    </TopBar>
  );

  const modal = chat.showGate && <GuestLimitModal limit={chat.guestLimit} onClose={chat.closeGate} />;

  if (chat.messages.length === 0) {
    return (
      <div className="flex min-h-0 flex-1 flex-col">
        {top}
        <div className="mx-auto flex w-full max-w-[768px] flex-1 flex-col px-3 pb-3 sm:px-4 lg:justify-center lg:gap-8 lg:pb-[12vh]">
          <div className="flex flex-1 flex-col items-center justify-center gap-6 lg:flex-none">
            <h1 className="text-center text-2xl font-medium sm:text-[28px] sm:leading-9">How can I help today?</h1>
            {!chat.guestLocked && (
              <div className="flex flex-wrap justify-center gap-2">
                {EXAMPLES.map((example) => (
                  <button
                    key={example}
                    type="button"
                    disabled={!modelId}
                    onClick={() => send(example)}
                    className="rounded-full border border-border px-4 py-2 text-sm text-muted hover:bg-hover disabled:opacity-45"
                  >
                    {example}
                  </button>
                ))}
              </div>
            )}
          </div>
          <div>{composer}</div>
        </div>
        {modal}
      </div>
    );
  }

  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      {top}
      <div
        ref={scroller}
        className="min-h-0 flex-1 overflow-y-auto"
        onScroll={({ currentTarget: at }) =>
          setFollow(at.scrollHeight - at.scrollTop - at.clientHeight < NEAR_BOTTOM_PX)
        }
      >
        <div className="mx-auto flex max-w-[768px] flex-col gap-6 px-4 py-4 sm:gap-8 sm:px-6">
          {chat.messages.map((message) => (
            <Message key={message.id} message={message} guest={chat.isGuest} />
          ))}
        </div>
      </div>
      <div className="relative mx-auto w-full max-w-[768px] px-3 pb-3 sm:px-4">
        {!follow && (
          <button
            type="button"
            aria-label="Jump to latest"
            onClick={() => setFollow(true)}
            className="absolute -top-12 left-1/2 inline-flex size-9 -translate-x-1/2 items-center justify-center rounded-full border border-border bg-surface shadow-md"
          >
            <ArrowDownIcon className="size-4" />
          </button>
        )}
        {composer}
      </div>
      <p role="status" className="sr-only">
        {chat.busy ? "Answer started" : "Answer complete"}
      </p>
      {modal}
    </div>
  );
}

function GuestLimitCard({ limit }: { limit: number }) {
  return (
    <div
      role="region"
      aria-label="Login required"
      className="flex flex-col items-center gap-3 rounded-[24px] border border-border bg-surface px-5 py-5 text-center shadow-[0_2px_12px_rgba(0,0,0,0.06)] sm:flex-row sm:justify-between sm:text-left"
    >
      <div className="flex flex-col items-center gap-3 sm:flex-row">
        <span
          aria-hidden="true"
          className="flex size-10 shrink-0 items-center justify-center rounded-full bg-accent/12 text-accent"
        >
          <LockIcon className="size-5" />
        </span>
        <div>
          <p className="font-medium text-text">You&apos;ve used your {limit} free messages</p>
          <p className="text-sm text-muted">
            Log in or create a free account to continue chatting and save your history.
          </p>
        </div>
      </div>
      <div className="flex shrink-0 items-center gap-2">
        <Link
          href="/login"
          className="rounded-full border border-border bg-bg px-4 py-2 text-sm font-medium hover:bg-hover"
        >
          Log in
        </Link>
        <Link
          href="/register"
          className="rounded-full bg-accent px-4 py-2 text-sm font-medium text-on-accent hover:opacity-90"
        >
          Sign up free
        </Link>
      </div>
    </div>
  );
}

function GuestLimitModal({ limit, onClose }: { limit: number; onClose: () => void }) {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="guest-limit-title"
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-xs"
      onClick={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div className="relative w-full max-w-sm rounded-3xl border border-border bg-surface p-6 text-center shadow-2xl">
        <button
          type="button"
          aria-label="Close"
          onClick={onClose}
          className="absolute top-4 right-4 inline-flex size-8 items-center justify-center rounded-full text-muted hover:bg-hover hover:text-text"
        >
          <CloseIcon className="size-4" />
        </button>
        <div
          aria-hidden="true"
          className="mx-auto flex size-12 items-center justify-center rounded-full bg-accent/12 text-accent"
        >
          <LockIcon className="size-6" />
        </div>
        <h2 id="guest-limit-title" className="mt-4 text-xl font-semibold text-text">
          Sign in to keep chatting
        </h2>
        <p className="mt-2 text-sm leading-6 text-muted">
          You&apos;ve reached the {limit}-message guest limit. Log in or create a free account to continue without
          interruption.
        </p>
        <div className="mt-6 flex flex-col gap-2.5">
          <Link
            href="/register"
            className="flex w-full items-center justify-center rounded-full bg-accent px-4 py-2.5 text-sm font-medium text-on-accent hover:opacity-90"
          >
            Create free account
          </Link>
          <Link
            href="/login"
            className="flex w-full items-center justify-center rounded-full border border-border bg-bg px-4 py-2.5 text-sm font-medium hover:bg-hover"
          >
            Log in
          </Link>
          <button
            type="button"
            onClick={onClose}
            className="mt-1 text-xs text-muted hover:text-text"
          >
            Continue reading
          </button>
        </div>
      </div>
    </div>
  );
}

const SAVED_NOTES: Record<string, string> = {
  cancelled: "Stopped",
  failed: "The answer stopped early.",
  interrupted: "The answer stopped early.",
};

function Message({ message, guest }: { message: ChatMessage; guest: boolean }) {
  if (message.role === "user") {
    return (
      <div className="max-w-[85%] self-end rounded-3xl bg-bubble px-5 py-2.5 break-words whitespace-pre-wrap sm:max-w-[70%]">
        {message.text}
      </div>
    );
  }
  const note = message.note ?? SAVED_NOTES[message.status];
  const activity = message.activity;
  const sources = activity?.sources ?? [];
  const running = message.status === "running";
  return (
    <div className="min-w-0 break-words">
      {activity && <ActivityPanel activity={activity} running={running} />}
      {message.text && <Markdown text={linkCitations(message.text, sources)} />}
      {running && !message.text && !activity?.steps.length && (
        <p className="flex items-center gap-2 text-muted">
          <span aria-hidden="true" className="size-3 rounded-full bg-text motion-safe:animate-pulse" />
          Thinking…
        </p>
      )}
      {!running && <SourceList sources={sources} />}
      {note && <p className="pt-2 text-sm text-muted">{note}</p>}
      {message.status !== "running" && message.text && (
        <div className="-ml-2 flex items-center gap-1 pt-1">
          <CopyButton text={message.text} />
          <ListenButton text={message.text} guest={guest} />
          {message.saved !== false && <Rating messageId={message.id} initial={message.rating ?? 0} />}
        </div>
      )}
    </div>
  );
}

const action = "inline-flex size-8 items-center justify-center rounded-control text-muted hover:bg-hover hover:text-text";

function ListenButton({ text, guest }: { text: string; guest: boolean }) {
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
    speaker.current = new Speaker(() => setSpeaking(false), setProblem, guest);
    speaker.current.unlock();
    setSpeaking(speaker.current.say(text));
  }

  return (
    <>
      <button type="button" aria-label={speaking ? "Stop reading" : "Listen"} className={action} onClick={toggle}>
        {speaking ? <StopIcon /> : <SpeakerIcon className="size-[18px]" />}
      </button>
      <span role="status" className="text-sm text-muted">
        {problem}
      </span>
    </>
  );
}

/** Good answers teach the assistant; a bad one is not given again. */
function Rating({ messageId, initial }: { messageId: string; initial: number }) {
  const [rating, setRating] = useState(initial);
  const [problem, setProblem] = useState("");

  async function rate(wanted: number) {
    const next = rating === wanted ? 0 : wanted;
    const before = rating;
    setRating(next);
    setProblem("");
    try {
      await send("POST", `/messages/${messageId}/rating`, { body: { rating: next }, loggedIn: true });
    } catch (error) {
      if (!(error instanceof ApiFailure)) throw error;
      setRating(before);
      setProblem("Could not save your rating.");
    }
  }

  return (
    <>
      <button
        type="button"
        aria-label="Good answer"
        aria-pressed={rating === 1}
        className={`${action} ${rating === 1 ? "text-text" : ""}`}
        onClick={() => void rate(1)}
      >
        <ThumbUpIcon className={`size-[18px] ${rating === 1 ? "fill-current" : ""}`} />
      </button>
      <button
        type="button"
        aria-label="Bad answer"
        aria-pressed={rating === -1}
        className={`${action} ${rating === -1 ? "text-text" : ""}`}
        onClick={() => void rate(-1)}
      >
        <ThumbDownIcon className={`size-[18px] ${rating === -1 ? "fill-current" : ""}`} />
      </button>
      {problem && (
        <span role="status" className="text-sm text-danger">
          {problem}
        </span>
      )}
    </>
  );
}

function CopyButton({ text }: { text: string }) {
  const [label, setLabel] = useState("Copy");
  return (
    <button
      type="button"
      aria-label={label}
      className={action}
      onClick={() =>
        navigator.clipboard.writeText(text).then(
          () => setLabel("Copied"),
          () => setLabel("Could not copy"),
        )
      }
    >
      {label === "Copied" ? <CheckIcon className="size-[18px]" /> : <CopyIcon className="size-[18px]" />}
    </button>
  );
}
