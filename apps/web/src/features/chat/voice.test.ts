import { act, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { speakInBrowser, speakable, useDictation } from "./voice";

afterEach(() => vi.unstubAllGlobals());

it("does not read marks, links or code aloud", () => {
  expect(speakable("## Hi **you** [site](https://a.co)\n```js\nx\n```\nhttps://b.co end")).toBe("Hi you site end");
  expect(speakable("Rate is 124.75 Taka [2][3]. ঢাকায় ২৭°C【4】। Array [1, 2] end")).toBe(
    "Rate is 124.75 Taka . ঢাকায় ২৭°C। Array end",
  );
});

it("says when there is no Bangla voice", () => {
  vi.stubGlobal("speechSynthesis", { getVoices: () => [{ lang: "en-US" }], speak: vi.fn(), cancel: vi.fn() });
  expect(speakInBrowser("আমি ভালো আছি", vi.fn())).toContain("no Bangla voice");
});

it("types what it heard, and explains a blocked microphone", () => {
  let made: Record<string, (event?: unknown) => void> = {};
  vi.stubGlobal(
    "SpeechRecognition",
    class {
      start = vi.fn();
      abort = vi.fn();
      constructor() {
        made = this as never;
      }
    },
  );
  const onText = vi.fn();
  const { result } = renderHook(() => useDictation("bn-BD", onText));
  act(() => result.current.toggle());
  expect(result.current.listening).toBe(true);
  act(() => made.onresult?.({ results: [[{ transcript: "কেমন আছো" }]] }));
  expect(onText).toHaveBeenCalledWith("কেমন আছো");
  act(() => made.onerror?.({ error: "not-allowed" }));
  act(() => made.onend?.());
  expect(result.current.problem).toContain("Allow the microphone");
  expect(result.current.listening).toBe(false);
});

it("works without browser support", () => {
  const { result } = renderHook(() => useDictation("bn-BD", vi.fn()));
  act(() => result.current.toggle());
  expect(result.current.problem).toContain("Chrome");
});
