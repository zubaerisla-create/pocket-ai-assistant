import { afterEach, expect, it, vi } from "vitest";

vi.mock("server-only", () => ({}));
import { isApiReady } from "./api";

afterEach(() => vi.unstubAllGlobals());

const stub = (reply: () => Promise<Response>) => vi.stubGlobal("fetch", vi.fn(reply));

it("is ready when the API says ok", async () => {
  stub(async () => Response.json({ status: "ok" }));
  expect(await isApiReady()).toBe(true);
});

it.each([
  ["an error status", async () => Response.json({ error: {} }, { status: 503 })],
  ["a reply that is not JSON", async () => new Response("<html>")],
  ["no connection", async () => Promise.reject(new TypeError("down"))],
])("is not ready after %s", async (_, reply) => {
  stub(reply);
  expect(await isApiReady()).toBe(false);
});
