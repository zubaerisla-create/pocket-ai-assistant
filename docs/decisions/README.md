# Decisions

Status of 1–12: **approved 3 December 2026**. 13–17 come from that approval.

| # | Decision | Instead of | Why | Cost | Differs from brief? |
|---|---|---|---|---|---|
| 1 | Modular monolith, two Rust crates | Microservices; many crates | One deploy, one transaction; AI code still isolated | Module rules need code review | No |
| 2 | Random session tokens, stored hashed | JWT | Logout works at once; no signing key | One database read per request | **Yes:** drops JWT; native apps keep access + refresh tokens |
| 3 | SSE for chat; WebSocket for device audio | WebSocket for all | Chat text flows one way | Two transports later | No |
| 4 | Answers run apart from the web request | Tie answer to connection | Survives dropped connections | Closed tab still costs money, up to the caps | Adds detail |
| 5 | Messages as a tree | Flat list | Edit and regenerate lose nothing | Harder queries | Adds detail |
| 6 | Quota in money, reserved up front | Token counts after the call | Fair across models; parallel requests cannot overspend | Must keep prices current | Adds detail |
| 7 | Same site for web and API | Two subdomains + CORS | Simpler, safer cookies | Nginx routes both | Adds detail |
| 8 | Generated API client | `packages/shared` | Types cannot drift | One build step | **Yes** |
| 9 | Gemini Interactions API, `store: false` | `generateContent` | Google's recommended path; our history stays ours | Two details need a test | Adds detail |
| 10 | No Redis at first | Redis now | PostgreSQL and memory are enough for one server | Needed at two servers | Adds detail |
| 11 | No `user_profiles`; no future-phase tables yet | All listed tables now | Unused tables age badly | Later migrations | **Yes** |
| 12 | Quotas in Phase 3, private beta after Phase 5 | Later | Money safety; early feedback | Phase 3 is longer | **Yes** |
| 13 | Opaque mobile tokens, rotated on use | JWT | Instant revoking; theft is detected | Database read per request | Answers review |
| 14 | Spending guard before any real AI call | With billing | No surprise bill | Phase 3 starts slower | Asked in review |
| 15 | Bangladesh only; other countries closed by default | Open to all | Terms and law reviewed first | Country check in Phase 2 | Asked in review |
| 16 | "Pocket" is a temporary name, set in one config file on each side | Name in code | Easy rebrand | None | Asked in review |
| 17 | Gemini stays a candidate until terms are confirmed | Assume it is fine | Legal risk | Backup must stay ready | Asked in review |
| 18 | A free Gemini key runs without a budget | Budget for every key | Owner wants no cost while testing | No dollar limit if billing is turned on later | Changes 14 |
