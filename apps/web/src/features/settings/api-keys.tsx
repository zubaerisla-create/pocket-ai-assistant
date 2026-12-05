"use client";

import type { ApiKeyInfo, NewApiKey } from "@assistant/api-client";
import { useRouter } from "next/navigation";
import { useState, useSyncExternalStore, type FormEvent } from "react";
import { Button } from "@/components/ui/button";
import { ApiFailure, post } from "@/lib/browser-api";
import { ActionButton } from "./account-actions";

/** The page address never changes while the page is open. */
const noChange = () => () => undefined;

function example(origin: string, key: string): string {
  return `curl ${origin}/api/v1/openai/chat/completions \\
  -H "Authorization: Bearer ${key}" \\
  -H "Content-Type: application/json" \\
  -d '{"model": "pocket", "messages": [{"role": "user", "content": "Hello!"}]}'`;
}

export function ApiKeySection({ keys }: { keys: ApiKeyInfo[] }) {
  const router = useRouter();
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [made, setMade] = useState<NewApiKey | null>(null);
  const [copied, setCopied] = useState(false);
  const origin = useSyncExternalStore(
    noChange,
    () => window.location.origin,
    () => "https://your-site",
  );

  async function create(event: FormEvent) {
    event.preventDefault();
    if (!name.trim()) return;
    setBusy(true);
    setMessage("");
    try {
      setMade(await post<NewApiKey>("/keys", { name }));
      setCopied(false);
      setName("");
      router.refresh();
    } catch (error) {
      if (!(error instanceof ApiFailure)) throw error;
      setMessage(error.code === "too_large" ? "You can have at most 10 keys. Remove one first." : error.message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="flex flex-col gap-3">
      <p className="text-sm text-muted">
        Use the assistant from your own apps, bots or scripts. It works with any tool made for OpenAI: set the base
        address to <code className="rounded bg-hover px-1 break-all">{origin}/api/v1/openai</code>, the model to{" "}
        <code className="rounded bg-hover px-1">pocket</code> and the API key to a key from here. Answers count toward
        your daily limits. Anyone with a key can use your account, so keep keys secret.
      </p>
      <form onSubmit={create} className="flex gap-2">
        <input
          aria-label="Key name"
          placeholder="Name, such as My bot"
          maxLength={80}
          value={name}
          onChange={(event) => setName(event.target.value)}
          className="min-w-0 flex-1 rounded-control border border-border bg-surface px-3 py-2"
        />
        <Button type="submit" disabled={busy || !name.trim()}>
          Make a key
        </Button>
      </form>
      {message && (
        <p role="alert" className="text-sm text-danger">
          {message}
        </p>
      )}
      {made && (
        <div role="status" className="flex flex-col gap-2 rounded-control border border-border p-3">
          <p className="text-sm font-medium">Copy your key now. It will not be shown again.</p>
          <div className="flex flex-wrap gap-2">
            <code className="min-w-0 flex-1 overflow-x-auto rounded bg-hover px-2 py-1.5 text-sm whitespace-nowrap">
              {made.key}
            </code>
            <Button
              look="quiet"
              onClick={() =>
                navigator.clipboard.writeText(made.key).then(
                  () => setCopied(true),
                  () => setCopied(false),
                )
              }
            >
              {copied ? "Copied" : "Copy"}
            </Button>
          </div>
          <p className="text-sm text-muted">Try it:</p>
          <pre className="overflow-x-auto rounded bg-hover p-2 text-xs">{example(origin, made.key)}</pre>
          <p className="text-sm text-muted">
            Add <code className="rounded bg-hover px-1">&quot;stream&quot;: true</code> to get the answer word by
            word, and <code className="rounded bg-hover px-1">&quot;web_search&quot;: true</code> to always search
            the internet.
          </p>
        </div>
      )}
      {keys.length === 0 ? (
        <p className="text-sm text-muted">No keys yet.</p>
      ) : (
        <ul className="flex flex-col divide-y divide-border">
          {keys.map((key) => (
            <li key={key.id} className="flex flex-wrap items-center justify-between gap-3 py-2">
              <span className="min-w-0 break-words">
                {key.name}
                <span className="text-sm text-muted">
                  {" "}
                  · {key.prefix}… ·{" "}
                  {key.last_used_at ? `used ${new Date(key.last_used_at).toLocaleDateString()}` : "never used"}
                </span>
              </span>
              <ActionButton label="Remove" method="DELETE" path={`/keys/${key.id}`} />
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
