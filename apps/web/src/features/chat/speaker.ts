import { ApiFailure, post } from "@/lib/browser-api";
import { speakable, speakInBrowser } from "./voice";

const MAX_CHARS = 300;
/** The first piece of an answer: short, so its sound comes back quickly. */
const FIRST_CHARS = 120;

/** Splits text at spaces into parts that the server accepts. */
export function parts(text: string, max = MAX_CHARS): string[] {
  const found: string[] = [];
  let rest = text.trim();
  while (rest.length > max) {
    const sentence = Math.max(...[". ", "! ", "? ", "। "].map((mark) => rest.lastIndexOf(mark, max - 2) + 1));
    const space = rest.lastIndexOf(" ", max);
    const at = sentence > 0 ? sentence : space > 0 ? space : max;
    found.push(rest.slice(0, at).trim());
    rest = rest.slice(at).trim();
  }
  if (rest) found.push(rest);
  return found;
}

/** Speaks with the server's voice. Falls back to the browser's voice. */
export class Speaker {
  private context: AudioContext | null = null;
  private source: AudioBufferSourceNode | null = null;
  // Changes on cancel, so old work stops itself.
  private round = 0;
  private waiting = "";
  private fetching = false;
  private playing = false;
  private ready: (AudioBuffer | string)[] = [];
  private useBrowser = false;

  constructor(
    private readonly onIdle: () => void,
    private readonly onProblem: (text: string) => void,
    private readonly browserOnly = false,
  ) {}

  /** Call from a tap: phones block sound that no tap started. */
  unlock() {
    this.useBrowser = this.browserOnly;
    if (!this.browserOnly) {
      this.context ??= new AudioContext();
      void this.context.resume();
    }
    if ("speechSynthesis" in window) speechSynthesis.speak(new SpeechSynthesisUtterance(""));
  }

  get idle() {
    return !this.waiting && !this.fetching && !this.playing && this.ready.length === 0;
  }

  /** False when there is nothing to say. */
  say(markdown: string): boolean {
    const text = speakable(markdown);
    if (!text) return false;
    this.waiting = `${this.waiting} ${text}`.trim();
    void this.fetchNext();
    return true;
  }

  cancel() {
    this.round += 1;
    this.waiting = "";
    this.ready = [];
    this.fetching = false;
    this.playing = false;
    this.source?.stop();
    this.source = null;
    if ("speechSynthesis" in window) speechSynthesis.cancel();
  }

  close() {
    this.cancel();
    void this.context?.close();
    this.context = null;
  }

  // One request at a time. Text that arrives meanwhile is joined, so a long
  // answer needs few requests.
  private async fetchNext() {
    if (this.fetching || !this.waiting) return;
    const starting = !this.playing && this.ready.length === 0;
    const [text = "", ...rest] = parts(this.waiting, starting ? FIRST_CHARS : MAX_CHARS);
    this.waiting = rest.join(" ");
    this.fetching = true;
    const round = this.round;
    let sound: AudioBuffer | string = text;
    if (!this.useBrowser) {
      try {
        sound = await this.load(text);
      } catch (error) {
        if (round !== this.round) return;
        // Do not keep asking a server that has no voice for us.
        this.useBrowser = true;
        if (error instanceof ApiFailure && error.code === "quota_exceeded") {
          this.onProblem("The AI voice has reached its limit. Using this device's voice.");
        }
      }
      if (round !== this.round) return;
    }
    this.fetching = false;
    this.ready.push(sound);
    this.playNext();
    void this.fetchNext();
  }

  private async load(text: string): Promise<AudioBuffer> {
    if (!this.context) throw new Error("not unlocked");
    const { audio } = await post<{ audio: string }>("/speech", { text });
    const bytes = Uint8Array.from(atob(audio), (letter) => letter.charCodeAt(0));
    return this.context.decodeAudioData(bytes.buffer);
  }

  private playNext() {
    if (this.playing) return;
    const sound = this.ready.shift();
    if (sound === undefined) {
      if (this.idle) this.onIdle();
      return;
    }
    this.playing = true;
    const round = this.round;
    const ended = () => {
      if (round !== this.round) return;
      this.playing = false;
      this.playNext();
    };
    if (typeof sound === "string") {
      const problem = speakInBrowser(sound, ended);
      if (!problem) return;
      this.onProblem(problem);
      ended();
    } else if (this.context) {
      this.source = this.context.createBufferSource();
      this.source.buffer = sound;
      this.source.connect(this.context.destination);
      this.source.onended = ended;
      this.source.start();
    }
  }
}
