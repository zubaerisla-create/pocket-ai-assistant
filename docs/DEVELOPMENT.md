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
| Update API types | `./scripts/generate-api-client.sh` |

`docker compose down -v` deletes the local database. This cannot be undone.

## Fast web editing
Run the API on your computer, then start the web app:

```bash
set -a; source .env; set +a
export DATABASE_URL="postgres://app:$DB_APP_PASSWORD@127.0.0.1:$DB_PORT/$DB_NAME"
(cd services/api && cargo run --bin server -- serve) &
pnpm dev
```

## Notes
- TypeScript is 5.9, because our lint and type-generation tools do not support 7 yet.
- pnpm refuses brand-new packages. If it adds `minimumReleaseAgeExclude` to `pnpm-workspace.yaml`, use an older version instead.
- The database passwords are set when the database is first created. Editing `.env` later does not change them.
- To change the name, set `APP_NAME` in `.env` and restart the web service.
- The `ai` crate is created in Phase 3, with its first adapter.
