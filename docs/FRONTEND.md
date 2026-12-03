# Frontend

## Server or client?
| Part | Type | Why |
|---|---|---|
| Layouts, auth guard, first data load | Server Component | Fast first paint |
| Sidebar list, composer, live messages, menus | Client Component | Interactive |

Server Components read the Rust API and forward the user's cookie. Next.js never touches the database or AI keys. The Rust API makes every security decision; page guards are only for convenience.

## Structure
```text
src/
├── app/
│   ├── (auth)/login, register, forgot-password, reset-password, verify-email
│   └── (app)/
│       ├── layout              sidebar + main area
│       ├── page                new chat
│       ├── c/[id]/page         one chat
│       └── settings/{profile,preferences,usage,sessions}
├── features/
│   ├── auth/                   forms
│   ├── chat/                   Thread, UserMessage, AssistantMessage,
│   │                           Markdown, CodeBlock, MessageActions,
│   │                           Composer, ModelPicker, EmptyState, useChatStream
│   ├── conversations/          Sidebar, ConversationList, Row, Search
│   └── settings/
├── components/ui/              Button, Input, Dialog, Menu, Tooltip, Toast
├── lib/                        API client, SSE parser, formatting
└── styles/tokens.css
```

## State
| Kind | Tool |
|---|---|
| Data from the server | TanStack Query |
| Live answer | A small reducer: `idle → starting → streaming → done / stopped / failed` |
| Unsent text | Saved per conversation in session storage; cleared on logout |
| Theme, sidebar | Cookie, so the first paint is right |

No Redux. There is too little shared state to need it.

**Streaming stays smooth because** text is grouped once per animation frame, and only the last unfinished Markdown block is parsed again.

**AI text is untrusted.** Markdown renders with raw HTML off, safe link types only, and no remote images (they can leak data).

## Look: "quiet paper"
Warm neutral backgrounds, one deep-teal accent, no gradients. Starting values; Phase 1 checks contrast in CI.

| Token | Light | Dark |
|---|---|---|
| `bg` | `#FAF9F7` | `#171614` |
| `surface` | `#FFFFFF` | `#211F1D` |
| `sidebar` | `#F3F1ED` | `#1C1A18` |
| `text` | `#1F1D1A` | `#ECE9E4` |
| `text-muted` | `#66615A` | `#A8A29A` |
| `border` | `#E4E0D9` | `#34312D` |
| `accent` | `#0F5F59` | `#6BBFB5` |
| `on-accent` | `#FFFFFF` | `#10211F` |
| `danger` | `#B3261E` | `#F2867E` |

| System | Values |
|---|---|
| Font | System sans-serif for the interface and chat, system monospace for code; a brand font can replace it |
| Type size / line | 12/16, 14/20, 16/26 (chat), 20/28, 28/36 |
| Spacing | 4, 8, 12, 16, 24, 32, 48, 64 |
| Radius | 6 controls, 10 menus, 16 composer, full for circles |
| Chat width | 720 px at most |
| Motion | 120–180 ms; off when the user asks for reduced motion |
| Focus | 2 px accent ring, 2 px gap |
| Disabled | 45% opacity, no pointer, not color alone |

## Screen behavior
| Width | Sidebar | Chat |
|---|---|---|
| ≥ 1024 px | 264 px, collapsible | Centered |
| 640–1023 px | Overlay | Centered |
| < 640 px | Drawer | Full width; composer stays above the keyboard |

- **Messages:** user text in a soft block on the right; AI text as plain text, no bubble.
- **Actions:** appear on hover or keyboard focus, and always show on touch screens.
- **Composer:** Enter sends, Shift+Enter adds a line. Enter never sends while an input method is composing, which matters for many non-Latin languages. Send becomes Stop while streaming.
- **Scroll:** follows new text only if the user is already at the bottom. Otherwise a "Jump to latest" button appears.
- **Attachment and voice buttons stay hidden until they work.** Space is reserved in the layout.
- **Screen readers:** hear "Answer started" and "Answer complete", not every token.
- **Keys:** `Ctrl/⌘ K` search, `Ctrl/⌘ Shift O` new chat, `Esc` stop.

```text
┌──────────────┬──────────────────────────────────────────┐
│ ◐ Name    ⟨  │                                          │
│ + New chat   │          How can I help today?           │
│ ⌕ Search     │      Ask a question or start a draft.    │
│              │   ┌──────────────────────────────────┐   │
│ Today        │   │ Message…                         │   │
│  Trip plan   │   │ Gemini · 3.5 Flash-Lite ▾      ↑ │   │
│ Yesterday    │   └──────────────────────────────────┘   │
│  Rust error  │    Plan a week · Explain code · Draft    │
│              │                                          │
│ ● You     ⚙  │                                          │
└──────────────┴──────────────────────────────────────────┘
```
