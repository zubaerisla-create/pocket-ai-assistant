import "server-only";

import type {
  AdminProvider,
  AdminProviderList,
  AdminUser,
  AdminUserList,
  ApiKeyInfo,
  ApiKeyList,
  LearnedAnswer,
  LearnedList,
  MyUsage,
  Overview,
  PlanLimits,
  Conversation,
  ConversationList,
  DocumentInfo,
  DocumentList,
  GuestStatus,
  Me,
  Memory,
  MemoryList,
  MessageList,
  MessageView,
  ModelInfo,
  ModelList,
  SessionInfo,
  SessionList,
  SiteSettings,
} from "@assistant/api-client";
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
  // 400 and 404 mean a wrong address, such as a mistyped chat link.
  if ([400, 401, 404].includes(response.status)) return null;
  if (!response.ok) throw new Error(`API answered ${response.status}`);
  return (await response.json()) as T;
}

/** Runs once per page load, even if several parts of the page ask. */
export const getMe = cache(() => read<Me>("/me"));

export async function getSessions(): Promise<SessionInfo[]> {
  return (await read<SessionList>("/auth/sessions"))?.items ?? [];
}

export async function getModels(): Promise<ModelInfo[]> {
  return (await read<ModelList>("/models"))?.items ?? [];
}

export async function getGuestStatus(): Promise<GuestStatus> {
  return (await read<GuestStatus>("/guest/status")) ?? { used: 0, limit: 4 };
}

export async function getConversations(): Promise<Conversation[]> {
  return (await read<ConversationList>("/conversations?limit=100"))?.items ?? [];
}

/** Null means it does not exist, or belongs to someone else. */
export async function getMessages(id: string): Promise<MessageView[] | null> {
  return (await read<MessageList>(`/conversations/${encodeURIComponent(id)}/messages`))?.items ?? null;
}

export async function getMemories(): Promise<Memory[]> {
  return (await read<MemoryList>("/memories"))?.items ?? [];
}

export async function getDocuments(): Promise<DocumentInfo[]> {
  return (await read<DocumentList>("/documents"))?.items ?? [];
}

export function getUsage(): Promise<MyUsage | null> {
  return read<MyUsage>("/me/usage");
}

export async function getKeys(): Promise<ApiKeyInfo[]> {
  return (await read<ApiKeyList>("/keys"))?.items ?? [];
}

/** Null for people who are not admins. */
export function getOverview(): Promise<Overview | null> {
  return read<Overview>("/admin/overview");
}

export async function getAdminUsers(): Promise<AdminUser[]> {
  return (await read<AdminUserList>("/admin/users"))?.items ?? [];
}

export function getPlan(): Promise<PlanLimits | null> {
  return read<PlanLimits>("/admin/plan");
}

export function getSite(): Promise<SiteSettings | null> {
  return read<SiteSettings>("/admin/site");
}

export async function getLearned(): Promise<LearnedAnswer[]> {
  return (await read<LearnedList>("/admin/learned"))?.items ?? [];
}

export async function getProviders(): Promise<AdminProvider[]> {
  return (await read<AdminProviderList>("/admin/providers"))?.items ?? [];
}
