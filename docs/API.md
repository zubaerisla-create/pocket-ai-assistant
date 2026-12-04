# API

Base path: `/api/v1`. JSON, except chat streams (SSE). The Rust code generates an OpenAPI file, and that file generates the TypeScript types.

## Conventions
- **Success:** the resource itself. Lists return `{ "items": [], "next_cursor": null }`.
- **Error:** `{ "error": { "code": "quota_exceeded", "message": "...", "fields": {}, "request_id": "..." } }`
- **Paging:** opaque cursor; default 30, maximum 100.
- **Changes over cookies:** need a valid `Origin` and an `X-CSRF-Token` header.
- **Starting an answer:** needs an `Idempotency-Key` header.

| Status | Meaning |
|---|---|
| 400 / 422 | Bad shape / bad values |
| 401 / 403 | Not logged in / not allowed |
| 404 | Missing, **or owned by someone else** |
| 409 | Conflict, such as an answer already running |
| 413 | Too large |
| 429 | Too fast or quota used up; includes `Retry-After` |
| 502 / 503 / 504 | Provider failed / unavailable / timed out |

## Endpoints
Each row says which phase builds it.

| Method and path | Does | Phase |
|---|---|---|
| `GET /health/live`, `GET /health/ready` (no `/api/v1`) | Process alive / database reachable | 1 |
| `POST /auth/register`, `/login`, `/logout`, `/logout-all` | Account entry and exit | 2 |
| `POST /auth/verify-email`, `/resend-verification` | Email check | 2 |
| `POST /auth/forgot-password`, `/reset-password` | Always the same reply, so emails cannot be guessed | 2 |
| `GET /auth/csrf` | Get CSRF token | 2 |
| `GET /auth/sessions`, `DELETE /auth/sessions/{id}` | See and end logins | 2 |
| `POST /auth/token`, `/auth/token/refresh` | Login for native apps | with mobile |
| `GET`, `PATCH`, `DELETE /me` | Account | 2 |
| `POST /me/password` | Change password; ends other logins | 2 |
| `GET`, `PATCH /me/preferences` | Preferences | 3 |
| `GET /me/usage` | Used and remaining | 3 |
| `GET /models` | Only models this user can use now | 3 |
| `GET`, `POST /conversations` | List, create | 3 |
| `GET`, `PATCH`, `DELETE /conversations/{id}` | Open; rename, archive, switch branch; delete | 3 open, 5 rest |
| `GET /conversations/search?q=` | Search | 5 |
| `GET /conversations/{id}/messages` | Active branch | 3 |
| `POST /conversations/{id}/messages` | Send and stream the answer | 3 |
| `POST /messages/{id}/edit` | Edit as new branch, and stream | 5 |
| `POST /messages/{id}/regenerate` | New answer, and stream | 5 |
| `DELETE /messages/{id}` | Delete message and everything below | 5 |
| `GET /generations/{id}` | Status | 3 |
| `GET /generations/{id}/events` | Reconnect to stream | 3 |
| `POST /generations/{id}/cancel` | Stop; safe to repeat | 3 |
| `GET`, `POST /memories`, `DELETE /memories/{id}` | Facts the assistant remembers | 7 |
| `GET`, `POST /documents`, `DELETE /documents/{id}` | Text the assistant answers from | 7 |
| `/devices`, `WS /realtime` | Designed in their phase | 8 |

## Sending a message
```json
{ "content": [{ "type": "text", "text": "Hello" }], "model_id": "our-uuid", "parent_id": null }
```

## Stream events
```text
event: started     data: {"generation_id","user_message_id","assistant_message_id"}
event: step        data: {"id","title","detail","state","items"}   (same id replaces the older step)
event: sources     data: {"items": [{"n","title","url","site","published","quality"}]}
event: delta       data: {"text"}
event: completed   data: {"finish_reason","usage"}
event: cancelled   data: {}
event: error       data: {"code","message","retryable"}
```
- Each event has an increasing `id`. On reconnect the client sends `Last-Event-ID`; the server replays from memory, or sends a full `snapshot` event if it no longer can.
- Exactly one ending event is sent.
- A comment line every 15 seconds keeps proxies from closing the stream.
- Errors before the stream starts use a normal HTTP status. Errors after use the `error` event.
