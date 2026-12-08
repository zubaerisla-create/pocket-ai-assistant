import { cleanup, createEvent, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ChatView } from "./chat-view";
import { followAnswer, sendMessage } from "./chat-stream";
import { Composer } from "./composer";
import { Markdown } from "./markdown";
import { readEvents } from "./sse";

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn(), refresh: vi.fn() }) }));

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

const block = (id: number, name: string, data: object) =>
  `id: ${id}\nevent: ${name}\ndata: ${JSON.stringify(data)}\n\n`;
const START = block(1, "started", { generation_id: "g1" });

function stream(text: string, size = 1000): ReadableStream<Uint8Array> {
  const bytes = new TextEncoder().encode(text);
  return new ReadableStream({
    start(controller) {
      for (let at = 0; at < bytes.length; at += size) controller.enqueue(bytes.slice(at, at + size));
      controller.close();
    },
  });
}

it("reads events at any packet size", async () => {
  for (const size of [1, 2, 3, 7]) {
    const found = [];
    const text = `: note\n\n${block(1, "delta", { text: "আমি" })}${block(2, "completed", {})}`;
    for await (const event of readEvents(stream(text, size))) found.push(event.name + event.data);
    expect(found).toEqual(['delta{"text":"আমি"}', "completed{}"]);
  }
});

describe("streaming", () => {
  const fetch = vi.fn<(url: string, init?: RequestInit) => Promise<Response>>();
  let text = "";
  const handlers = {
    onStart: vi.fn(),
    onText: (more: string, replace: boolean) => {
      text = replace ? more : text + more;
    },
  };
  beforeEach(() => {
    text = "";
    fetch.mockReset();
    vi.stubGlobal("fetch", fetch);
  });

  it("sends once, with a key against double sending", async () => {
    fetch.mockResolvedValueOnce(Response.json({ csrf_token: "c" }));
    fetch.mockResolvedValueOnce(
      new Response(stream(START + block(2, "delta", { text: "Hi" }) + block(3, "completed", { finish_reason: "complete" }))),
    );
    const end = await sendMessage("c1", { text: "x", model_id: "m", use_news: false }, handlers);
    expect(end).toEqual({ status: "complete", cutShort: false });
    expect(text).toBe("Hi");
    expect(handlers.onStart).toHaveBeenCalledWith("g1", undefined);
    expect(fetch.mock.calls[1]?.[1]?.headers).toHaveProperty("Idempotency-Key");
  });

  it("reconnects from the last event it saw", async () => {
    vi.useFakeTimers();
    fetch.mockResolvedValueOnce(new Response(stream(START + block(2, "delta", { text: "A" }))));
    fetch.mockRejectedValueOnce(new TypeError("offline"));
    fetch.mockResolvedValueOnce(new Response(stream(block(3, "delta", { text: "B" }) + block(4, "cancelled", {}))));
    const end = followAnswer("g1", handlers);
    await vi.runAllTimersAsync();
    expect(await end).toEqual({ status: "cancelled" });
    expect(text).toBe("AB");
    expect(fetch.mock.calls[2]?.[1]?.headers).toEqual({ "Last-Event-ID": "2" });
  });

  it("gives up after several tries", async () => {
    vi.useFakeTimers();
    fetch.mockRejectedValue(new TypeError("offline"));
    const end = followAnswer("g1", handlers);
    await vi.runAllTimersAsync();
    expect(await end).toMatchObject({ status: "failed" });
  });

  it("shows why the server refused", async () => {
    fetch.mockResolvedValue(
      Response.json({ error: { code: "quota_exceeded", message: "Limit", fields: {} } }, { status: 429 }),
    );
    await expect(followAnswer("g1", handlers)).rejects.toMatchObject({ code: "quota_exceeded" });
  });
});

it("makes dangerous AI text harmless", () => {
  const { container } = render(
    <Markdown
      text={'<script>alert(1)</script>\n\n<img src=x onerror=alert(1)>\n\n[bad](javascript:alert(1)) [ok](https://a.co)\n\n![spy](https://evil.example/p.png)'}
    />,
  );
  expect(container.querySelector("script, img")).toBeNull();
  const links = [...container.querySelectorAll("a")].map((link) => link.getAttribute("href"));
  expect(links).toEqual(["", "https://a.co"]);
});

