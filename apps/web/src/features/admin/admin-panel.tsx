"use client";

import type { AdminUser, LearnedAnswer, PlanLimits } from "@assistant/api-client";
import { useRouter } from "next/navigation";
import { useState, type FormEvent } from "react";
import { Button } from "@/components/ui/button";
import { ActionButton } from "@/features/settings/account-actions";
import { Meter } from "@/features/settings/usage";
import { ApiFailure, send } from "@/lib/browser-api";

const input = "w-full min-w-0 rounded-control border border-border bg-surface px-3 py-2";

/** Empty text means no number. */
function toNumber(text: string): number | null {
  const trimmed = text.replaceAll(",", "").trim();
  return trimmed === "" ? null : Number(trimmed);
}

function useSave() {
  const router = useRouter();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");

  async function save(method: "PATCH" | "PUT", path: string, body: unknown) {
    setBusy(true);
    setMessage("");
    try {
      await send(method, path, { body, loggedIn: true });
      setMessage("Saved");
      router.refresh();
    } catch (error) {
      if (!(error instanceof ApiFailure)) throw error;
      setMessage(Object.values(error.fields)[0] ?? error.message);
    } finally {
      setBusy(false);
    }
  }

  return { busy, message, save };
}

export function PlanForm({ plan }: { plan: PlanLimits }) {
  const [requests, setRequests] = useState(String(plan.daily_request_limit));
  const [tokens, setTokens] = useState(String(plan.daily_token_limit));
  const { busy, message, save } = useSave();

  function submit(event: FormEvent) {
    event.preventDefault();
    void save("PUT", "/admin/plan", {
      daily_request_limit: toNumber(requests) ?? 0,
      daily_token_limit: toNumber(tokens) ?? 0,
    });
  }

  return (
    <form onSubmit={submit} className="flex flex-col gap-3">
      <p className="text-sm text-muted">For everyone without their own limits. Days start at midnight UTC.</p>
      <div className="grid gap-3 sm:grid-cols-2">
        <label className="flex flex-col gap-1 text-sm">
          Questions a day
          <input inputMode="numeric" value={requests} onChange={(e) => setRequests(e.target.value)} className={input} />
        </label>
        <label className="flex flex-col gap-1 text-sm">
          Tokens a day
          <input inputMode="numeric" value={tokens} onChange={(e) => setTokens(e.target.value)} className={input} />
        </label>
      </div>
      <div className="flex items-center gap-3">
        <Button type="submit" disabled={busy}>
          Save
        </Button>
        <span role="status" className="text-sm text-muted">
          {message}
        </span>
      </div>
    </form>
  );
}

