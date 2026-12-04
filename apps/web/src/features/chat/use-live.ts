"use client";

import { useEffect, useRef, useState } from "react";
import { request } from "@/lib/browser-api";
import { LiveTalk, type Phase } from "./live";
import type { ChatMessage } from "./use-chat";

export function useLive(
  last: ChatMessage | undefined,
  busy: boolean,
  onHeard: (text: string) => void,
  onStopAnswer: () => void,
) {
  const [phase, setPhase] = useState<Phase>("off");
  const [problem, setProblem] = useState("");
  const [language, setLanguage] = useState("bn-BD");
  const [serverHears, setServerHears] = useState(false);
  const talk = useRef<LiveTalk | null>(null);
  const newest = useRef({ onHeard, onStopAnswer });

  useEffect(() => {
    newest.current = { onHeard, onStopAnswer };
  });

  // Asked early: live talk must start inside the tap itself.
  useEffect(() => {
    request("/speech/settings", { cache: "no-store" })
      .then((response) => response.json() as Promise<{ hears: boolean }>)
      .then((settings) => setServerHears(settings.hears))
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    const made = new LiveTalk({
      onPhase: setPhase,
      onProblem: setProblem,
      onHeard: (text) => newest.current.onHeard(text),
      onStopAnswer: () => newest.current.onStopAnswer(),
    });
    talk.current = made;
    return () => made.stop();
  }, []);

  useEffect(() => {
    talk.current?.update(last && { id: last.id, text: last.text, failed: last.status === "failed" }, busy);
  }, [last, busy]);

  return {
    phase,
    problem,
    language,
    serverHears,
    start: () => talk.current?.start(language, serverHears),
    stop: () => talk.current?.stop(),
    interrupt: () => talk.current?.interrupt(),
    changeLanguage: (next: string) => {
      setLanguage(next);
      talk.current?.stop();
      talk.current?.start(next, serverHears);
    },
  };
}
