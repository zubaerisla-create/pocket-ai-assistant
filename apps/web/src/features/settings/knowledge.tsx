"use client";

import type { DocumentInfo, Memory } from "@assistant/api-client";
import { useRouter } from "next/navigation";
import { useState, type FormEvent } from "react";
import { Button } from "@/components/ui/button";
import { ApiFailure, post } from "@/lib/browser-api";
import { ActionButton } from "./account-actions";

const MAX_MEMORY_CHARS = 500;
const MAX_DOCUMENT_CHARS = 60_000;
const TEXT_FILES = ".txt,.md,.markdown,.csv,.json,.html,.htm,text/plain,text/markdown,text/csv";

export function MemorySection({ memories }: { memories: Memory[] }) {
  const router = useRouter();
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");

  async function add(event: FormEvent) {
    event.preventDefault();
    if (!text.trim()) return;
    setBusy(true);
    setMessage("");
    try {
      await post("/memories", { text });
      setText("");
      router.refresh();
    } catch (error) {
      if (!(error instanceof ApiFailure)) throw error;
      setMessage(error.message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="flex flex-col gap-3">
      <p className="text-sm text-muted">
        The assistant checks these before it answers. You can also say “Remember that…” or “… মনে রাখো” in a chat.
      </p>
      <form onSubmit={add} className="flex gap-2">
        <input
          aria-label="Something to remember"
          placeholder="I live in Dhaka"
          maxLength={MAX_MEMORY_CHARS}
          value={text}
          onChange={(event) => setText(event.target.value)}
          className="min-w-0 flex-1 rounded-control border border-border bg-surface px-3 py-2"
        />
        <Button type="submit" disabled={busy || !text.trim()}>
          Add
        </Button>
      </form>
      {message && (
        <p role="alert" className="text-sm text-danger">
          {message}
        </p>
      )}
      {memories.length === 0 ? (
        <p className="text-sm text-muted">Nothing saved yet.</p>
      ) : (
        <ul className="flex flex-col divide-y divide-border">
          {memories.map((memory) => (
            <li key={memory.id} className="flex items-center justify-between gap-3 py-2">
              <span className="min-w-0 break-words">{memory.text}</span>
              <ActionButton label="Remove" method="DELETE" path={`/memories/${memory.id}`} />
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

export function DocumentSection({ documents }: { documents: DocumentInfo[] }) {
  const router = useRouter();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");

  async function upload(file: File) {
    setMessage("");
    const text = await file.text();
    if (text.length > MAX_DOCUMENT_CHARS) {
      setMessage(`This file is too long. Use one with at most ${MAX_DOCUMENT_CHARS.toLocaleString()} letters.`);
      return;
    }
    setBusy(true);
    try {
      await post("/documents", { title: file.name.slice(0, 200), text });
      router.refresh();
    } catch (error) {
      if (!(error instanceof ApiFailure)) throw error;
      setMessage(error.message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="flex flex-col gap-3">
      <p className="text-sm text-muted">
        Text files the assistant can answer from, such as notes or a CV. Only you can see them.
      </p>
      <label className="inline-flex w-fit cursor-pointer items-center rounded-control border border-border bg-surface px-4 py-2 font-medium has-[:disabled]:opacity-45">
        {busy ? "Uploading…" : "Add a text file"}
        <input
          type="file"
          accept={TEXT_FILES}
          disabled={busy}
          className="sr-only"
          onChange={(event) => {
            const file = event.target.files?.[0];
            event.target.value = "";
            if (file) void upload(file);
          }}
        />
      </label>
      {message && (
        <p role="alert" className="text-sm text-danger">
          {message}
        </p>
      )}
      {documents.length > 0 && (
        <ul className="flex flex-col divide-y divide-border">
          {documents.map((document) => (
            <li key={document.id} className="flex items-center justify-between gap-3 py-2">
              <span className="min-w-0 break-words">
                {document.title}
                <span className="text-sm text-muted"> · {document.chars.toLocaleString()} letters</span>
              </span>
              <ActionButton label="Remove" method="DELETE" path={`/documents/${document.id}`} />
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
