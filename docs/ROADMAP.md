# Roadmap

Every phase ends with passing tests, updated docs and your approval. Times are rough guesses for one full-time developer.

| Phase | Result you can check | Guess |
|---|---|---|
| 0 Architecture | Approved 3 Dec 2026, with changes | done |
| 1 Foundation (done 3 Dec 2026) | One command starts everything; health checks green; CI runs; design tokens exist | 1 wk |
| 2 Accounts (done 3 Dec 2026, see gaps below) | Register, verify, log in, reset, log out; other users' data blocked | 2 wk |
| 3 AI chat | Gemini test first; then **limits, quotas, kill switches and tests before any real call**; then streaming, stop, reconnect, saving | 3 wk |
| 4 Premium interface | Full responsive design, both themes, accessibility | 2–3 wk |
| 5 History | Search, rename, archive, delete, edit, regenerate, branches | 2 wk |
| **5.5 Private beta** | Deployed; backups restored in a test; basic monitoring; security review | 1–2 wk |
| 6 More providers | OpenAI, Claude, Grok pass the same contract tests | 2 wk |
| 7 Assistant | Memory, preferences, browser voice | 4 wk+ |
| 8 Pocket | Pairing and audio with one real ESP32-S3 | 6 wk+ |
| 9 Production | Load test, full audit, billing decision, recovery drill | 3 wk+ |

## Changes from the brief
1. **Quotas move into Phase 3.** The first AI call can cost money.
2. **Small private beta after Phase 5.** Waiting until Phase 9 to deploy hides problems for months.
3. **Edit and regenerate stay in Phase 5**, but Phase 3 already stores messages as a tree. Adding that later would mean rewriting data.
4. **Test the hardware audio path early.** Do a throwaway latency test during Phase 7, because it could change the hardware design.

## Risks
| Risk | Chance | Harm | Plan |
|---|---|---|---|
| Gemini terms do not allow our use | Unclear | Severe | Launch gates in PROVIDER_TERMS.md; OpenAI is the backup |
| AI bill grows out of control | Medium | Severe | Reservations, caps, kill switch, provider budget |
| Gemini price doubles 1 Jan 2027 | Certain | Medium | Dated prices; Flash-Lite as default |
| Models retire quickly | Certain | Medium | Models are data, not code; monthly check |
| Interactions API surprises in stateless mode | Medium | Medium | Test first; fall back to `generateContent` |
| Voice feels slow | High | High for Pocket | Early test; stream every step; measure end to end |
| One VPS fails | Medium | High | Off-site backups, restore drills, scripted rebuild |
| Two API servers break stream resume | Later | Medium | Add shared messaging before the second server |
| Scope too large | High | High | Strict phases; Phase 5.5 is the first real product |
| Rust slows feature work | Medium | Medium | Two crates only, plain patterns, no clever macros |
| Privacy law (GDPR and others) | High | High | Deletion built in; export and privacy policy before public launch |

## Phase 2 gaps to close before the beta
- Passwords are not yet checked against a leaked-password list.
- Deleted accounts lose their personal details at once, but the empty row stays. The 30-day cleanup job is not built.
- Mobile tokens are designed, not built. They come with the mobile app.
- There is no admin tool yet.
