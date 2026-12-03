import "server-only";

import type { Me, SessionInfo, SessionList } from "@assistant/api-client";
import { cookies } from "next/headers";
import { cache } from "react";

const TIMEOUT_MS = 10_000;

function apiUrl(path: string): URL {
  return new URL(path, process.env.API_INTERNAL_URL || "http://127.0.0.1:8000");
}

/** Reads from the API as the current person. Null means not logged in. */
async function read<T>(path: string): Promise<T | null> {
  const response = await fetch(apiUrl(`/api/v1${path}`), {
    cache: "no-store",
    headers: { cookie: (await cookies()).toString() },
    signal: AbortSignal.timeout(TIMEOUT_MS),
  });
  if (response.status === 401) return null;
  if (!response.ok) throw new Error(`API answered ${response.status}`);
  return (await response.json()) as T;
}

/** Runs once per page load, even if several parts of the page ask. */
export const getMe = cache(() => read<Me>("/me"));

export async function getSessions(): Promise<SessionInfo[]> {
  return (await read<SessionList>("/auth/sessions"))?.items ?? [];
}
