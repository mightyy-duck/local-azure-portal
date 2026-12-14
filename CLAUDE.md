# Local Azure Portal

Self-hosted Azure-Portal-style web app (Rust backend + Vite/React/TS/Fluent UI v9 frontend) that
provisions local containers for Azure-equivalent services (Storage/Azurite, Key Vault/Lowkey Vault,
SQL, Cosmos DB, Functions, Data Factory runner, …) from one small orchestrator image.

**Before doing anything, read `CONTEXT.md` (session history, decisions, open questions) and `PLAN.md` (architecture, roadmap, spikes).**

Rules:
- Stack decisions D1–D9 in `PLAN.md` are settled: Rust (axum/bollard), Vite + React + TS, Fluent v9, NOT Next.js, orchestrator image (not fat image).
- Keep the UI light and fast: route-level code splitting, lazy Monaco, virtualized tables, SSE not polling.
- Microsoft logos/trademarks: don't use. EXCEPTION (owner decision 2026-12-14): the official Azure *service icons* from https://az-icons.com are allowed; they live in `web/public/icons/azure/` and are mapped in `web/src/icons.tsx`. Keep the "not affiliated with Microsoft" disclaimer; don't use the Microsoft logo or word-mark. Don't redistribute SQL Server/Cosmos/Service Bus images.
- Must-have services: Storage, Key Vault, Data Factory (own runner), plus environment export/import for team consistency.
- Items marked "verify" in the plan are unconfirmed research — check current docs before building on them.
