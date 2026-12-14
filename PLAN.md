# Local Azure Portal — Project Plan (v2)

A self-hosted, Azure-Portal-style web app that runs on one machine from **one small Docker image**.
Pick a service (Cosmos DB, SQL, Storage, Key Vault, Functions, Data Factory…) and the portal
provisions a real local container/instance for it, then gives a portal-like UI to manage it.

Purpose: the owner and their junior developers get **the same local Azure setup**, shareable as an
exportable environment file. Working name: **Local Azure Portal** (rename freely; no Microsoft
logos/trademarks; add "not affiliated with Microsoft" disclaimer).

See `CONTEXT.md` for the full session history, decisions and open questions.

---

## 1. Goals / Non-goals

**Goals**
- One command to start: `docker run -p 8080:8080 -v /var/run/docker.sock:/var/run/docker.sock <image>` (or one-file compose).
- UI copies the real Azure Portal's look and feel: top bar + search, hamburger nav, Home, "Create a resource" marketplace, resource groups, resource blades, breadcrumbs, Essentials panel, notifications, dark/light theme.
- "Create resource" really starts a backing service (container) and shows endpoints, keys, connection strings.
- Provide the **UI that emulators lack**: Cosmos Data Explorer, Storage Explorer, Key Vault browser, Functions app/invoke/log viewer, SQL query editor, Service Bus explorer, Data Factory authoring + monitor.
- **Same settings for everyone**: export/import a whole environment (resource groups, services, settings, optional seed data) as one file so juniors reproduce the owner's setup in one step.
- Light and fast: tiny image, instant startup, small initial JS bundle.
- State persists across restarts (volumes).

**Non-goals (v1)**
- Pixel-perfect copy or reuse of Microsoft proprietary portal code/assets/logos.
- Full ARM/Bicep fidelity or real cloud deployment.
- Services with no feasible local equivalent (Entra ID tenant admin, VNet peering…) — shown as "not available locally" or mocked.

---

## 2. Decisions made (do not re-litigate without reason)

| # | Decision | Reason |
|---|---|---|
| D1 | **Orchestrator image**, not an all-in-one fat image | SQL Server/Cosmos emulator are huge, separately licensed, and can't be multi-instance in one image. Portal pulls sibling containers on demand. |
| D2 | **Backend: Rust (axum + tokio)** | Single static binary, tiny RAM, instant start, ~15–30 MB image. |
| D3 | **Frontend: Vite + React + TypeScript** (NOT Next.js) | Next.js adds a Node runtime and SSR/SEO features a local portal doesn't need. Static SPA embedded in the Rust binary. |
| D4 | **UI kit: Fluent UI React v9** | The real portal's look is Fluent-based; MIT; tree-shakeable. Don't copy Microsoft icon/logo assets. |
| D5 | Docker control via `bollard` crate | Mature Docker Engine API client for Rust. |
| D6 | State in SQLite (`rusqlite` or `sqlx`) in `/data` volume | Zero-config. |
| D7 | Realtime via SSE (WebSocket only where needed) | Simple; axum supports both. |
| D8 | API contract: OpenAPI via `utoipa` → generate TS types for the frontend | Keeps Rust and TS in sync. |
| D9 | Providers are compiled-in plugins (one module per service) | Simplest for v1; runtime plugins later if needed. |

---

## 3. Service catalog and feasibility

