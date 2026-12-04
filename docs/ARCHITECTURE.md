# Architecture

## 1. Requirements

**Product:** one personal AI assistant, one account, one history, reachable from web, mobile and the Pocket device.

### What it must do
| Area | First release (Phases 1–5) | Later |
|---|---|---|
| Accounts | Register, log in, verify email, reset password | Device pairing |
| Chat | Streaming, stop, edit, regenerate | Voice, attachments |
| History | List, search, rename, archive, delete | Export |
| AI | Gemini, model picker | OpenAI, Claude, Grok |
| Limits | Daily and monthly spending caps per user | Paid plans, billing |
| Memory | Nothing built | User-controlled memory |

### How well it must do it
These are proposed starting targets.

| Quality | Target |
|---|---|
| Our own delay before the first token | p95 under 150 ms, not counting the AI provider |
| Normal API request | p95 under 200 ms |
| Streams open at once | 500 on one server; load-tested in Phase 9 |
| Text lost if the server crashes mid-answer | At most about 1 second |
| Data loss after a disaster | At most 24 hours at first, then 5 minutes before paid launch |
| Accessibility | WCAG 2.2 AA |
| Cost safety | Every AI call has a user cap and a site-wide cap |

### Not in the first release
Microservices, Redis, Kubernetes, vector search, billing, firmware, native apps.

## 2. System overview

One Rust program holds all business logic. Next.js only draws the web interface. Every client uses the same API.

```mermaid
flowchart TB
  web["Web browser"]
  mob["Android / iOS (later)"]
  dev["Pocket device, ESP32-S3 (later)"]
  subgraph vps["Linux VPS"]
    nginx["Nginx: TLS, size and IP limits"]
    next["Next.js: web interface"]
    subgraph api["Rust API: modular monolith"]
      http["HTTP layer: handlers, auth checks"]
      auth["auth"]
      users["users"]
      conv["conversations"]
      gen["generation: runs one answer"]
      router["model router"]
      usage["usage and quotas"]
      memory["memory (later)"]
      devices["devices (later)"]
      ai["ai crate: provider adapters"]
    end
    pg[("PostgreSQL")]
  end
  gem["Gemini"]
  other["OpenAI / Claude / Grok (Phase 6)"]
  mail["Email service"]
  web --> nginx
  mob --> nginx
  dev --> nginx
  nginx -->|"all pages"| next
  nginx -->|"/api"| http
  next -->|"first page load, forwards cookie"| http
  http --> auth
  http --> users
  http --> conv
  http --> gen
  http --> usage
  http --> memory
  http --> devices
  gen --> conv
  gen --> router
  gen --> usage
  gen --> ai
  auth --> mail
  api --> pg
  ai --> gem
  ai --> other
```

**Why one origin?** The browser sees the site and the API at the same address. Cookies stay simple, and browsers do not need CORS.

## 3. Module rules

Each module has the same four layers: `handler → service → repository → database`.

| Module | Owns | May call |
|---|---|---|
| `auth` | Passwords, sessions, tokens | `users`, email |
| `users` | Account, preferences | none |
| `conversations` | Conversations, message tree | none |
| `catalog` | Providers, models, prices; the model router | none |
| `usage` | Plans, quotas, usage records | `catalog` |
| `generation` | One AI answer from start to finish | `conversations`, `catalog`, `usage`, `knowledge`, `research`, `ai` |
| `knowledge` | A person's memory and documents | `research` (text tools only) |
| `research` | Routing, web search, page reading, ranking, evidence checks | `search`, `ai` |
| `devices` | Later | decided when built |

- A module never reads another module's tables. It calls that module's service.
- Dependencies have no loops.
- `ai` is a separate crate. It knows nothing about HTTP handlers, users or the database, and the compiler enforces that.

## 4. How one answer is generated

```mermaid
sequenceDiagram
  participant C as Client
  participant G as generation
  participant D as PostgreSQL
  participant P as AI provider
  C->>G: POST message + Idempotency-Key
  G->>G: Check owner, model and abilities
  G->>D: One transaction: reserve quota, save user message and empty answer
  G-->>C: SSE "started"
  G->>P: Start stream in a background task
  loop each piece of text
    P-->>G: text
    G-->>C: SSE "delta"
    G->>D: Save progress about once per second
  end
  P-->>G: finish reason + token counts
  G->>D: One transaction: finish message, record usage, settle quota
  G-->>C: SSE "completed"
```

