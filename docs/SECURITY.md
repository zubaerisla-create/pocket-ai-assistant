# Security

## Login
| Client | Method |
|---|---|
| Web | Random 256-bit session token in a cookie: `__Host-session; Secure; HttpOnly; SameSite=Lax; Path=/` |
| Native apps | Random 15-minute access token + 30-day refresh token, replaced on each use |
| Device (later) | Its own long-lived, revocable credential, limited to assistant actions |

- We store only SHA-256 hashes of tokens. They are random, so a fast hash is safe.
- **No JWTs.** One database lookup per request means logout and bans work at once, and there is no signing key to leak.
- Reusing an old refresh token ends that session: it suggests theft.
- Web sessions end after 14 idle days or 60 days in total. A new token is issued at login and after a password change.
- `Lax` rather than `Strict`, so links from email still open logged in. CSRF checks cover the gap.

## Passwords
Argon2id, at least 19 MiB memory, 2 passes, 1 lane; tuned on the real server. Runs on blocking threads with a cap on parallel hashes, so logins cannot exhaust memory. Length 10–128, to be checked against common leaked passwords offline (not built yet). No forced symbol rules.

Login, register and reset give the same reply and do similar work whether or not an email exists.

## Permissions
- Every query includes `user_id`. Another user's item returns 404.
- Handlers must ask for a `CurrentUser` value; without a login they cannot run.
- Admin routes check on the server that the person is `ADMIN_EMAIL` with a confirmed email; everyone else gets 404. The `/admin` page is not linked anywhere and has its own log-in form.
- Tests check every protected route as: no login, wrong user, right user.
- **AI requests require a verified email.** This slows fake accounts spending our money.

## Threats
| Threat | Defense |
|---|---|
| Stolen provider key | Server environment only; secret types hide themselves in logs; rotation steps written down |
| Runaway AI bill | Reserve cost before each call; per-user and site-wide caps; kill switch; output limit; provider-side budget |
| Password guessing | Limits per IP and per account, with slowing delays; no permanent lockout an attacker could trigger |
| XSS from AI text | No raw HTML, strict Content Security Policy with nonces, no remote images |
| CSRF | SameSite + Origin check + token; changes never use GET |
| SQL injection | SQLx bound parameters only |
| Prompt injection | AI output is data. Future tools need an allowlist and user approval |
| Faked IP address | Trust forwarding headers only from our Nginx |
| Huge requests | 256 KB JSON limit, message-length limit, timeouts |
| Log leaks | Never log passwords, tokens, message text or provider bodies |
| Lost device | Revoke in settings; works at once |
| Vulnerable packages | `cargo audit`, `cargo deny`, `pnpm audit`, pinned lock files |

## Server
TLS only, HSTS, firewall open only on 80, 443 and SSH (keys only). PostgreSQL is not public. Containers run as non-root. The app's database user cannot change the schema; a separate migration user can. Backups are encrypted and stored elsewhere.

## Rate limits (starting values, configurable)
| Action | Limit |
|---|---|
| Login | 10 per 15 min per account; 30 per 15 min per IP |
| Register | 5 per hour per IP |
| Password reset | 3 per hour per email |
| Start answer | 20 per min per user; 2 at once |
| Other API | 120 per min per user |

Counters live in server memory at first. With two servers they must move to shared storage. Money quotas are already in PostgreSQL.

## Provider terms
See [PROVIDER_TERMS.md](PROVIDER_TERMS.md). Country access is closed by default.

## Mobile tokens: opaque, not JWT
| Question | Answer |
|---|---|
| What is a token? | A random 256-bit string with no data inside. The server looks it up |
| Access token | 15 minutes |
| Refresh token | 30 days, and 180 days in total before a fresh login |
| Rotation | Each refresh returns a new pair in one transaction; the old pair stops working |
| Lost reply | A retry within 30 s with the same `Idempotency-Key` gets the same new pair, held encrypted for those 30 s only |
| Reuse of an old token | Outside that case, treated as theft: the whole session ends and the user is emailed |
| Revoking | Set `revoked_at`; the next request fails |
| Ends every session | Password change or reset, "log out everywhere", account disabled or deleted |
| Storage on phone | Android Keystore / iOS Keychain |

Old refresh hashes are kept in `refresh_token_history` until the session ends, so reuse of any old token is caught. Why not JWT? We already read the database on each request, so JWT would add a signing secret and slow logout for no gain.

## AI spending protection (before the first real AI call)
All limits are settings. All must pass before a call.

| Layer | Limit |
|---|---|
| User | Requests and money, per day and month |
| Plan | Which models, maximum output |
| Provider | Money per day and month, for each provider |
| Whole site | Money per day and month |
| Emergency | Kill switches for site, provider and model; read from the database on every call, no restart |
| Outside our code | Budget set in the provider's own console |

**Paid key: no budget means no AI calls.**

**Free key (`GEMINI_PAID=false`): no budget is needed.** Each person gets 50 messages a day. The app cannot tell if a key is free. If billing is turned on at Google, set `GEMINI_PAID=true` and both budgets, or no dollar limit protects you. Free keys are for testing only.

## News and voice
- News comes from five fixed public feeds. People cannot choose the addresses. Headlines are untrusted text. Check each site's terms before public launch.
- Voice typing runs in the browser. Chrome sends the sound to Google.
- Reading aloud sends the answer text to Gemini, unless our own Piper voice is on. Gemini works only with a free key, because the budget does not count speech yet. Otherwise the browser's own voice is used.

## AI on our own machine
- Ollama, SearXNG, Whisper and Piper have no open ports. Only the API reaches them.
- With Internet chosen, the question goes to public search engines through SearXNG. Results are untrusted text. Only titles and short summaries are read; pages are never opened.
- Whisper is off by default, so Chrome turns speech into text. When it is on, recorded speech is not saved by us.
- When Piper is on, it speaks instead of Gemini.
