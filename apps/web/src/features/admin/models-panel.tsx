"use client";

import type { AdminModel, AdminProvider, OfferedList, OfferedModel, SavedKey } from "@assistant/api-client";
import { useRouter } from "next/navigation";
import { useState, type FormEvent } from "react";
import { Button } from "@/components/ui/button";
import { ApiFailure, csrfToken, request, send } from "@/lib/browser-api";
import { input, useSave } from "./admin-panel";

function Status({ provider }: { provider: AdminProvider }) {
  const shown = provider.models.filter((model) => model.shown).length;
  if (provider.ready) {
    return (
      <span className="rounded-full bg-accent/10 px-2.5 py-0.5 text-xs font-medium text-accent">
        In the chat · {shown} {shown === 1 ? "model" : "models"}
      </span>
    );
  }
  return (
    <span className="rounded-full border border-border px-2.5 py-0.5 text-xs text-muted">
      {provider.takes_key ? "Needs a key" : "Not set up on the server"}
    </span>
  );
}

function KeyForm({ provider }: { provider: AdminProvider }) {
  const router = useRouter();
  const [key, setKey] = useState("");
  const [account, setAccount] = useState(provider.account_id ?? "");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");

  async function save(apiKey: string | null) {
    setBusy(true);
    setMessage("");
    try {
      const response = await request(`/admin/providers/${provider.code}/key`, {
        method: "PUT",
        headers: { "Content-Type": "application/json", "X-CSRF-Token": await csrfToken() },
        body: JSON.stringify({ api_key: apiKey, account_id: account || null }),
      });
      const { hidden } = (await response.json()) as SavedKey;
      setKey("");
      setMessage(
        apiKey === null
          ? "Key removed"
          : hidden.length > 0
            ? `Saved. Hidden because this key cannot use them: ${hidden.join(", ")}`
            : "Saved",
      );
      router.refresh();
    } catch (error) {
      if (!(error instanceof ApiFailure)) throw error;
      setMessage(Object.values(error.fields)[0] ?? error.message);
    } finally {
      setBusy(false);
    }
  }

  function submit(event: FormEvent) {
    event.preventDefault();
    void save(key);
  }

  return (
    <form onSubmit={submit} className="flex flex-col gap-2">
      {provider.needs_account && (
        <label className="flex flex-col gap-1 text-sm">
          Account ID
          <input
            autoComplete="off"
            spellCheck={false}
            placeholder="From the right side of the Cloudflare dashboard"
            value={account}
            onChange={(e) => setAccount(e.target.value)}
            className={`${input} font-mono`}
          />
        </label>
      )}
      <label className="flex flex-col gap-1 text-sm">
        API key
        <input
          type="password"
          autoComplete="off"
          spellCheck={false}
          placeholder={provider.key_hint ? `Saved: ${provider.key_hint}. Paste a new one to change it.` : "Paste the key"}
          value={key}
          onChange={(e) => setKey(e.target.value)}
          className={`${input} font-mono`}
        />
      </label>
      <div className="flex flex-wrap items-center gap-2">
        <Button type="submit" disabled={busy || !key.trim()}>
          {busy ? "Checking the key…" : "Save key"}
        </Button>
        {provider.key_hint && (
          <Button look="danger" disabled={busy} onClick={() => void save(null)}>
            Remove key
          </Button>
        )}
        {provider.key_page && (
          <a href={provider.key_page} target="_blank" rel="noreferrer" className="text-sm text-accent underline">
            Get a key
          </a>
        )}
        <span role="status" className="text-sm text-muted">
          {message}
        </span>
      </div>
    </form>
  );
}

function ModelRow({ model }: { model: AdminModel }) {
  const router = useRouter();
  const [shown, setShown] = useState(model.shown);
  const [problem, setProblem] = useState("");

  async function toggle(on: boolean) {
    setShown(on);
    setProblem("");
    try {
      await send("PATCH", `/admin/models/${model.id}`, { body: { shown: on }, loggedIn: true });
      router.refresh();
    } catch (error) {
      if (!(error instanceof ApiFailure)) throw error;
      setShown(!on);
      setProblem(error.message);
    }
  }

  return (
    <li className="flex items-center justify-between gap-3 py-2">
      <div className="min-w-0">
        <p className="truncate font-medium">{model.name}</p>
        <p className="truncate font-mono text-xs text-muted">{model.remote_id}</p>
        {problem && <p className="text-xs text-danger">{problem}</p>}
      </div>
      <label className="flex shrink-0 cursor-pointer items-center gap-2 text-sm">
        <input type="checkbox" checked={shown} onChange={(e) => void toggle(e.target.checked)} />
        Show in chat
      </label>
    </li>
  );
}