The answer runs in its own task, not inside the web request. So a lost connection does not lose the answer.

| Event | Result |
|---|---|
| User presses Stop | Provider call is dropped; partial text kept as `cancelled` |
| Tab closes or Wi-Fi drops | Answer keeps running and is saved; client can reconnect |
| Provider fails before any text | Retry once, if the error is retryable |
| Provider fails after some text | Never silently retry; keep the text, mark `failed`, offer Regenerate |
| No text for 45 s, or 5 min total | Time out; keep partial text (both limits configurable) |
| Server shuts down | Wait up to 30 s, then mark `interrupted` |
| Server crashes | A sweeper finds expired `lease_expires_at` values and marks them `interrupted` |
| Same request sent twice | Idempotency key returns the first result |
| Second answer in the same conversation | `409`: one running answer per conversation, enforced by the database |

When token counts never arrive, we charge an estimate and flag it as estimated. Providers may bill for text we did not use, so this must not count as free.

**Limit to know:** live events sit in one server's memory. A second API server will need shared messaging (Redis or Postgres `LISTEN/NOTIFY`) before it can resume streams. Saved answers are safe either way.

### How a question is researched
Runs inside the answer's background task, so each step reaches the browser live as a `step` event. The steps are saved with the answer (`messages.activity`) and replayed on reload.

1. **Route** (`research/router.rs`): no AI call. Finds the language (Bangla, Banglish, English), the intent (conversation, about the person, current events, facts) and whether the question needs fresh facts. Current events always search the internet; facts search when the Internet button is on.
2. **Local knowledge**: the person's memories and document pieces. "Remember that…" / "… মনে রাখো" saves a memory.
3. **Web research**: SearXNG, then up to 4 pages read at once. Only public addresses are contacted, checked after DNS and pinned, so a search result cannot reach our own network.
4. **Processing**: HTML cleaned to article text, dates found, text cut into pieces at sentence ends, copies removed.
5. **Hybrid retrieval**: BM25 word scores and vector similarity (when `LOCAL_EMBED_MODEL` runs) joined by reciprocal rank fusion, then reordered by question coverage and source trust. At most 2 pieces per source.
6. **Evidence check**: source quality by domain, numbers that several sites agree on, numbers they disagree on, and age. Disagreements and old evidence are told to the AI.
7. **Answer**: numbered evidence goes into the instructions; the AI cites `[n]`, which the browser links to the source.
8. **Quality check**: the finished answer is checked for numbers missing from the evidence, wrong or missing citations, and skipped disagreements. The result is a step; the answer itself is not changed.

Research has 45 seconds. Room for evidence is reserved when the quota is reserved, so the cost estimate stays an upper bound.

### SSE or WebSocket?
- **Chat uses SSE.** Text flows one way, and SSE is plain HTTP. The browser uses `fetch`, because `EventSource` cannot send POST.
- **Device audio will use WebSocket** (Phase 8). Audio flows both ways at once.
- Both call the same `generation` service.

## 5. AI provider design

This is a design sketch, not final code.

```rust
#[async_trait]                       // needed so providers can be stored as dyn
pub trait ChatProvider: Send + Sync {
    fn id(&self) -> ProviderId;
    async fn list_models(&self) -> Result<Vec<RemoteModel>, ProviderError>;
    async fn stream(&self, req: ChatRequest, cancel: CancellationToken)
        -> Result<BoxStream<'static, Result<ChatEvent, ProviderError>>, ProviderError>;
}
```

| Type | Contains |
|---|---|
| `ChatRequest` | Remote model ID, system instructions, messages, output limit, options |
| `Message` | Role + parts. Text now; images, audio and tools later |
| `ChatEvent` | `TextDelta`, `ReasoningDelta`, `ProviderState`, `Usage`, `Finished(reason)` |
| `ProviderError` | `RateLimited`, `Unavailable`, `Timeout`, `InvalidRequest`, `ContextTooLong`, `ContentBlocked`, `Auth`, `Protocol` |

