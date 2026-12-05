"use client";

import Link from "next/link";
import { Button } from "@/components/ui/button";
import { Field } from "@/components/ui/field";
import { Form } from "@/components/ui/form";
import { send } from "@/lib/browser-api";
import { text, useSubmit } from "@/lib/use-submit";

/** The token follows '#', which browsers never send to servers. */
function tokenFromLink(): string {
  return window.location.hash.slice(1);
}

function LoginLink({ children }: { children: string }) {
  return (
    <p role="status">
      {children}{" "}
      <Link className="text-accent underline" href="/login">
        Log in
      </Link>
    </p>
  );
}

export function ForgotPasswordForm() {
  const form = useSubmit((data) =>
    send("POST", "/auth/forgot-password", { body: { email: text(data, "email") } }),
  );
  if (form.done) return <LoginLink>If that account exists, we sent a link.</LoginLink>;
  return (
    <Form onSubmit={form.onSubmit} message={form.message}>
      <Field label="Email" name="email" type="email" autoComplete="username" error={form.fields.email} />
      <Button type="submit" disabled={form.busy}>
        Send link
      </Button>
    </Form>
  );
}

export function ResetPasswordForm() {
  const form = useSubmit((data) =>
    send("POST", "/auth/reset-password", {
      body: { token: tokenFromLink(), password: text(data, "password") },
    }),
  );
  if (form.done) return <LoginLink>Your password is changed.</LoginLink>;
  return (
    <Form onSubmit={form.onSubmit} message={form.message}>
      <Field
        label="New password"
        name="password"
        type="password"
        autoComplete="new-password"
        hint="At least 10 characters"
        error={form.fields.password}
      />
      <Button type="submit" disabled={form.busy}>
        Save password
      </Button>
    </Form>
  );
}

/** Needs a click, because email scanners open links by themselves. */
export function VerifyEmailForm() {
  const form = useSubmit(() =>
    send("POST", "/auth/verify-email", { body: { token: tokenFromLink() } }),
  );
  if (form.done) return <LoginLink>Your email is confirmed.</LoginLink>;
  return (
    <Form onSubmit={form.onSubmit} message={form.message}>
      <Button type="submit" disabled={form.busy}>
        Confirm email
      </Button>
    </Form>
  );
}
