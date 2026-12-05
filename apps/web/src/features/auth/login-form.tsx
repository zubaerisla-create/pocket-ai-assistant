"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { Button } from "@/components/ui/button";
import { Field } from "@/components/ui/field";
import { Form } from "@/components/ui/form";
import { send } from "@/lib/browser-api";
import { text, useSubmit } from "@/lib/use-submit";

/** `next` is where to go after logging in. The admin page hides the other links. */
export function LoginForm({ next = "/", links = true }: { next?: string; links?: boolean }) {
  const router = useRouter();
  const form = useSubmit(async (data) => {
    await send("POST", "/auth/login", {
      body: { email: text(data, "email"), password: text(data, "password") },
    });
    router.replace(next);
    router.refresh();
  });

  return (
    <Form onSubmit={form.onSubmit} message={form.message}>
      <Field label="Email" name="email" type="email" autoComplete="username" />
      <Field label="Password" name="password" type="password" autoComplete="current-password" />
      <Button type="submit" disabled={form.busy}>
        Log in
      </Button>
      {links && (
        <p className="flex justify-between text-sm">
          <Link className="text-accent underline" href="/register">
            Create account
          </Link>
          <Link className="text-accent underline" href="/forgot-password">
            Forgot password?
          </Link>
        </p>
      )}
    </Form>
  );
}
