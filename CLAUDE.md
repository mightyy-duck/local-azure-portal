# Local Azure Portal

Self-hosted Azure-Portal-style web app (Rust backend + Vite/React/TS/Fluent UI v9 frontend) that
provisions local containers for Azure-equivalent services (Storage/Azurite, Key Vault/Lowkey Vault,
SQL, Cosmos DB, Functions, Data Factory runner, …) from one small orchestrator image.

**Before doing anything, read `CONTEXT.md` (session history, decisions, open questions) and `PLAN.md` (architecture, roadmap, spikes).**

Rules:
- Stack decisions D1–D9 in `PLAN.md` are settled: Rust (axum/bollard), Vite + React + TS, Fluent v9, NOT Next.js, orchestrator image (not fat image).
- Keep the UI light and fast: route-level code splitting, lazy Monaco, virtualized tables, SSE not polling.
- Microsoft logos/trademarks: don't use. EXCEPTION (owner decision 2026-12-14): the official Azure *service icons* from https://az-icons.com are allowed; they live in `web/public/icons/azure/` and are mapped in `web/src/icons.tsx`. Keep the "not affiliated with Microsoft" disclaimer. EXCEPTION (owner decision 2026-12-16): the Azure logo shape may be used as the app logo/favicon (`web/public/logo.svg`, `logo_reverse.svg`); still no Microsoft word-mark/Microsoft logo, and no claim of endorsement. Don't redistribute SQL Server/Cosmos/Service Bus images.
- **Low-spec first (owner decision 2026-12-14):** the app must run well on 8-16 GB laptops (owner's own machine has 48 GB, so don't tune to it). Idle resources must cost ~0 (auto-stop, start on demand), every container gets a memory cap, show/enforce a RAM budget, start imported/sample environments stopped or lazily, and prefer one shared process over many. Measure RAM before adding a service.
- Must-have services: Storage, Key Vault, Data Factory (own runner), plus environment export/import for team consistency.
- Items marked "verify" in the plan are unconfirmed research — check current docs before building on them.
