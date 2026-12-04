import { afterEach, expect, it, vi } from "vitest";
import { PauseFinder, ServerRecognition } from "./recorder";

const post = vi.hoisted(() => vi.fn());
vi.mock("@/lib/browser-api", () => ({ post }));
afterEach(() => vi.unstubAllGlobals());

function ticks(pause: PauseFinder, loudness: number): number {
  for (let count = 1; count < 1000; count++) if (pause.add(loudness, 100)) return count;
  return -1;
}

it("ends after a pause, in silence, or when too long", () => {
  const spoken = new PauseFinder();
  spoken.add(0.1, 100);
  expect(ticks(spoken, 0)).toBe(12);
  expect(spoken.heard).toBe(true);
  expect(ticks(new PauseFinder(), 0)).toBe(80);
  expect(ticks(new PauseFinder(), 0.1)).toBe(250);
});

it("explains a blocked microphone", async () => {
  vi.stubGlobal("navigator", {
    mediaDevices: { getUserMedia: () => Promise.reject(new DOMException("no", "NotAllowedError")) },
  });
  const ear = new ServerRecognition();
  const error = vi.fn();
  ear.onerror = error;
  await new Promise<void>((resolve) => {
    ear.onend = resolve;
    ear.start();
  });
  expect(error).toHaveBeenCalledWith({ error: "not-allowed" });
  expect(post).not.toHaveBeenCalled();
});
