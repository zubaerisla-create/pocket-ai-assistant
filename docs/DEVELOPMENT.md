# Development

## You need
Docker with Compose and Buildx, Rust (the right version installs itself), Node 24 and pnpm 12.2.1.

## Commands
| Goal | Command |
|---|---|
| First setup | `./scripts/setup.sh` |
| Start everything | `docker compose up -d --build --wait` |
| Stop, keep data | `docker compose down` |
| See logs | `docker compose logs -f api web` |
| Install web packages | `nvm use && pnpm install` |
| Backend checks | `docker compose up -d --wait db && ./scripts/test-api.sh` |
| Web checks | `pnpm check` |
| Test sign-up and login on the running site | `./scripts/smoke-test.sh` |
| After changing SQL or migrations | `./scripts/prepare-queries.sh` (needs `sqlx-cli` 0.9) |
| Update API types | `./scripts/generate-api-client.sh` |

`docker compose down -v` deletes the local database. This cannot be undone.

## Email
Local email goes to a fake inbox: http://localhost:8026. To send real email through Gmail, set `MAIL_NAME` and `APP_PASSWORD` in `.env`, then run `docker compose up -d --wait api`.

## Fast web editing
Run the API on your computer, then start the web app. Form actions need the site on port 8080, so use this only for layout work:

```bash
source scripts/env.sh
export DATABASE_URL="postgres://app:$(env_value DB_APP_PASSWORD)@127.0.0.1:$(env_value DB_PORT)/$(env_value DB_NAME)"
export PUBLIC_URL=http://localhost:8080 ALLOWED_COUNTRIES=BD MAIL_FROM="Pocket <no-reply@localhost.test>"
export SMTP_URL=smtp://127.0.0.1:1026 SQLX_OFFLINE=true
(cd services/api && cargo run --bin server -- serve) &
pnpm dev
```

## Notes
- TypeScript is 5.9, because our lint and type-generation tools do not support 7 yet.
- pnpm refuses brand-new packages. If it adds `minimumReleaseAgeExclude` to `pnpm-workspace.yaml`, use an older version instead.
- The database passwords are set when the database is first created. Editing `.env` later does not change them.
- To change the name, set `APP_NAME` in `.env` and restart the web service.
- The `ai` crate is created in Phase 3, with its first adapter.