| Service | Local backing | Status | Notes |
|---|---|---|---|
| **Storage (Blob/Queue/Table)** — "cloud storage" | **Azurite** (official, OSS, Docker) | Easy | No UI → we build Storage Explorer. |
| **Key Vault** | **Lowkey Vault** (`nagyesta/lowkey-vault`, community, Docker, REST API 7.2–7.5) | Easy-Medium | Test double, NOT secure, not all features. Use official Azure SDKs with vault URL pointed to local (https :8443, credentials checked for presence only). Alternatives: basistheory/azure-keyvault-emulator, jamesgoulddev/azure-keyvault-emulator. We build secrets/keys/certs browser UI. |
| **SQL Server** | `mcr.microsoft.com/mssql/server` | Easy | Real engine. EULA accept + SA password policy; ≥2 GB RAM. We build query editor. |
| **Cosmos DB** | Microsoft Cosmos DB Linux emulator (Docker, gateway :8081; vNext GA) | Medium | Self-signed cert, feature gaps (vNext doesn't cover all auth behaviours). Build our own Data Explorer. |
| **Functions** | Functions Core Tools / language base images (`mcr.microsoft.com/azure-functions/...`) + auto-provisioned Azurite for `AzureWebJobsStorage` | Medium-Hard | No official UI. **Verify** whether base images contain the `func` host; spike first. |
| **Data Factory** | **No emulator exists.** Build our own ADF-compatible runner (see §7) | Hard | Biggest build. Official/OSS only offer partial test tools (see §10). |
| Service Bus | Microsoft Service Bus emulator (Docker; needs SQL Server companion container) | Medium | Companion lifecycle managed as hidden dependency. |
| Event Hubs | Microsoft Event Hubs emulator (Docker; needs Azurite) | Medium | Same. |
| Redis | `redis` | Easy | |
| PostgreSQL / MySQL | `postgres`, `mysql` | Easy | |
| App Configuration | Microsoft App Configuration emulator (OSS) | Easy-Medium | Candidate provider. |
| Data Explorer (Kusto) | Microsoft Kusto emulator (Docker) | Medium | Optional. |
| Event Grid, API Mgmt, others | None | Hard | Custom lightweight impls later / community. |

Prior art (none has a portal UI — this is the gap): Microsoft emulators; LocalStack for Azure (proprietary, preview); Floci AZ (MIT, no UI); miniblue (Go); azlocal (Go); Amber (Python). Study for ARM API shape / optional backends.

---

## 4. Architecture

```
Browser (React SPA, Azure-style shell)
        │  REST + SSE
        ▼
┌──────────────────── portal-core (one Rust binary / image) ───────────────────┐
│  axum API                                                                    │
│  ├─ ARM-style Resource Manager API (/subscriptions/../resourceGroups/..)     │
│  ├─ Resource store (SQLite): subscriptions, RGs, resources, tags, operations │
│  ├─ Provider modules (one per service type)                                  │
│  ├─ Container driver (bollard → Docker Engine; later Podman/K8s)             │
│  ├─ Port/network allocator, key/secret generation                            │
│  ├─ Reverse proxy /proxy/<resource-id>/… (explorers; handles self-signed TLS)│
│  ├─ ADF runner (in-process, Phase 3)                                         │
│  └─ Activity log, notifications, health checker, embedded static frontend    │
└───────────────┬──────────────────────────────────────────────────────────────┘
                │ Docker API
   ┌────────────┼───────────┬─────────────┬──────────────┬───────────────┐
   ▼            ▼           ▼             ▼              ▼               ▼
 cosmos-N    mssql-N    azurite-N     lowkey-N      func-app-N     servicebus-N …
```

- **Hierarchy**: one default local subscription → user resource groups → resources. Resource IDs in ARM format (`/subscriptions/{id}/resourceGroups/{rg}/providers/Microsoft.DocumentDB/databaseAccounts/{name}`) so Azure SDK/CLI compat is possible later.
- **Provider interface** (Rust trait; names illustrative):
  ```
  trait ServiceProvider {
    fn resource_type(&self) -> &str;            // "Microsoft.KeyVault/vaults"
    fn create_schema(&self) -> JsonSchema;      // drives the Create wizard form
    async fn create(&self, req) -> Operation;   // pull image, start container(s), wait healthy
    async fn start/stop/restart/delete(&self, id);
    async fn connection(&self, id) -> ConnectionInfo; // endpoints, keys, conn strings
    async fn health(&self, id) -> Health;
    fn blades(&self) -> Vec<BladeDef>;          // Overview, Keys, Explorer, Logs…
  }
  ```
  Adding a service = one Rust module + its blade components in the frontend.
- **Async operations**: create returns operation id; UI shows "Deployment in progress", notification bell, image-pull progress over SSE.
- **State**: SQLite in `/data`; each resource's data in named Docker volumes; delete asks whether to also delete data.
- **Networking**: dedicated Docker network `localazure`; host ports auto-allocated and shown on Overview/Keys blade; in-portal explorers go through the portal reverse proxy.
- **Environment export/import**: serialise resource groups + resources + settings (+ optional seed data / ADF pipelines / Key Vault entries flagged "dev only") to one JSON/YAML file; import recreates everything. Core feature for team consistency.

---

## 5. Tech stack

| Layer | Choice |
|---|---|
| Backend | Rust, axum, tokio, `bollard`, `rusqlite`/`sqlx`, `serde`, `utoipa`, `rust-embed`, `tracing` |
| Frontend | Vite, React, TypeScript, Fluent UI React v9, TanStack Router + Query, Zustand (if needed) |
| Editors | Monaco (lazy-loaded only when an editor blade opens) — JSON/SQL/JS |
| Pipeline canvas (ADF) | React Flow (xyflow) |
| Tables/lists | virtualized (TanStack Virtual) |
| Packaging | Multi-stage Dockerfile: build web → embed in Rust → scratch/distroless; target 15–30 MB. Plus `docker-compose.yml` |
| Tests | `cargo test` + integration tests with real containers; Vitest; Playwright for UI |

Performance rules: route-level code splitting, lazy Monaco, virtualized tables, SSE not polling, cache with TanStack Query, no heavy icon packs.

---

## 6. UI plan (Azure-Portal-like)

Shell: top bar (search, notifications, settings, account), hamburger left nav (Home, Create a resource, All resources, Resource groups, Favorites, service shortcuts), Home (service tiles, recent resources), **Create a resource** marketplace → wizard generated from `create_schema` (Basics / Advanced / Tags / Review + create), resource blade pattern (left menu, content pane, breadcrumb, toolbar Start/Stop/Restart/Delete/Refresh, Essentials panel), dark/light, toasts/notifications flyout.

Service UIs (value-add over raw emulators):
- **Storage**: containers/blobs browser (upload/download/preview), queues (peek/add/clear), tables, access keys, SAS generator, connection string.
- **Key Vault**: secrets / keys / certificates lists, versions, create/disable/delete, vault URI + "how to point SDK at local" snippet, access policy view (cosmetic).
- **SQL**: server + database create, connection strings, query editor (object tree, run T-SQL, grid), bak export.
- **Cosmos DB**: Data Explorer (db → container → items tree, query editor, create/edit/delete item JSON, indexing/settings, keys), sample data import.
- **Functions**: create function app (.NET isolated, Node, Python, Java, PowerShell), deploy (zip / image / mounted folder), functions list, enable/disable, Code+Test (HTTP invoke, timer manual trigger via admin endpoint), live log stream, app settings, invocation history, host keys; auto-linked Azurite.
- **Data Factory**: Author (pipeline canvas + JSON editor), Manage (linked services, datasets, triggers), Monitor (pipeline runs, activity runs, errors), Debug run. See §7.
- **Service Bus / Event Hubs**: queues/topics/subscriptions, send/peek, dead-letter; hubs/consumer groups, send test events.
- **Redis**, **Postgres/MySQL**: console / key browser / query editor.
- **Monitor-lite**: container CPU/memory/log charts from Docker stats; portal activity log.

---

## 7. Data Factory runner (design sketch)

No emulator exists, so we build one. Goal: **pipelines authored locally use standard ADF JSON** (pipeline, dataset, linked service, trigger definitions) so they can be copied to real ADF.

- Parser/validator for ADF JSON definitions + ADF expression language (`@pipeline().parameters.x`, `@concat()`, `@item()`, etc. — consider porting from/reading Microsoft's `data-factory-testing-framework` for expression semantics).
- Activity executors, in priority order: Set Variable, Append Variable, If Condition, ForEach, Until, Switch, Wait, Fail, Execute Pipeline, Lookup, Get Metadata, Web, Stored Procedure / Script, **Copy** (Blob ⇄ SQL ⇄ Cosmos ⇄ CSV/JSON/Parquet-lite), Delete.
- Linked service connectors map to local resources (Azurite blob, local SQL, local Cosmos, Key Vault references to local Lowkey Vault).
- Triggers: manual, schedule (cron), tumbling window (later), storage-event (via Azurite poll, later).
- Run history in SQLite: pipeline runs, activity runs, inputs/outputs, errors, durations → Monitor blade.
- **Out of scope**: Mapping Data Flows (Spark), self-hosted integration runtime, SSIS, real Azure connectors. Unsupported activities fail with a clear "not supported locally" message.
- Start **after** Functions; run as in-process Rust module (async tasks), not a container.

---

## 8. Phased roadmap

**Phase 0 — Foundation**
- Monorepo scaffold, CI, Dockerfile, embedded static frontend.
- Portal shell: nav, home, resource groups, All resources, notifications.
- Resource store + ARM-style IDs, Docker driver (bollard), async ops, SSE.
- Provider trait + trivial **Redis** provider to prove the loop end to end.

**Phase 1 — Core data + secrets**
- **Storage (Azurite)** + Storage Explorer.
- **Key Vault (Lowkey Vault)** + secrets/keys/certs UI.
- **SQL Server** + query editor.
- **Cosmos DB** + Data Explorer.
- Create wizard from schemas; keys/connection strings; start/stop/delete; volumes.
- **Environment export/import v1.**

**Phase 2 — Compute & messaging**
- **Functions** provider (all runtimes), deploy, invoke/test, logs, settings.
- Service Bus + Event Hubs (+ explorers). Postgres/MySQL. App Configuration.

**Phase 3 — Data Factory & breadth**
- **ADF runner** + Author/Manage/Monitor UI.
- Kusto, Event Grid, Monitor-lite metrics, tags, locks, favorites, "stack templates" (e.g. Functions + Cosmos + Storage + Key Vault pre-wired).
- Optional ARM-compatible REST surface so `az` CLI / Terraform / Bicep / SDKs can target the local portal (large; scope after v1).

**Phase 4 — Hardening**
- Optional auth (single local admin, localhost-only default), Docker-socket safety docs, resource quotas, image pinning/update checker, offline mode (pre-pulled images), docs, installers (Docker Desktop extension idea).

---

## 9. Risks & mitigations

| Risk | Mitigation |
|---|---|
| Docker socket = host root-equivalent | Bind 127.0.0.1 by default; document; consider rootless Podman driver |
| Licensing: SQL Server EULA (Developer edition dev-only), Cosmos/Service Bus/Event Hubs emulator EULAs | Never redistribute; pull from registries on user request; EULA checkbox in wizard |
| Cosmos emulator gaps | "Emulator limitations" banner; compatibility matrix doc |
| Lowkey Vault is a fake: no real security, partial features | Clear "dev only" banner; never store real secrets; compatibility matrix |
| Service Bus / Event Hubs need companion containers | Provider manages companions as hidden dependencies |
| Functions: official image may not include `func` host (verify) | **Spike first**; fall back to building own runtime images per language |
| ARM/Apple Silicon: some emulators amd64-only (verify) | Detect arch, warn, QEMU/Rosetta |
| Data Factory runner scope explosion | Strict activity priority list; unsupported → explicit error; no Data Flows |
| "All services" scope creep | Phase gating; provider modules let others contribute |
| Rust slower to write than Node; compile times | Keep providers thin (mostly Docker + config); use cargo-watch / sccache |
| Trademark/branding | Neutral name, no MS logos/icons, disclaimer |
| RAM usage (SQL ≥2 GB etc.) | Show estimates in wizard; easy stop/start |

---

## 10. Sources (from research this session)

- Cosmos DB Linux emulator: https://learn.microsoft.com/azure/cosmos-db/emulator-linux
- Service Bus emulator: https://learn.microsoft.com/en-us/azure/service-bus-messaging/test-locally-with-service-bus-emulator
- Event Hubs emulator: https://learn.microsoft.com/en-us/azure/event-hubs/test-locally-with-event-hub-emulator
- Azurite: https://learn.microsoft.com/azure/storage/common/storage-use-azurite
- Functions Core Tools: https://learn.microsoft.com/azure/azure-functions/functions-core-tools-reference
- Functions container concepts: https://learn.microsoft.com/azure/azure-functions/container-concepts
- Lowkey Vault: https://github.com/nagyesta/lowkey-vault , https://hub.docker.com/r/nagyesta/lowkey-vault
- Other Key Vault emulators: https://hub.docker.com/r/basistheory/azure-keyvault-emulator , https://hub.docker.com/r/jamesgoulddev/azure-keyvault-emulator
- Data Factory Testing Framework (expression/pipeline unit tests, not an emulator): https://github.com/microsoft/data-factory-testing-framework
- Azure.DataFactory.LocalEnvironment (custom .NET activity debugging): https://www.Github.com/gbrueckl/Azure.DataFactory.LocalEnvironment
- App Configuration emulator: https://learn.microsoft.com/en-my/azure/azure-app-configuration/emulator-overview
- Kusto emulator: https://learn.microsoft.com/en-us/azure/data-explorer/kusto-emulator-overview
- Floci AZ: https://github.com/floci-io/floci-az
- LocalStack for Azure: https://www.localstack.cloud/localstack-for-azure

Search results were from this session and some were thin; items marked "verify" must be checked against current docs before building.

---

## 11. First spikes (do these before big building)

1. **Spike A — Functions host in a container**: cleanest way to run a Functions app with HTTP trigger + admin endpoints (`/admin/functions`, `/admin/host/status`) and log streaming. Riskiest, most wanted.
2. **Spike B — Cosmos emulator via bollard**: start/stop, health wait, read keys/endpoint, call REST for a Data Explorer prototype (self-signed cert through our proxy).
3. **Spike C — Lowkey Vault via bollard**: start, TLS handling, call REST (list/create secrets) through the proxy; confirm Azure SDK works against it.
4. **Spike D — Portal shell**: Fluent v9 layout (nav + blade pattern) with mock data; measure bundle size.
5. Scaffold monorepo + provider trait; implement Redis → Storage → Key Vault → Cosmos → SQL.

---

## 12. Repo layout

```
local-azure-portal/
├─ PLAN.md  CONTEXT.md  CLAUDE.md  README.md
├─ docs/                    # architecture notes, provider guide, compatibility matrix
├─ crates/
│  ├─ portal-server/        # axum app, API, proxy, static embed
│  ├─ portal-core/          # resource model, store (SQLite), ARM ids, operations
│  ├─ docker-driver/        # bollard wrapper, network/port allocator
│  ├─ providers/            # redis, storage, keyvault, sql, cosmos, functions, servicebus, eventhubs, …
│  └─ adf-runner/           # Data Factory pipeline runner (Phase 3)
├─ web/                     # Vite + React + TS + Fluent v9 (shell + blades per service)
├─ Dockerfile
└─ docker-compose.yml
```

Open questions are tracked in `CONTEXT.md`.
