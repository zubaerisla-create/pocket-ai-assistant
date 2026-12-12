import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { parts } from "./speaker";
import { LiveTalk, speakableEnd, type Phase } from "./live";

const api = vi.hoisted(() => ({
  post: vi.fn<(path: string, body: { text: string }) => Promise<{ audio: string }>>(),
}));
vi.mock("@/lib/browser-api", () => ({ ApiFailure: class extends Error {}, post: api.post }));

const settle = () => new Promise((resolve) => setTimeout(resolve));

type Mic = { onresult: (event: unknown) => void; onerror: (event: unknown) => void; onend: () => void };
let mic: Mic;
let said: { text: string; onend: () => void }[];
let phase: Phase;
const onHeard = vi.fn();
const onProblem = vi.fn();
const onStopAnswer = vi.fn();
let talk: LiveTalk;

beforeEach(() => {
  vi.clearAllMocks();
  said = [];
  vi.stubGlobal(
    "SpeechRecognition",
    class {
      start = vi.fn();
      abort = vi.fn();
      constructor() {
        mic = this as never;
      }
    },
  );
  vi.stubGlobal(
    "AudioContext",
    class {
      resume = vi.fn();
      close = vi.fn();
      decodeAudioData = (bytes: ArrayBuffer) => Promise.resolve({ text: new TextDecoder().decode(bytes) });
      createBufferSource = () => {
        const source = {
          buffer: { text: "" },
          connect: vi.fn(),
          stop: vi.fn(),
          start: () => said.push({ text: source.buffer.text, onend: () => source.onended() }),
          onended: () => undefined as void,
        };
        return source;
      };
    },
  );
  api.post.mockImplementation((_, { text }) => Promise.resolve({ audio: btoa(text) }));
  talk = new LiveTalk({ onPhase: (next) => (phase = next), onProblem, onHeard, onStopAnswer });
  talk.start("en-US");
});
afterEach(() => vi.unstubAllGlobals());

function hear(text: string) {
  mic.onresult({ results: [[{ transcript: text }]] });
  mic.onend();
}
const answer = (text: string, busy: boolean, failed = false) => talk.update({ id: "a", text, failed }, busy);

it("finds whole sentences outside code", () => {
  expect(speakableEnd("Hi. It is 3.5 now", 0, false)).toBe(3);
  expect(speakableEnd("আমি ভালো। তুমি", 0, false)).toBe(9);
  expect(speakableEnd("Hi.\n```\ncode.\n", 0, false)).toBe(4);
  expect(speakableEnd("no end", 0, true)).toBe(6);
});

it("sends, speaks while the answer arrives, then listens again", async () => {
  hear("hello");
  expect(onHeard).toHaveBeenCalledWith("hello");
  answer("One. Tw", true);
  await settle();
  expect(said.map((one) => one.text)).toEqual(["One."]);
  answer("One. Two", false);
  await settle();
  said[0]?.onend();
  expect(said[1]?.text).toBe("Two");
  expect(phase).toBe("speaking");
  said[1]?.onend();
  expect(phase).toBe("listening");
});

it("can be interrupted, and stays silent until the answer has stopped", async () => {
  hear("hello");
  answer("One. T", true);
  await settle();
  talk.interrupt();
  expect(onStopAnswer).toHaveBeenCalled();
  said[0]?.onend();
  answer("One. Two. ", true);
  await settle();
  expect(said).toHaveLength(1);
  answer("One. Two. ", false);
  expect(phase).toBe("listening");
});

it("stops talking and listens when the person starts speaking", async () => {
  hear("hello");
  answer("One. Two. Three", true);
  await settle();
  expect(phase).toBe("speaking");
  const barge = (talk as unknown as { barge: { hear: (level: number) => void } }).barge;
  for (let i = 0; i < 10; i += 1) barge.hear(0.3);
  expect(onStopAnswer).toHaveBeenCalled();
  expect(phase).toBe("listening");
  // What they say is held until the cut answer has stopped, then sent.
  hear("wait, what about tomorrow?");
  expect(onHeard).toHaveBeenCalledTimes(1);
  answer("One. Two. Three", false);
  expect(onHeard).toHaveBeenLastCalledWith("wait, what about tomorrow?");
  expect(phase).toBe("thinking");
  talk.update({ id: "b", text: "Tomorrow is sunny. ", failed: false }, true);
  await settle();
  expect(said.at(-1)?.text).toBe("Tomorrow is sunny.");
});

it("ends when an answer fails or a message is refused", () => {
  hear("hello");
  answer("", true);
  answer("", false, true);
  expect(phase).toBe("off");
  answer("old", false);
  talk.start("en-US");
  hear("again");
  answer("old", true);
  answer("old", false);
  expect(phase).toBe("off");
});

it("ends after silence, and explains a blocked microphone", () => {
  mic.onend();
  mic.onend();
  mic.onend();
  expect(phase).toBe("off");
  talk.start("en-US");
  mic.onerror({ error: "not-allowed" });
  mic.onend();
  expect(phase).toBe("off");
  expect(onProblem).toHaveBeenLastCalledWith(expect.stringContaining("Allow the microphone"));
});

it("uses the device's voice when the AI voice is not available", async () => {
  const speak = vi.fn();
  vi.stubGlobal(
    "SpeechSynthesisUtterance",
    class {
      constructor(public text: string) {}
    },
  );
  vi.stubGlobal("speechSynthesis", { getVoices: () => [{ lang: "en-US" }], cancel: vi.fn(), speak });
  api.post.mockRejectedValue(new Error("no"));
  hear("hello");
  answer("One. ", true);
  await settle();
  expect(speak).toHaveBeenCalledWith(expect.objectContaining({ text: "One." }));
});

it("cuts long text into parts at sentences", () => {
  expect(parts("One two. Three four five", 12)).toEqual(["One two.", "Three four", "five"]);
});

it("ends the turn soon after the last word, without waiting for the browser", () => {
  vi.useFakeTimers();
  const stop = vi.fn(() => mic.onend());
  Object.assign(mic, { stop });
  mic.onresult({ results: [[{ transcript: "what is" }]] });
  vi.advanceTimersByTime(600);
  mic.onresult({ results: [[{ transcript: "what is the time" }]] });
  vi.advanceTimersByTime(600);
  expect(stop).not.toHaveBeenCalled();
  vi.advanceTimersByTime(500);
  expect(stop).toHaveBeenCalledOnce();
  expect(onHeard).toHaveBeenCalledWith("what is the time");
  vi.useRealTimers();
});

it("keeps the first spoken piece short, so the voice starts sooner", async () => {
  hear("tell me");
  const long = `${"Word ".repeat(40).trim()}. ${"More ".repeat(40).trim()}.`;
  answer(long, true);
  await settle();
  expect(api.post.mock.calls[0]?.[1].text.length).toBeLessThanOrEqual(120);
});