/** The company's own list, to add a model from. */
function Offered({ provider }: { provider: AdminProvider }) {
  const [items, setItems] = useState<OfferedModel[] | null>(null);
  const [filter, setFilter] = useState("");
  const [loading, setLoading] = useState(false);
  const [problem, setProblem] = useState("");
  const { busy, message, save } = useSave();

  async function load() {
    setLoading(true);
    setProblem("");
    try {
      const response = await request(`/admin/providers/${provider.code}/offered`, { cache: "no-store" });
      setItems(((await response.json()) as OfferedList).items);
    } catch (error) {
      if (!(error instanceof ApiFailure)) throw error;
      setProblem(Object.values(error.fields)[0] ?? error.message);
    } finally {
      setLoading(false);
    }
  }

  async function add(model: OfferedModel) {
    if (await save("POST", `/admin/providers/${provider.code}/models`, { remote_id: model.id, name: model.name })) {
      setItems((old) => old?.map((item) => (item.id === model.id ? { ...item, added: true } : item)) ?? null);
    }
  }

  if (!items) {
    return (
      <div className="flex flex-wrap items-center gap-2">
        <Button look="quiet" disabled={loading} onClick={() => void load()}>
          {loading ? "Loading…" : `See all ${provider.name} models`}
        </Button>
        {problem && <span className="text-sm text-danger">{problem}</span>}
      </div>
    );
  }
  const needle = filter.trim().toLowerCase();
  const shown = items.filter((item) => `${item.id} ${item.name}`.toLowerCase().includes(needle));
  return (
    <div className="flex flex-col gap-2">
      <input
        aria-label="Find a model"
        placeholder={`Find among ${items.length} models`}
        value={filter}
        onChange={(e) => setFilter(e.target.value)}
        className={input}
      />
      <ul className="max-h-72 divide-y divide-border overflow-y-auto rounded-control border border-border px-3">
        {shown.map((item) => (
          <li key={item.id} className="flex items-center justify-between gap-3 py-2">
            <div className="min-w-0">
              <p className="truncate text-sm">{item.name}</p>
              <p className="truncate font-mono text-xs text-muted">{item.id}</p>
            </div>
            {item.added ? (
              <span className="shrink-0 text-xs text-muted">Added</span>
            ) : (
              <Button look="quiet" disabled={busy} onClick={() => void add(item)}>
                Add
              </Button>
            )}
          </li>
        ))}
        {shown.length === 0 && <li className="py-2 text-sm text-muted">No model matches.</li>}
      </ul>
      <span role="status" className="text-sm text-muted">
        {message}
      </span>
    </div>
  );
}

/** For a model the company's list does not show, or before a key is saved. */
function AddByHand({ provider }: { provider: AdminProvider }) {
  const [id, setId] = useState("");
  const [name, setName] = useState("");
  const { busy, message, save } = useSave();

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (await save("POST", `/admin/providers/${provider.code}/models`, { remote_id: id, name: name || id })) {
      setId("");
      setName("");
    }
  }

  return (
    <form onSubmit={submit} className="flex flex-col gap-2">
      <div className="grid gap-2 sm:grid-cols-[1fr_1fr_auto]">
        <input
          aria-label="Model ID"
          placeholder="Model ID, such as gpt-5"
          spellCheck={false}
          value={id}
          onChange={(e) => setId(e.target.value)}
          className={`${input} font-mono`}
        />
        <input
          aria-label="Name in the chat"
          placeholder="Name in the chat"
          value={name}
          onChange={(e) => setName(e.target.value)}
          className={input}
        />
        <Button type="submit" look="quiet" disabled={busy || !id.trim()}>
          Add
        </Button>
      </div>
      <span role="status" className="text-sm text-muted">
        {message}
      </span>
    </form>
  );
}

function ProviderCard({ provider }: { provider: AdminProvider }) {
  return (
    <li className="flex flex-col gap-4 rounded-control border border-border p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="text-lg font-semibold">{provider.name}</h3>
        <Status provider={provider} />
      </div>
      {provider.takes_key ? (
        <KeyForm provider={provider} />
      ) : (
        <p className="text-sm text-muted">Runs on this server; set up in the server&apos;s settings, not with a key.</p>
      )}
      <div className="flex flex-col gap-1 border-t border-border pt-3">
        <h4 className="text-sm font-medium">Models</h4>
        {provider.models.length === 0 ? (
          <p className="text-sm text-muted">None yet.</p>
        ) : (
          <ul className="divide-y divide-border">
            {provider.models.map((model) => (
              <ModelRow key={model.id} model={model} />
            ))}
          </ul>
        )}
      </div>
      {provider.takes_key && (
        <details className="flex flex-col gap-3 border-t border-border pt-3">
          <summary className="cursor-pointer text-sm font-medium">Add a model</summary>
          <div className="mt-3 flex flex-col gap-3">
            {provider.key_hint && <Offered provider={provider} />}
            <AddByHand provider={provider} />
          </div>
        </details>
      )}
    </li>
  );
}

export function ProviderList({ providers }: { providers: AdminProvider[] }) {
  return (
    <div className="flex flex-col gap-4">
      <p className="text-sm text-muted">
        Save a company&apos;s API key and its shown models appear in everyone&apos;s model list in the chat. The key is
        checked with the company first and is never shown again. You pay the company for what people use; the question
        and token limits still apply to each person.
      </p>
      <ul className="flex flex-col gap-4">
        {providers.map((provider) => (
          <ProviderCard key={provider.code} provider={provider} />
        ))}
      </ul>
    </div>
  );
}
