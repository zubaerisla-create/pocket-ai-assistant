import { expect, it, vi } from "vitest";
import { BargeIn, level } from "./barge";

const quiet = 0.002;
const talking = 0.2;

function frames(barge: BargeIn, value: number, count: number) {
  for (let i = 0; i < count; i += 1) barge.hear(value);
}

it("measures loudness", () => {
  expect(level(new Float32Array([0, 0, 0]))).toBe(0);
  expect(level(new Float32Array([0.5, -0.5]))).toBeCloseTo(0.5);
});

it("cuts in after a moment of speech, only while armed", () => {
  const onSpeech = vi.fn();
  const barge = new BargeIn(onSpeech);
  frames(barge, quiet, 20);
  frames(barge, talking, 20);
  expect(onSpeech).not.toHaveBeenCalled();
  barge.arm(true);
  frames(barge, talking, 7);
  expect(onSpeech).not.toHaveBeenCalled();
  frames(barge, talking, 1);
  expect(onSpeech).toHaveBeenCalledOnce();
  // Disarmed by cutting in: more speech does not cut in again.
  frames(barge, talking, 20);
  expect(onSpeech).toHaveBeenCalledOnce();
});

it("ignores a short click and a steady noisy room", () => {
  const onSpeech = vi.fn();
  const barge = new BargeIn(onSpeech);
  barge.arm(true);
  frames(barge, talking, 3);
  frames(barge, quiet, 2);
  frames(barge, talking, 3);
  expect(onSpeech).not.toHaveBeenCalled();
  // A fan, heard while listening: the level it learns rises with the room.
  barge.arm(false);
  const fan = 0.03;
  for (let i = 0; i < 300; i += 1) barge.hear(i % 4 === 0 ? fan : fan * 0.9);
  barge.arm(true);
  frames(barge, fan, 20);
  expect(onSpeech).not.toHaveBeenCalled();
});