- A complete, non-streaming answer is a helper that collects the stream. Adapters implement only one path.
- Speech-to-text and text-to-speech will be separate traits. Not every chat provider offers them.
- Abilities such as vision or reasoning are stored per model, not per provider.
- **Our database is the only history.** We send full context each time and never depend on a provider's conversation ID.
- **`ProviderState`** is opaque data, such as Gemini thought signatures. We save it and send it back only to the provider and model that made it. Switching models drops it.

### Adding a provider
Write one adapter, pass the shared contract tests, add catalog rows and the API key. Chat code does not change.

### Gemini specifics (checked 3 December 2026)
- Use the **Interactions API**. Google recommends it for new projects and calls `generateContent` legacy, though still supported.
- Always send **`store: false`**. Storage is on by default, with 55 days' retention on the paid tier.
- `store: false` still allows full-history requests. That matches our design.
- **Not yet confirmed:** thought-signature handling and billing after a cancelled stream, in stateless mode. Phase 3 opens with a small test. If it fails, the adapter uses `generateContent`; nothing else changes.

| Starting model | Price per 1M tokens, input / output | Use |
|---|---|---|
| `gemini-3.5-flash-lite` | $0.30 / $2.50 | Default on the free plan |
| `gemini-3.8-flash` | $0.75 / $3.75, **doubling to $1.50 / $7.50 on 1 Jan 2027** | Stronger model |

There is no stable Gemini Pro text model today, only a preview. We should not launch on a preview model.

### Model router checks, in order
1. Model exists in our catalog. 2. Provider and model are enabled. 3. User's plan includes it. 4. It has the needed abilities. 5. Input fits. 6. Quota can be reserved.

Clients send **our** model ID. They never send the provider's.

### Fitting long conversations
Keep system instructions and the newest whole turns until the token budget is full. Older turns stay in the database but are not sent. Summaries come in Phase 7.

## 6. Pocket device boundary (Phase 8)
- The device uses the same account, conversations, quotas and `generation` service.
- Pairing: the device shows or speaks a short code, and the user approves it on the website.
- Audio: Opus over a secure WebSocket. Server does speech-to-text → answer → text-to-speech.
- Needed now: reusable services, revocable tokens not tied to cookies, and `messages.source`. Nothing else.

## 7. Repository

```text
pocket-ai-assistant/
├── apps/web/                  Next.js app
│   └── src/{app,features,components/ui,lib,styles}
├── services/api/              Rust workspace
│   ├── crates/
│   │   ├── ai/                provider trait, adapters, fake provider
│   │   └── server/
│   │       ├── src/
│   │       │   ├── main.rs, config.rs, error.rs, state.rs
│   │       │   ├── http/      routes, middleware, extractors
│   │       │   └── modules/   auth, users, conversations, catalog,
│   │       │                  usage, generation
│   │       └── tests/
│   ├── migrations/
│   └── .sqlx/                 saved query checks for CI
├── packages/api-client/       TypeScript types generated from OpenAPI
├── infrastructure/{docker,nginx}/
├── docs/{decisions}/
├── scripts/
├── .github/workflows/
├── compose.yaml
├── .env.example
└── README.md
```

**Change from the brief:** `packages/shared` becomes `packages/api-client`. Rust and TypeScript cannot share source code, and "shared" folders collect clutter. Generated types keep both sides in step.

## 8. Technology choices

| Choice | Why | Cost we accept |
|---|---|---|
| Rust + Axum + Tokio | Many open streams on little memory; compiler catches many bugs | Slower to write and build |
| SQLx | Real SQL, checked at compile time | Must keep `.sqlx` files updated |
| PostgreSQL | Transactions, search and later vectors in one place | One server to back up well |
| Next.js + React | Fast first load, strong ecosystem | Two runtimes to deploy |
| Tailwind + Radix primitives | Our own look, with accessible behavior built in | We style components ourselves |
| Nginx | Proven and well understood | SSE buffering must be turned off |
| Docker Compose | Simple on one VPS | No automatic failover |

Versions in use: axum 0.8, sqlx 0.9, Next.js 16.4.6, React 19.3.1, Tailwind 4.3.5, TypeScript 5.9, PostgreSQL 18. Node is **24 LTS**. TypeScript 7 waits until our tools support it.
