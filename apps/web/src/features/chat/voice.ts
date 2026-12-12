"use client";

import { useEffect, useRef, useState } from "react";

// Not in TypeScript's own types yet.
export type Recognition = {
  lang: string;
  interimResults: boolean;
  onresult: ((event: { results: ArrayLike<ArrayLike<{ transcript: string }>> }) => void) | null;
  onerror: ((event: { error: string }) => void) | null;
  onend: (() => void) | null;
  start: () => void;
  stop: () => void;
  abort: () => void;
};

export function recognitionClass(): (new () => Recognition) | undefined {
  if (typeof window === "undefined") return undefined;
  const found = window as unknown as Record<string, (new () => Recognition) | undefined>;
  return found.SpeechRecognition ?? found.webkitSpeechRecognition;
}

export const MIC_ERRORS: Record<string, string> = {
  "not-allowed": "Allow the microphone in your browser first.",
  "no-speech": "I did not hear anything.",
  server: "Our server could not hear you. Please try again.",
  network: "Voice typing needs the internet.",
};

/** Voice typing, done by the browser. Chrome sends the sound to Google. */
export function useDictation(language: string, onText: (text: string) => void) {
  const [listening, setListening] = useState(false);
  const [problem, setProblem] = useState("");
  const current = useRef<Recognition | null>(null);

  useEffect(() => () => current.current?.abort(), []);

  function toggle() {
    if (current.current) {
      current.current.stop();
      return;
    }
    const Recognition = recognitionClass();
    if (!Recognition) {
      setProblem("This browser cannot do voice typing. Try Chrome.");
      return;
    }
    const recognition = new Recognition();
    recognition.lang = language;
    recognition.interimResults = false;
    recognition.onresult = (event) => {
      onText(
        Array.from(event.results, (result) => result[0]?.transcript ?? "")
          .join(" ")
          .trim(),
      );
    };
    recognition.onerror = (event) => setProblem(MIC_ERRORS[event.error] ?? "Voice typing stopped.");
    recognition.onend = () => {
      current.current = null;
      setListening(false);
    };
    setProblem("");
    current.current = recognition;
    setListening(true);
    recognition.start();
  }

  return { listening, problem, toggle };
}

/** Text without Markdown marks, so they are not read aloud. */
export function speakable(markdown: string): string {
  return markdown
    .replace(/```[\s\S]*?```/g, " ")
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/https?:\/\/\S+/g, " ")
    // Source numbers such as [2], [1][3] or 【4】 are for reading, not for hearing.
    .replace(/[[【]\s*[\d০-৯,\s†:L-]+[\]】]/g, "")
    .replace(/[*_`#>|~]/g, "")
    .replace(/\s+/g, " ")
    .trim();
}

/** Says why the browser could not speak, or an empty text. */
export function speakInBrowser(text: string, onEnd: () => void): string {
  if (!("speechSynthesis" in window)) return "This browser cannot read aloud.";
  const isBangla = /[ঀ-৿]/.test(text);
  const language = isBangla ? "bn" : "en";
  const voice = speechSynthesis.getVoices().find((found) => found.lang.toLowerCase().startsWith(language));
  if (isBangla && !voice) return "This device has no Bangla voice.";
  const speech = new SpeechSynthesisUtterance(text);
  if (voice) speech.voice = voice;
  speech.lang = voice?.lang ?? language;
  speech.onend = onEnd;
  speech.onerror = onEnd;
  speechSynthesis.speak(speech);
  return "";
}
