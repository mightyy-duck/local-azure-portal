# Local Azure Portal

An Azure-Portal-style web UI that runs locally and provisions real local containers for Azure-like
services, so a team shares the same local setup. Not affiliated with Microsoft.

Services (Phase 1): Storage (Azurite) with a Storage browser, Key Vault (Lowkey Vault) explorer,
SQL Server with a query editor, Cosmos DB (vNext emulator) Data Explorer, Redis, and environment
export/import. See [PLAN.md](PLAN.md) and [CONTEXT.md](CONTEXT.md).

## Run

```
docker compose up -d --build     # then open http://localhost:8080
```

The portal needs the Docker socket to start sibling containers (it is bound to localhost only).

## Develop

```
cargo run -p portal-server               # API on :8080 (PORTAL_DATA=./data)
cd web && npm install && npm run dev     # UI on :5173, proxies the API
cargo test --workspace                   # e2e tests need Docker and pull images
```
