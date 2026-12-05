"use client";

import Link from "next/link";
import { Button } from "@/components/ui/button";
import { Field } from "@/components/ui/field";
import { Form } from "@/components/ui/form";
import { send } from "@/lib/browser-api";
import { text, useSubmit } from "@/lib/use-submit";

export function RegisterForm() {
  const form = useSubmit((data) =>
    send("POST", "/auth/register", {
      body: {
        email: text(data, "email"),
        password: text(data, "password"),
        display_name: text(data, "display_name"),
        country: text(data, "country"),
        is_adult: data.get("is_adult") === "on",
      },
    }),
  );
  if (form.done)
    return (
      <p role="status">
        Check your email for a link, then{" "}
        <Link className="text-accent underline" href="/login">
          log in
        </Link>
        .
      </p>
    );

  return (
    <Form onSubmit={form.onSubmit} message={form.message}>
      <Field label="Name" name="display_name" autoComplete="name" error={form.fields.display_name} />
      <Field label="Email" name="email" type="email" autoComplete="username" error={form.fields.email} />
      <Field
        label="Password"
        name="password"
        type="password"
        autoComplete="new-password"
        hint="At least 10 characters"
        error={form.fields.password}
      />
      <label className="flex flex-col gap-1 text-sm font-medium">
        Country
        <select name="country" className="rounded-control border border-border bg-surface px-3 py-2">
          <option value="BD">Bangladesh</option>
          <option value="XX">Somewhere else</option>
        </select>
        {form.fields.country && <span className="text-danger">{form.fields.country}</span>}
      </label>
      <label className="flex items-center gap-2 text-sm">
        <input type="checkbox" name="is_adult" /> I am 18 or older
      </label>
      {form.fields.is_adult && <p className="text-sm text-danger">{form.fields.is_adult}</p>}
      <Button type="submit" disabled={form.busy}>
        Create account
      </Button>
      <p className="text-sm">
        Have an account?{" "}
        <Link className="text-accent underline" href="/login">
          Log in
        </Link>
      </p>
    </Form>
  );
}
