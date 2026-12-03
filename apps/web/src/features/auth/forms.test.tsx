import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { LoginForm } from "./login-form";
import { ResetPasswordForm } from "./link-forms";
import { RegisterForm } from "./register-form";

const replace = vi.fn();
vi.mock("next/navigation", () => ({ useRouter: () => ({ replace, refresh: vi.fn() }) }));

const reply = vi.fn<(url: string, init: RequestInit) => Promise<Response>>();
beforeEach(() => vi.stubGlobal("fetch", reply));
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  vi.unstubAllGlobals();
});

const failed = (status: number, message: string, fields = {}) =>
  Response.json({ error: { code: "x", message, fields, request_id: "1" } }, { status });

it("logs in and goes home", async () => {
  reply.mockResolvedValue(new Response(null, { status: 204 }));
  render(<LoginForm />);
  await userEvent.type(screen.getByLabelText("Email"), "a@b.co");
  await userEvent.type(screen.getByLabelText("Password"), "secret");
  await userEvent.click(screen.getByRole("button", { name: "Log in" }));
  expect(JSON.parse(String(reply.mock.calls[0]?.[1].body))).toEqual({ email: "a@b.co", password: "secret" });
  expect(replace).toHaveBeenCalledWith("/");
});

it("shows a login error and stays", async () => {
  reply.mockResolvedValue(failed(401, "The email or password is wrong."));
  render(<LoginForm />);
  await userEvent.click(screen.getByRole("button", { name: "Log in" }));
  expect((await screen.findByRole("alert")).textContent).toContain("wrong");
  expect(replace).not.toHaveBeenCalled();
});

it("marks bad sign-up fields for screen readers", async () => {
  reply.mockResolvedValue(failed(422, "Please fix", { email: "Enter a valid email address." }));
  render(<RegisterForm />);
  await userEvent.click(screen.getByRole("button", { name: "Create account" }));
  const email = await screen.findByLabelText("Email");
  expect(email.getAttribute("aria-invalid")).toBe("true");
  expect(screen.getByText("Enter a valid email address.")).toBeTruthy();
});

it("sends the token from the link", async () => {
  window.location.hash = "#tok123";
  reply.mockResolvedValue(new Response(null, { status: 204 }));
  render(<ResetPasswordForm />);
  await userEvent.type(screen.getByLabelText("New password"), "a new password");
  await userEvent.click(screen.getByRole("button", { name: "Save password" }));
  expect(await screen.findByText(/password is changed/)).toBeTruthy();
  expect(JSON.parse(String(reply.mock.calls[0]?.[1].body)).token).toBe("tok123");
});
