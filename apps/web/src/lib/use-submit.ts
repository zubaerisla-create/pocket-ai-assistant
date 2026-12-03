"use client";

import { useState, type FormEvent } from "react";
import { ApiFailure } from "./browser-api";

/** Form state: busy, done, and errors from the API. */
export function useSubmit(action: (form: FormData) => Promise<void>) {
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState(false);
  const [failure, setFailure] = useState<ApiFailure | null>(null);

  async function onSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) return;
    const form = new FormData(event.currentTarget);
    setBusy(true);
    setDone(false);
    setFailure(null);
    try {
      await action(form);
      setDone(true);
    } catch (error) {
      if (!(error instanceof ApiFailure)) throw error;
      setFailure(error);
    } finally {
      setBusy(false);
    }
  }

  return { onSubmit, busy, done, message: failure?.message, fields: failure?.fields ?? {} };
}

export function text(form: FormData, name: string): string {
  const value = form.get(name);
  return typeof value === "string" ? value : "";
}
