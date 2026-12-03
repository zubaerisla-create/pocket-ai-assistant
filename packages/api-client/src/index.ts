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
