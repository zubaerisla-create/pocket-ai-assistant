/** How often the microphone's level is read. */
const FRAME_MS = 30;
/** Speech this long, while armed, cuts in: a cough or a click is shorter. */
const LOUD_FRAMES = 8;
/** Louder than the room's usual level by this much counts as speech. */
const RATIO = 3;
/** Never quieter than this: a silent room would otherwise make any sound speech. */
const MIN_LEVEL = 0.015;

/** The loudness of a stretch of sound, from 0 to 1. */
export function level(samples: Float32Array): number {
  let sum = 0;
  for (const sample of samples) sum += sample * sample;
  return Math.sqrt(sum / Math.max(samples.length, 1));
}

/**
 * Hears the person start talking while the assistant thinks or speaks, so they
 * can cut in just by talking, as on a phone call. The browser's echo
 * cancellation keeps the assistant's own voice out; the room level it learns
 * covers what is left.
 */
export class BargeIn {
  private stream: MediaStream | null = null;
  private context: AudioContext | null = null;
  private timer: ReturnType<typeof setInterval> | undefined;
  private armed = false;
  private floor = MIN_LEVEL / RATIO;
  private loud = 0;
  private opening = 0;

  constructor(private readonly onSpeech: () => void) {}

  /** Call from a tap. Without a microphone, the Interrupt button still works. */
  async open() {
    if (this.stream || typeof navigator === "undefined" || !navigator.mediaDevices?.getUserMedia) return;
    const opening = ++this.opening;
    // Made before waiting, inside the tap, so it is allowed to run.
    const context = new AudioContext();
    let stream: MediaStream;
    try {
      stream = await navigator.mediaDevices.getUserMedia({
        audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true },
      });
    } catch {
      void context.close();
      return;
    }
    if (opening !== this.opening) {
      stream.getTracks().forEach((track) => track.stop());
      void context.close();
      return;
    }
    this.stream = stream;
    this.context = context;
    void context.resume();
    const analyser = context.createAnalyser();
    analyser.fftSize = 1024;
    context.createMediaStreamSource(stream).connect(analyser);
    const samples = new Float32Array(analyser.fftSize);
    this.timer = setInterval(() => {
      analyser.getFloatTimeDomainData(samples);
      this.hear(level(samples));
    }, FRAME_MS);
  }

  /** Armed while the assistant thinks or speaks. */
  arm(on: boolean) {
    this.armed = on;
    this.loud = 0;
  }

  close() {
    this.opening += 1;
    this.armed = false;
    clearInterval(this.timer);
    this.timer = undefined;
    this.stream?.getTracks().forEach((track) => track.stop());
    this.stream = null;
    void this.context?.close();
    this.context = null;
  }

  /** One reading of the microphone's level. */
  hear(now: number) {
    const loud = now > Math.max(MIN_LEVEL, this.floor * RATIO);
    // Follows the room's usual level: falls fast and rises slowly. While it is
    // loud it rises very slowly, so talking does not hide talking, yet a fan
    // that never stops is learned within about ten seconds.
    const rate = now < this.floor ? 0.3 : loud ? 0.002 : 0.02;
    this.floor += (now - this.floor) * rate;
    if (!loud) {
      this.loud = 0;
      return;
    }
    this.loud += 1;
    if (this.armed && this.loud >= LOUD_FRAMES) {
      this.arm(false);
      this.onSpeech();
    }
  }
}