describe("composer", () => {
  const onSend = vi.fn();
  const onStop = vi.fn();
  const onInternet = vi.fn();
  const onModel = vi.fn();
  const models = [
    { id: "local", name: "Local AI", provider: "Ours", notice: null },
    { id: "fast", name: "Gemini 3.5 Flash-Lite", provider: "Google", notice: "Test only." },
  ];
  const show = (busy = false) =>
    render(
      <Composer
        models={models}
        modelId="local"
        onModel={onModel}
        ready
        notice="Test only."
        busy={busy}
        useInternet={false}
        onInternet={onInternet}
        onSend={onSend}
        onStop={onStop}
        onLive={vi.fn()}
      />,
    );
  beforeEach(() => vi.clearAllMocks());

  it("switches the model next to the Internet button", async () => {
    show();
    await userEvent.selectOptions(screen.getByLabelText("AI model"), "fast");
    expect(onModel).toHaveBeenCalledWith("fast");
  });

  it("sends on Enter and adds a line on Shift+Enter", async () => {
    show();
    const box = screen.getByLabelText("Message");
    await userEvent.type(box, "one{Shift>}{Enter}{/Shift}two");
    expect(onSend).not.toHaveBeenCalled();
    await userEvent.type(box, "{Enter}");
    expect(onSend).toHaveBeenCalledWith("one\ntwo");
  });

  it("shows Send only once there is text, and Live talk before", async () => {
    show();
    expect(screen.queryByRole("button", { name: "Send" })).toBeNull();
    expect(screen.getByRole("button", { name: "Live talk" })).toBeTruthy();
    await userEvent.type(screen.getByLabelText("Message"), "hi");
    await userEvent.click(screen.getByRole("button", { name: "Send" }));
    expect(onSend).toHaveBeenCalledWith("hi");
  });

  it("uses the internet only when chosen", async () => {
    show();
    expect(onInternet).not.toHaveBeenCalled();
    await userEvent.click(screen.getByLabelText("Internet"));
    expect(onInternet).toHaveBeenCalledWith(true);
  });

  it("does not send while a letter is being composed", async () => {
    show();
    const box = screen.getByLabelText("Message");
    await userEvent.type(box, "আ");
    const enter = createEvent.keyDown(box, { key: "Enter" });
    Object.defineProperty(enter, "isComposing", { value: true });
    fireEvent(box, enter);
    expect(onSend).not.toHaveBeenCalled();
  });

  it("shows Stop while busy, and the model's warning", async () => {
    show(true);
    await userEvent.click(screen.getByRole("button", { name: "Stop" }));
    expect(onStop).toHaveBeenCalled();
    expect(screen.getByText("Test only.")).toBeTruthy();
  });
});

describe("guest chat limit", () => {
  const fetch = vi.fn<(url: string, init?: RequestInit) => Promise<Response>>();
  const models = [{ id: "m1", name: "Fast AI", provider: "Groq", notice: null }];

  beforeEach(() => {
    window.sessionStorage.clear();
    window.localStorage.clear();
    fetch.mockReset();
    vi.stubGlobal("fetch", fetch);
  });

  it("allows 4 free messages and then prompts to log in or sign up", async () => {
    for (let i = 1; i <= 4; i++) {
      fetch.mockResolvedValueOnce(
        new Response(
          stream(
            block(1, "started", { generation_id: `g${i}` }) +
              block(2, "delta", { text: `Reply ${i}` }) +
              block(3, "completed", { finish_reason: "complete" }),
          ),
        ),
      );
    }

    render(<ChatView conversationId={null} initial={[]} models={models} guest={{ used: 0, limit: 4 }} />);
    expect(screen.getByText("4 of 4 free messages left")).toBeTruthy();

    for (let i = 1; i <= 4; i++) {
      const box = screen.getByLabelText("Message");
      await userEvent.type(box, `Question ${i}{Enter}`);
      expect(await screen.findByText(`Reply ${i}`)).toBeTruthy();
    }

    expect(fetch).toHaveBeenCalledTimes(4);
    expect(fetch.mock.calls[0]?.[0]).toBe("/api/v1/guest/messages");
    expect(await screen.findByRole("dialog")).toBeTruthy();
    expect(screen.getByText("Sign in to keep chatting")).toBeTruthy();
    expect(screen.queryByLabelText("Message")).toBeNull();
    expect(screen.getByRole("region", { name: "Login required" })).toBeTruthy();
  });

  it("locks the composer immediately when all 4 free messages were already used", () => {
    render(<ChatView conversationId={null} initial={[]} models={models} guest={{ used: 4, limit: 4 }} />);
    expect(screen.queryByLabelText("Message")).toBeNull();
    expect(screen.getByText("You've used your 4 free messages")).toBeTruthy();
    expect(screen.getAllByRole("link", { name: /Log in/i }).length).toBeGreaterThan(0);
    expect(screen.getAllByRole("link", { name: /Sign up/i }).length).toBeGreaterThan(0);
  });
});