function UserCard({ user, isMe }: { user: AdminUser; isMe: boolean }) {
  const [requests, setRequests] = useState(user.custom_request_limit?.toString() ?? "");
  const [tokens, setTokens] = useState(user.custom_token_limit?.toString() ?? "");
  const [role, setRole] = useState(user.role);
  const [disabled, setDisabled] = useState(user.disabled);
  const { busy, message, save } = useSave();

  function submit(event: FormEvent) {
    event.preventDefault();
    void save("PATCH", `/admin/users/${user.id}`, {
      role,
      disabled,
      custom_request_limit: toNumber(requests),
      custom_token_limit: toNumber(tokens),
    });
  }

  /** Adds to what applies now, so one click gives more for today. */
  function raise(more: { requests?: number; tokens?: number }) {
    if (more.requests) setRequests(String(user.request_limit + more.requests));
    if (more.tokens) setTokens(String(user.token_limit + more.tokens));
  }

  return (
    <li className="flex flex-col gap-3 rounded-control border border-border p-4">
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <div className="min-w-0">
          <p className="font-medium break-words">
            {user.display_name}
            {isMe && <span className="text-sm text-muted"> (you)</span>}
          </p>
          <p className="text-sm break-all text-muted">{user.email}</p>
        </div>
        <p className="text-sm text-muted">
          {user.role === "admin" ? "Admin · " : ""}
          {user.disabled ? "Turned off · " : ""}
          {user.last_active_at ? `last chat ${new Date(user.last_active_at).toLocaleDateString()}` : "no chats yet"}
        </p>
      </div>
      <div className="grid gap-3 sm:grid-cols-2">
        <Meter label="Questions today" used={user.requests_today} limit={user.request_limit} />
        <Meter label="Tokens today" used={user.tokens_today} limit={user.token_limit} />
      </div>
      <p className="text-sm text-muted">{user.tokens_this_month.toLocaleString()} tokens this month.</p>
      <form onSubmit={submit} className="flex flex-col gap-3 border-t border-border pt-3">
        <div className="grid gap-3 sm:grid-cols-2">
          <label className="flex flex-col gap-1 text-sm">
            Own question limit (empty: default)
            <input
              inputMode="numeric"
              placeholder={String(user.request_limit)}
              value={requests}
              onChange={(e) => setRequests(e.target.value)}
              className={input}
            />
          </label>
          <label className="flex flex-col gap-1 text-sm">
            Own token limit (empty: default)
            <input
              inputMode="numeric"
              placeholder={String(user.token_limit)}
              value={tokens}
              onChange={(e) => setTokens(e.target.value)}
              className={input}
            />
          </label>
        </div>
        <div className="flex flex-wrap gap-2">
          <Button look="quiet" onClick={() => raise({ requests: 50 })}>
            +50 questions
          </Button>
          <Button look="quiet" onClick={() => raise({ tokens: 100_000 })}>
            +100,000 tokens
          </Button>
        </div>
        <div className="flex flex-wrap items-center gap-4 text-sm">
          <label className="flex items-center gap-2">
            Role
            <select
              value={role}
              disabled={isMe}
              onChange={(e) => setRole(e.target.value)}
              className="rounded-control border border-border bg-surface px-2 py-1.5"
            >
              <option value="user">User</option>
              <option value="admin">Admin</option>
            </select>
          </label>
          <label className="flex items-center gap-2">
            <input type="checkbox" checked={disabled} disabled={isMe} onChange={(e) => setDisabled(e.target.checked)} />
            Turned off (cannot log in)
          </label>
        </div>
        <div className="flex items-center gap-3">
          <Button type="submit" disabled={busy}>
            Save
          </Button>
          <span role="status" className="text-sm text-muted">
            {message}
          </span>
        </div>
      </form>
    </li>
  );
}

export function UserList({ users, myId }: { users: AdminUser[]; myId: string }) {
  const [filter, setFilter] = useState("");
  const shown = users.filter((user) =>
    `${user.email} ${user.display_name}`.toLowerCase().includes(filter.trim().toLowerCase()),
  );
  return (
    <div className="flex flex-col gap-3">
      <input
        aria-label="Find a person"
        placeholder="Find by name or email"
        value={filter}
        onChange={(e) => setFilter(e.target.value)}
        className={input}
      />
      <ul className="flex flex-col gap-3">
        {shown.map((user) => (
          <UserCard key={user.id} user={user} isMe={user.id === myId} />
        ))}
      </ul>
    </div>
  );
}

export function LearnedList({ items }: { items: LearnedAnswer[] }) {
  if (items.length === 0) {
    return (
      <p className="text-sm text-muted">
        Nothing yet. Answers researched on the internet that pass the checks are kept here and reused.
      </p>
    );
  }
  return (
    <div className="flex flex-col gap-3">
      <p className="text-sm text-muted">
        Answers kept for everyone. The same question gets the kept answer at once; similar ones use it as evidence. A
        thumbs down stops reuse. Answers that used someone&apos;s memory or files are never kept.
      </p>
      <ul className="flex flex-col divide-y divide-border">
        {items.map((item) => (
          <li key={item.id} className="flex flex-col gap-1 py-3">
            <div className="flex items-start justify-between gap-3">
              <p className="min-w-0 font-medium break-words">{item.question}</p>
              <ActionButton label="Remove" method="DELETE" path={`/admin/learned/${item.id}`} />
            </div>
            <p className="line-clamp-3 text-sm break-words text-muted">{item.answer}</p>
            <p className="text-xs text-muted">
              {new Date(item.created_at).toLocaleString()} · {item.language} · used {item.uses} times · 👍 {item.good} ·
              👎 {item.bad} · {item.sources.length} sources
            </p>
          </li>
        ))}
      </ul>
    </div>
  );
}
