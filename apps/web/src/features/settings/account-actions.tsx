"use client";

import type { Me, SessionInfo } from "@assistant/api-client";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Field } from "@/components/ui/field";
import { Form } from "@/components/ui/form";
import { ApiFailure, send } from "@/lib/browser-api";
import { text, useSubmit } from "@/lib/use-submit";

type ActionProps = {
  label: string;
  method: "POST" | "DELETE";
  path: string;
  after?: "login" | "refresh";
  look?: "quiet" | "menu";
};

export function ActionButton({ label, method, path, after = "refresh", look = "quiet" }: ActionProps) {
  const router = useRouter();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");

  async function run() {
    setBusy(true);
    setMessage("");
    try {
      await send(method, path, { loggedIn: true });
      if (after === "login") router.replace("/login");
      router.refresh();
      setMessage(after === "refresh" ? "Done" : "");
    } catch (error) {
      if (!(error instanceof ApiFailure)) throw error;
      setMessage(error.message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <span className={look === "menu" ? "flex" : "inline-flex items-center gap-2"}>
      <Button look={look} disabled={busy} onClick={run}>
        {label}
      </Button>
      <span role="status" className="text-sm text-muted">
        {message}
      </span>
    </span>
  );
}

export function NameForm({ me }: { me: Me }) {
  const router = useRouter();
  const form = useSubmit(async (data) => {
    await send("PATCH", "/me", { loggedIn: true, body: { display_name: text(data, "display_name") } });
    router.refresh();
  });
  return (
    <Form onSubmit={form.onSubmit} message={form.message}>
      <Field label="Name" name="display_name" defaultValue={me.display_name} error={form.fields.display_name} />
      <Button type="submit" disabled={form.busy}>
        Save
      </Button>
    </Form>
  );
}

export function PasswordForm() {
  const form = useSubmit((data) =>
    send("POST", "/me/password", {
      loggedIn: true,
      body: { current_password: text(data, "current"), new_password: text(data, "new") },
    }),
  );
  return (
    <Form onSubmit={form.onSubmit} message={form.message}>
      <Field label="Current password" name="current" type="password" autoComplete="current-password" />
      <Field label="New password" name="new" type="password" autoComplete="new-password" error={form.fields.new_password} />
      <Button type="submit" disabled={form.busy}>
        Change password
      </Button>
      {form.done && <p role="status">Changed. Other logins were ended.</p>}
    </Form>
  );
}

export function SessionItems({ sessions }: { sessions: SessionInfo[] }) {
  return (
    <ul className="flex flex-col gap-3">
      {sessions.map((session) => (
        <li key={session.id} className="flex items-center justify-between gap-4">
          <span className="min-w-0 truncate text-sm" title={session.user_agent ?? undefined}>{session.user_agent ?? "Unknown device"}</span>
          {session.current ? (
            <span className="text-sm text-muted">This login</span>
          ) : (
            <ActionButton label="End" method="DELETE" path={`/auth/sessions/${session.id}`} />
          )}
        </li>
      ))}
    </ul>
  );
}

export function DeleteAccountForm() {
  const router = useRouter();
  const form = useSubmit(async (data) => {
    await send("DELETE", "/me", { loggedIn: true, body: { password: text(data, "password") } });
    router.replace("/login");
    router.refresh();
  });
  return (
    <Form onSubmit={form.onSubmit} message={form.message}>
      <p className="text-muted">This cannot be undone.</p>
      <Field label="Password, to confirm" name="password" type="password" autoComplete="current-password" />
      <Button type="submit" look="danger" disabled={form.busy}>
        Delete my account
      </Button>
    </Form>
  );
}
