import type { AdminProvider } from "@assistant/api-client";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ProviderList } from "./models-panel";

const refresh = vi.fn();
vi.mock("next/navigation", () => ({ useRouter: () => ({ refresh }) }));

const reply = vi.fn<(url: string, init?: RequestInit) => Promise<Response>>();
beforeEach(() => {
  vi.stubGlobal("fetch", reply);
  reply.mockImplementation(async (url) =>
    url.endsWith("/auth/csrf")
      ? Response.json({ csrf_token: "t" })
      : url.endsWith("/key")
        ? Response.json({ hidden: ["Llama 3.3 70B"] })
        : new Response(null, { status: 204 }),
  );
});
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  vi.unstubAllGlobals();
});

const openai: AdminProvider = {
  code: "openai",
  name: "OpenAI",
  takes_key: true,
  key_page: "https://platform.openai.com/api-keys",
  key_hint: null,
  key_updated_at: null,
  ready: false,
  needs_account: false,
  account_id: null,
  models: [{ id: "m1", remote_id: "gpt-5", name: "GPT-5", shown: true }],
};

/** The calls that change something, without the CSRF token ones. */
const changes = () =>
  reply.mock.calls
    .filter(([url]) => !url.endsWith("/auth/csrf"))
    .map(([url, init]) => [url, init?.method, JSON.parse(String(init?.body))]);

it("saves a key and never shows a saved one", async () => {
  render(<ProviderList providers={[openai, { ...openai, code: "xai", name: "xAI", key_hint: "xai…9f2c", ready: true }]} />);
  const [first, second] = screen.getAllByRole("listitem").filter((item) => item.querySelector("h3"));
  expect(within(first!).getByText("Needs a key")).toBeTruthy();
  expect(within(second!).getByText(/In the chat · 1 model/)).toBeTruthy();
  expect(within(second!).getByPlaceholderText(/Saved: xai…9f2c/)).toBeTruthy();

  await userEvent.type(within(first!).getByLabelText("API key"), "sk-secret-123456");
  await userEvent.click(within(first!).getByRole("button", { name: "Save key" }));
  expect(changes()).toEqual([
    ["/api/v1/admin/providers/openai/key", "PUT", { api_key: "sk-secret-123456", account_id: null }],
  ]);
  expect(await within(first!).findByText(/Hidden because this key cannot use them: Llama 3.3 70B/)).toBeTruthy();
  expect(refresh).toHaveBeenCalled();
  expect((within(first!).getByLabelText("API key") as HTMLInputElement).value).toBe("");
});

it("shows or hides a model in the chat", async () => {
  render(<ProviderList providers={[openai]} />);
  const box = screen.getByRole("checkbox", { name: "Show in chat" }) as HTMLInputElement;
  expect(box.checked).toBe(true);
  await userEvent.click(box);
  expect(box.checked).toBe(false);
  expect(changes()).toEqual([["/api/v1/admin/models/m1", "PATCH", { shown: false }]]);
});

it("adds a model by its ID", async () => {
  render(<ProviderList providers={[openai]} />);
  await userEvent.click(screen.getByText("Add a model"));
  await userEvent.type(screen.getByLabelText("Model ID"), "gpt-6");
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  expect(changes()).toEqual([
    ["/api/v1/admin/providers/openai/models", "POST", { remote_id: "gpt-6", name: "gpt-6" }],
  ]);
});

it("asks Cloudflare for the account too", async () => {
  render(<ProviderList providers={[{ ...openai, code: "cloudflare", name: "Cloudflare", needs_account: true }]} />);
  await userEvent.type(screen.getByLabelText("Account ID"), "abc123def456");
  await userEvent.type(screen.getByLabelText("API key"), "cf-token-123456");
  await userEvent.click(screen.getByRole("button", { name: "Save key" }));
  expect(changes()).toEqual([
    ["/api/v1/admin/providers/cloudflare/key", "PUT", { api_key: "cf-token-123456", account_id: "abc123def456" }],
  ]);
});
