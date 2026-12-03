import { afterEach, expect, it, vi } from "vitest";
import { send } from "./browser-api";

afterEach(() => vi.unstubAllGlobals());

it("adds the CSRF token only when logged in", async () => {
  const fetch = vi.fn(async (url: string, init?: RequestInit) => {
    void init;
    return url.endsWith("/auth/csrf") ? Response.json({ csrf_token: "abc" }) : new Response(null, { status: 204 });
  });
  vi.stubGlobal("fetch", fetch);
  await send("POST", "/auth/login");
  expect(fetch).toHaveBeenCalledTimes(1);
  await send("POST", "/auth/logout", { loggedIn: true });
  expect(fetch.mock.calls.at(-1)?.[1]?.headers).toMatchObject({ "X-CSRF-Token": "abc" });
});

it.each([
  ["our error", async () => Response.json({ error: { code: "invalid", message: "m", fields: { a: "b" } } }, { status: 422 }), "invalid"],
  ["a proxy page", async () => new Response("<html>", { status: 429 }), "unknown"],
  ["no connection", async () => Promise.reject(new TypeError("x")), "offline"],
])("explains %s", async (_, reply, code) => {
  vi.stubGlobal("fetch", vi.fn(reply));
  await expect(send("POST", "/x")).rejects.toMatchObject({ code });
});
