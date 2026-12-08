import { canRecord, ServerRecognition } from "./recorder";
import { Speaker } from "./speaker";
import { MIC_ERRORS, recognitionClass, type Recognition } from "./voice";

export type Phase = "off" | "listening" | "thinking" | "speaking";
export type Answer = { id: string; text: string; failed: boolean };

type Events = {
  onPhase: (phase: Phase) => void;
  onProblem: (text: string) => void;
  onHeard: (text: string) => void;
  onStopAnswer: () => void;
  browserOnly?: boolean;
};

const QUIET_ROUNDS = 3;
/** After the last word heard, how long a pause ends the turn. The browser itself waits longer. */
const END_OF_TURN_MS = 1000;

/** How far the text can be spoken now: whole sentences, and no open code block. */
export function speakableEnd(text: string, from: number, done: boolean): number {
  if (done) return text.length;
  let end = from;
  for (const found of text.slice(from).matchAll(/[.!?](?=\s)|[।\n]/g)) end = from + found.index + 1;
  if (text.slice(0, end).split("```").length % 2 === 0) end = text.lastIndexOf("```", end - 1);
  return Math.max(end, from);
}

/** A spoken conversation: listen, send, speak the answer, listen again. */
export class LiveTalk {
  private phase: Phase = "off";
  private language = "en-US";
  private serverHears = false;
  private recognition: Recognition | null = null;
  private quietRounds = 0;
  private readonly speaker: Speaker;
  private spokenTo = 0;
  private muted = false;
  private sawBusy = false;
  private busy = false;
  private lastId = "";
  private oldId = "";

  constructor(private readonly events: Events) {
    this.speaker = new Speaker(() => this.spoken(), events.onProblem, Boolean(events.browserOnly));
  }

  /** With `serverHears`, our own server turns speech into text. */
  start(language: string, serverHears = false) {
    this.language = language;
    this.serverHears = serverHears && canRecord();
    this.events.onProblem("");
    if (!this.recognitionClass()) {
      this.events.onProblem("This browser cannot do live talk. Try Chrome.");
      return;
    }
    this.speaker.unlock();
    this.quietRounds = 0;
    this.listen();
  }

  stop(problem = "") {
    const old = this.recognition;
    this.recognition = null;
    old?.abort();
    this.speaker.close();
    this.setPhase("off");
    if (problem) this.events.onProblem(problem);
  }

  /** Cuts the answer, then listens again. */
  interrupt() {
    if (this.phase !== "thinking" && this.phase !== "speaking") return;
    this.muted = true;
    this.speaker.cancel();
    if (this.busy) {
      this.setPhase("thinking");
      this.events.onStopAnswer();
    } else this.listen();
  }

  /** Call whenever the newest message or the busy state changes. */
  update(answer: Answer | undefined, busy: boolean) {
    this.busy = busy;
    this.lastId = answer?.id ?? "";
    if (this.phase !== "thinking" && this.phase !== "speaking") return;
    if (busy) this.sawBusy = true;
    if (!this.sawBusy) return;
    // The message was refused, or the answer failed: do not try again by itself.
    if (!answer || answer.id === this.oldId || (answer.failed && !this.muted)) {
      if (!busy) this.stop();
      return;
    }
    this.speakMore(answer.text, !busy);
    if (!busy && this.speaker.idle) this.listen();
  }

  private speakMore(text: string, done: boolean) {
    const end = speakableEnd(text, this.spokenTo, done);
    const part = text.slice(this.spokenTo, end);
    this.spokenTo = end;
    if (!this.muted && this.speaker.say(part)) this.setPhase("speaking");
  }

  private spoken() {
    if (this.phase !== "speaking") return;
    if (this.busy) this.setPhase("thinking");
    else this.listen();
  }

  private recognitionClass() {
    return this.serverHears ? ServerRecognition : recognitionClass();
  }

  private listen() {
    const Made = this.recognitionClass();
    if (!Made) return;
    const recognition: Recognition = new Made();
    let heard = "";
    let error = "";
    let pause: ReturnType<typeof setTimeout> | undefined;
    recognition.lang = this.language;
    // Words as they are heard, so a short pause can end the turn.
    recognition.interimResults = true;
    recognition.onresult = (event) => {
      heard = Array.from(event.results, (result) => result[0]?.transcript ?? "")
        .join(" ")
        .trim();
      clearTimeout(pause);
      pause = setTimeout(() => {
        if (this.recognition === recognition) recognition.stop();
      }, END_OF_TURN_MS);
    };
    recognition.onerror = (event) => {
      error = event.error;
    };
    recognition.onend = () => {
      clearTimeout(pause);
      if (this.recognition !== recognition) return;
      this.recognition = null;
      if (heard) this.send(heard);
      else if (error && error !== "no-speech") this.stop(MIC_ERRORS[error] ?? "Live talk stopped.");
      else if (++this.quietRounds >= QUIET_ROUNDS) this.stop("Live talk ended because it was quiet.");
      else this.listen();
    };
    this.recognition = recognition;
    this.setPhase("listening");
    try {
      recognition.start();
    } catch {
      this.stop("The microphone could not start. Please try again.");
    }
  }

  private send(text: string) {
    this.quietRounds = 0;
    this.spokenTo = 0;
    this.muted = false;
    this.sawBusy = false;
    this.oldId = this.lastId;
    this.setPhase("thinking");
    this.events.onHeard(text);
  }

  private setPhase(phase: Phase) {
    this.phase = phase;
    this.events.onPhase(phase);
  }
}
