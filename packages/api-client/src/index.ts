import type { components } from "./schema";

type Schemas = components["schemas"];

export type Health = Schemas["Health"];
export type ErrorBody = Schemas["ErrorBody"];
export type Me = Schemas["Me"];
export type SessionInfo = Schemas["SessionInfo"];
export type SessionList = Schemas["SessionList"];
export type CsrfToken = Schemas["CsrfToken"];
export type RegisterRequest = Schemas["RegisterRequest"];
export type LoginRequest = Schemas["LoginRequest"];
export type ModelInfo = Schemas["ModelInfo"];
export type ModelList = Schemas["ModelList"];
export type Conversation = Schemas["Conversation"];
export type ConversationList = Schemas["ConversationList"];
export type MessageView = Schemas["MessageView"];
export type MessageList = Schemas["MessageList"];
export type Activity = Schemas["Activity"];
export type Step = Schemas["Step"];
export type StepState = Schemas["StepState"];
export type SourceRef = Schemas["SourceRef"];
export type Memory = Schemas["Memory"];
export type MemoryList = Schemas["MemoryList"];
export type DocumentInfo = Schemas["DocumentInfo"];
export type DocumentList = Schemas["DocumentList"];
