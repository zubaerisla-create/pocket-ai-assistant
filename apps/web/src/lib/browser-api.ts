import type { CsrfToken, ErrorBody } from "@assistant/api-client";

export class ApiFailure extends Error {
  constructor(
    readonly code: string,
    message: string,
    readonly fields: Record<string, string> = {},
  ) {
    super(message);
  }
}

type Method = "POST" | "PUT" | "PATCH" | "DELETE";
type Options = { body?: unknown; loggedIn?: boolean };

/** Sends a change to the API. `loggedIn` adds the CSRF token. */
export async function post<T>(path: string, body: unknown = {}): Promise<T> {
  const response = await request(path, {
    method: "POST",
    headers: { "Content-Type": "application/json", "X-CSRF-Token": await csrfToken() },
    body: JSON.stringify(body),
  });
  return (await response.json()) as T;
}

export async function send(method: Method, path: string, options: Options = {}): Promise<void> {
  const headers: Record<string, string> = { "Content-Type": "application/json" };
  if (options.loggedIn) headers["X-CSRF-Token"] = await csrfToken();
  await request(path, { method, headers, body: JSON.stringify(options.body ?? {}) });
}

export async function csrfToken(): Promise<string> {
  const response = await request("/auth/csrf", { cache: "no-store" });
  return ((await response.json()) as CsrfToken).csrf_token;
}

export async function request(path: string, init: RequestInit): Promise<Response> {
  let response: Response;
  try {
    response = await fetch(`/api/v1${path}`, init);
  } catch {
    throw new ApiFailure("offline", "Cannot reach the server. Check your connection.");
  }
  if (!response.ok) throw await toFailure(response);
  return response;
}

async function toFailure(response: Response): Promise<ApiFailure> {
  try {
    const { error } = (await response.json()) as ErrorBody;
    return new ApiFailure(error.code, error.message, error.fields);
  } catch {
    // The proxy can answer without our JSON format.
    return new ApiFailure("unknown", "Something went wrong. Please try again.");
  }
}
