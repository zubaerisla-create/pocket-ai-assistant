import { post } from "@/lib/browser-api";
import type { Recognition } from "./voice";

const CHECK_MS = 100;
const LOUD = 0.02;
const QUIET_END_MS = 1200;
const NO_SPEECH_MS = 8000;
const MAX_MS = 25_000;
// Keeps 25 seconds well under the server's size limit.
const BITS_PER_SECOND = 24_000;

/** Says when to stop: after a pause, when nobody speaks, or when it is too long. */
export class PauseFinder {
  heard = false;
  private quietMs = 0;
  private totalMs = 0;

  /** True when recording should end. */
  add(loudness: number, ms: number): boolean {
    this.totalMs += ms;
    if (loudness >= LOUD) {
      this.heard = true;
      this.quietMs = 0;
    } else this.quietMs += ms;
    return this.quietMs >= (this.heard ? QUIET_END_MS : NO_SPEECH_MS) || this.totalMs >= MAX_MS;
  }
}

export function canRecord(): boolean {
  return typeof MediaRecorder !== "undefined" && !!navigator.mediaDevices;
}

/** Records one sentence, and lets our own server turn it into text. */
export class ServerRecognition implements Recognition {
  lang = "en-US";
  interimResults = false;
  onresult: Recognition["onresult"] = null;
  onerror: Recognition["onerror"] = null;
  onend: Recognition["onend"] = null;
  private stopped = false;
  private aborted = false;
  private recorder: MediaRecorder | null = null;

  start() {
    void this.run();
  }

  stop() {
    this.stopped = true;
    if (this.recorder?.state === "recording") this.recorder.stop();
  }

  abort() {
    this.aborted = true;
    this.stop();
  }

  private async run() {
    let error = "";
    try {
      const sound = await this.record();
      if (!sound) error = "no-speech";
      else if (!this.aborted) {
        const body = { audio: await toBase64(sound), language: this.lang.slice(0, 2) };
        const { text } = await post<{ text: string }>("/speech/heard", body);
        if (text) this.onresult?.({ results: [[{ transcript: text }]] });
        else error = "no-speech";
      }
    } catch (problem) {
      const denied = problem instanceof DOMException && problem.name === "NotAllowedError";
      error = denied ? "not-allowed" : "server";
    }
    if (this.aborted) return;
    if (error) this.onerror?.({ error });
    this.onend?.();
  }

  /** Null when nobody spoke. */
  private async record(): Promise<Blob | null> {
    const microphone = await navigator.mediaDevices.getUserMedia({
      audio: { echoCancellation: true, noiseSuppression: true, channelCount: 1 },
    });
    const context = new AudioContext();
    let timer: ReturnType<typeof setInterval> | undefined;
    try {
      if (this.stopped) return null;
      const meter = context.createAnalyser();
      context.createMediaStreamSource(microphone).connect(meter);
      const samples = new Float32Array(meter.fftSize);
      const pause = new PauseFinder();
      const recorder = new MediaRecorder(microphone, { audioBitsPerSecond: BITS_PER_SECOND });
      this.recorder = recorder;
      const pieces: Blob[] = [];
      recorder.ondataavailable = (event) => pieces.push(event.data);
      const ended = new Promise((resolve) => (recorder.onstop = resolve));
      recorder.start();
      timer = setInterval(() => {
        meter.getFloatTimeDomainData(samples);
        const loudness = Math.sqrt(samples.reduce((sum, one) => sum + one * one, 0) / samples.length);
        if (pause.add(loudness, CHECK_MS) && recorder.state === "recording") recorder.stop();
      }, CHECK_MS);
      await ended;
      return pause.heard ? new Blob(pieces, { type: recorder.mimeType }) : null;
    } finally {
      clearInterval(timer);
      microphone.getTracks().forEach((track) => track.stop());
      void context.close();
    }
  }
}

async function toBase64(sound: Blob): Promise<string> {
  const bytes = new Uint8Array(await sound.arrayBuffer());
  let text = "";
  for (const byte of bytes) text += String.fromCharCode(byte);
  return btoa(text);
}
