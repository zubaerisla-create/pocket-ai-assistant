import "server-only";

import type { Health } from "@assistant/api-client";

const CHECK_TIMEOUT_MS = 3000;

function apiUrl(path: string): URL {
  return new URL(path, process.env.API_INTERNAL_URL || "http://127.0.0.1:8000");
}

export async function isApiReady(): Promise<boolean> {
  try {
    const response = await fetch(apiUrl("/health/ready"), {
      cache: "no-store",
      signal: AbortSignal.timeout(CHECK_TIMEOUT_MS),
    });
    if (!response.ok) return false;
    const body = (await response.json()) as Health;
    return body.status === "ok";
  } catch {
    return false;
  }
}
