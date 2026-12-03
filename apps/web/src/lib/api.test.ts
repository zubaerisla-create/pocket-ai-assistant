import { afterEach, expect, it, vi } from "vitest";

vi.mock("server-only", () => ({}));
vi.mock("next/headers", () => ({ cookies: async () => ({ toString: () => "session=abc" }) }));
import { getSessions } from "./api";

afterEach(() => vi.unstubAllGlobals());

it("forwards the person's cookie", async () => {
  const fetch = vi.fn(async (url: URL, init?: RequestInit) => {
    void url;
    void init;
    return Response.json({ items: [{ id: "1" }] });
  });
  vi.stubGlobal("fetch", fetch);
  expect(await getSessions()).toHaveLength(1);
  expect(fetch.mock.calls[0]?.[1]?.headers).toEqual({ cookie: "session=abc" });
});

it("treats 401 as logged out, and other errors as errors", async () => {
  vi.stubGlobal("fetch", vi.fn(async () => new Response(null, { status: 401 })));
  expect(await getSessions()).toEqual([]);
  vi.stubGlobal("fetch", vi.fn(async () => new Response(null, { status: 503 })));
  await expect(getSessions()).rejects.toThrow("503");
});
