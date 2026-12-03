# Testing

Standard tests never call a paid API. No network, no keys.

| Level | Tool | Covers |
|---|---|---|
| Rust unit | `cargo test` | Quota math, context trimming, error mapping, message tree |
| Adapter | `wiremock` + recorded provider streams | Text, usage, errors, cut streams, bad data, split UTF-8 |
| Provider contract | One shared suite | Every adapter must behave the same way |
| Database + API | `#[sqlx::test]` on real PostgreSQL | Each test has its own database |
| Streaming | Fake provider with controlled timing | Stop, disconnect, reconnect, timeout, crash recovery |
| Web unit | Vitest + Testing Library + MSW | Forms, composer, SSE parser, Markdown safety |
| End to end | Playwright with fake provider | Register → chat → stop → reload → logout |
| Accessibility | axe in Playwright | Both themes, main screens |
| Load | k6, Phase 9 | 500 open streams |

## Cases that must exist
- 20 parallel requests cannot overspend a nearly empty quota.
- User A cannot read, change, stream or cancel user B's data.
- A model ID that is fake, disabled or outside the plan is rejected.
- Closing the tab does not lose the answer; Stop keeps partial text.
- Logout makes the old cookie fail at once.
- AI output with `<script>`, `javascript:` links or tracking images is harmless.
- Enter during text composition does not send.

Live Gemini tests are separate, run by hand, and need an explicit flag and a spending cap.

## CI gate
`cargo fmt --check`, `clippy -D warnings`, Rust tests, SQLx check, migrations on an empty database, OpenAPI client unchanged, lint, types, web tests, build, end-to-end, dependency audit.
