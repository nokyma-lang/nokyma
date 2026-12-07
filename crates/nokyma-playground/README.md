# `nokyma-playground`

Self-contained, zero-dependency HTTP/1.1 web playground for **Nokyma**:
- **PetShop Live**: Interactive UI over the live PostgreSQL + Outbox + MongoDB CQRS PetShop demo (`GET /pets`, `POST`/`PUT`/`DELETE`, `POST /outbox/flush`, `GET /admin/stats`, `GET /pets/{id}/quote?currency=...`, token selector for `401` demos, and live HTTP inspector).
- **Scenario Runner**: One-click 11-step E2E suite verifying ACID writes, Perceus automatic `ROLLBACK` on negative price, single-pass `JsonDoc` validation, constant-time auth, and MongoDB CQRS convergence.
- **Language Lab**: Sandboxed `nokymac` compiler workbench (`Check`, `Run`, `Inspect`, `Disasm`, `Emit C11`, and `Native AOT vs VM` benchmark) with clickable `NKxxxx` diagnostic explanations in 8 languages (`en`, `es`, `fr`, `de`, `pt`, `it`, `ja`, `zh`).
- **i18n Studio**: Live Nokyma VM evaluator for exact ISO 4217 `Money`, CLDR locales, IANA DST time zones, and ICU plurals.

## Sandbox Security Model
- Every compiler invocation runs `nokymac` as an isolated subprocess in a fresh temporary directory with a cleared environment (`PATH`, `NOKYMA_LANG`, `HOME` only) and a hard 5 s wall-clock timeout.
- Before `run` or `native`, the server runs `nokymac inspect --json` and refuses execution (`HTTP 403 capability_denied`) if any capability outside `ClockCap` is required or minted.
- `/api/petshop/__shutdown` is explicitly blocked (`HTTP 403`).

## Running Locally or with Docker
```bash
# Via Docker Compose (PostgreSQL + MongoDB + PetShop API :8080 + Playground :8090)
docker compose up --build -d

# Or locally against a running PetShop backend
PETSHOP_TOKEN=nokyma-petshop-hmac-secret-2026 \
  cargo run -p nokyma-playground -- --bind 127.0.0.1:8090 --nokymac ./target/debug/nokymac --petshop http://127.0.0.1:8080
```
