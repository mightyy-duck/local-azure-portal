# CONTEXT — Session handoff (read this first in a new session)

Created: 2026-12-14. Written at the end of the planning session so nothing is lost.
Status (updated 2026-12-14, session 2): **Phase 0 + Phase 1 implemented and tested** (see §8). Phase 2 (Functions, Service Bus, Event Hubs, Postgres/MySQL, App Configuration) and Phase 3 (Data Factory runner) are NOT started.

## 1. The owner's original request (paraphrased, nothing dropped)
- Wants a web app that is **like the real Azure Portal**.
- Inspired by the **Cosmos DB emulator**: run everything on a local device from **one image** (Cosmos, Microsoft SQL, Azure Functions…).
- The web app is a **portal core**: the user selects the service they need (e.g. Cosmos DB) and the app **provides a new container / instance** of it. If the user needs Azure Functions, the app provides it too.
- Knows Azure Functions locally has **no UI** and **also wants that UI**.
- Portal should look like the real one and include **as many services as are possible on a local device**.
- Asked for research on the internet and a written plan, created in a new project directory.

## 2. Follow-up requirements (later in the session)
- Wants **light weight and fast UI**; asked about **Rust or Next.js with TypeScript**; UI should **copy the real portal**. → Decision: Rust backend + Vite/React/TS frontend (not Next.js). See D2–D4 in `PLAN.md`.
- Purpose: the owner and their **junior developers need the same local setup/settings** → environment export/import feature (core).
- **Must-have services**: cloud storage (Azure Storage), **Key Vault**, **Azure Data Factory**. ("I really need that.")
- Asked that the plan include everything needed and that this session's info be preserved because they will leave this session and start developing in the project.

## 3. Decisions (see PLAN.md §2 for the table)
- Orchestrator image (portal pulls sibling containers via Docker socket), not an all-in-one fat image.
- Rust (axum, tokio, bollard, SQLite, utoipa, rust-embed) backend; Vite + React + TS + Fluent UI v9 frontend; TanStack Router/Query; Monaco lazy-loaded; React Flow for ADF canvas.
- Providers = compiled-in Rust modules implementing a `ServiceProvider` trait; Create wizard generated from each provider's JSON schema.
- Key Vault via **Lowkey Vault** (community emulator). Storage via **Azurite**. Data Factory via **our own runner** (no emulator exists).
- Roadmap order: Phase 0 foundation + Redis → Phase 1 Storage, Key Vault, SQL, Cosmos, env export/import → Phase 2 Functions, Service Bus, Event Hubs, Postgres/MySQL, App Config → Phase 3 Data Factory runner + extras → Phase 4 hardening.
  - (The owner stressed Key Vault and Data Factory; Key Vault is in Phase 1, Data Factory is Phase 3 but should start right after Functions. Re-prioritise with the owner if Data Factory is more urgent.)

## 4. Key research findings (verify before relying; search results were partly thin)
- Cosmos DB: Microsoft Linux emulator in Docker (gateway :8081), vNext emulator reported GA; doesn't cover all auth behaviour.
- Service Bus emulator needs a SQL Server container; Event Hubs emulator needs Azurite.
- Azurite: official OSS emulator for Blob/Queue/Table; no UI.
- Functions: Core Tools + language-specific base images (`mcr.microsoft.com/azure-functions/<lang>`). **Unverified**: whether images include the `func` host; one forum report suggested `/functions_debugging_cli/func` missing. In-process model support ends 2026-11-10 → use isolated worker models.
- Key Vault: no official emulator. Lowkey Vault (`nagyesta/lowkey-vault`, docker run -p 8443:8443, API 7.2 / partly 7.3–7.5, creds required but ignored, NOT secure, not full feature set). Alternatives: basistheory and jamesgoulddev emulators.
- Data Factory: **no emulator found**. Only Microsoft's `data-factory-testing-framework` (unit tests/expression eval) and `Azure.DataFactory.LocalEnvironment` (debug custom .NET activities). Real end-to-end runs need real ADF.
- No open-source Azure Portal UI clone exists; third-party API emulators (Floci AZ, miniblue, azlocal, Amber, LocalStack for Azure) have no portal UI. Our gap.
- Also available: App Configuration emulator (OSS), Kusto emulator (Docker).

## 5a. Owner answers (2026-12-14, session 2) — these supersede the open questions below
1. Host OS: **Windows + macOS + Linux** (incl. Apple Silicon → arch detection / amd64-only emulator handling is required, not optional).
2. **Private/internal** for now; no license chosen.
3. **ARM REST surface (az CLI / SDK / Terraform) is a v1 goal** (changes the earlier "later" plan: Phase 0/1 must expose ARM-style endpoints, api-versions, async operation headers).
4. Service order: **keep current** (Redis → Storage → Key Vault → Cosmos → SQL → Functions → Data Factory).
5. ADF day-to-day scope: **Copy (Blob/SQL/CSV/JSON), control flow, Stored Procedure/Script, Lookup/Get Metadata/Web**.
6. Real secrets **sometimes** go into Key Vault → Lowkey Vault is not secure; need a mitigation (see 5b).

## 5b. New open items created by those answers
- ARM v1 scope: which resource types/api-versions first? Does `az`/Terraform need to authenticate (fake token endpoint)? Re-plan Phase 0/1 and its size.
- Real secrets: choose encrypt-at-rest for the Key Vault data volume, exclude secrets from env export by default (or encrypt the export with a passphrase), or warn-only.
- Cross-platform: Docker socket path differs on Windows (named pipe) / Mac / Linux; test matrix and amd64-only emulators on Apple Silicon.

## 5. Open questions for the owner (original list; answered in 5a)
1. Primary host OS (Windows + Docker Desktop assumed — the dev machine is Windows 11 — confirm juniors' OSes; affects Docker socket mount and image arch).
2. Open source (which license) or private/internal project?
3. Should Azure CLI / SDK / Terraform compatibility (ARM REST surface) be a v1 goal or later? (Current plan: later.)
4. Confirm first services to ship (current plan: Redis proof → Storage → Key Vault → Cosmos → SQL → Functions → Data Factory).
5. Data Factory scope: which activities and connectors do they actually use day-to-day? (Determines the runner's priority list.)
6. Does the team need real secrets handling? (Lowkey Vault is dev-only; confirm no production secrets go into it.)

## 6. Working notes / preferences observed
- Owner prefers a concrete recommendation over a survey of options.
- Owner's machine: Windows 11, shell PowerShell/Git Bash; project lives in `Documents/Coding/local-azure-portal/`.
- No git repo initialised yet. Initialise one when scaffolding.

## 7. Suggested first actions in the new session
1. `git init`, create the monorepo layout from `PLAN.md` §12.
2. Run the spikes in `PLAN.md` §11 (A: Functions host, B: Cosmos via bollard, C: Lowkey Vault via bollard, D: Fluent shell + bundle size).
3. Implement the provider trait + Redis provider end to end (create → container → health → Overview blade).
4. Then Storage → Key Vault → Cosmos → SQL, then environment export/import.

## 8. Session 2 build log (Phase 0 + Phase 1) — read this before continuing

Owner authorised autonomous work through Phase 1: decide, test after each feature, commit locally. Critical issues -> wait for owner.

**Built (all committed locally in git; each has tests):**
- `crates/portal-core`: ARM ids, models, SQLite store (resource groups, resources, operations, settings). Unit tests.
- `crates/docker-driver`: bollard wrapper (network, pull, run, start/stop/remove, volumes, logs, readiness probe). Images with no tag default to `:latest` (Docker otherwise pulls EVERY tag).
- `crates/providers`: `ServiceProvider` trait (`prepare`, `containers`, `ready_port`, `post_start`, `connection`, `data`), `Manager` (lifecycle, SSE events, reconcile on startup), providers: Redis, Storage (Azurite), Key Vault (Lowkey Vault), SQL Server, Cosmos DB (vNext emulator), environment export/import.
- `crates/portal-server`: axum. ARM-style API (`/subscriptions/{id}/resourcegroups/...`, case-insensitive fixed segments, `Azure-AsyncOperation` header, `x-ms-request-id`), data-plane route `.../{name}/data/{*rest}` -> `provider.data()`, `/api/*` helpers, SSE `/api/events`, embedded SPA (rust-embed).
- `web/`: Vite + React + TS + Fluent v9 + TanStack Router/Query. Shell, Home, Marketplace, schema-driven Create wizard, Resource blade (Overview/Connection/Logs + per-service blades), Resource groups, Activity log, Environment page. Blades: Storage browser, Key Vault explorer, SQL query editor, Cosmos Data Explorer. Initial JS ~225 KB gzip; blades lazy-loaded.
- `Dockerfile` + `docker-compose.yml` (orchestrator image, distroless runtime).
- Tests: `cargo test --workspace` runs unit + API tests; e2e tests (`tests/*_e2e.rs`) need Docker and pull images (redis, azurite, lowkey-vault, mssql ~1.5 GB, cosmos ~1.6 GB). They skip if Docker is down.

**Decisions made autonomously (revisit if you disagree):**
1. Real secrets (answer 6 = "sometimes"): environment export EXCLUDES secrets by default; `includeSecrets` needs a passphrase (>= 8 chars) and encrypts them with AES-256-GCM (PBKDF2-SHA256, 200k rounds). Key Vault *contents* are NOT exported. Key Vault blade shows a "dev only, unencrypted volume" warning. Lowkey Vault persists via its JSON export file in the volume (plaintext).
2. ARM as v1 goal (answer 3): implemented an ARM-style REST surface + discovery (`/providers`, `/tenants`, `/metadata/endpoints`, fake OAuth token endpoint). This is "ARM-lite": enough for REST clients/curl. NOT verified against `az` CLI, Azure SDK management clients, or Terraform; resource property schemas are our own, not the real ARM schemas. Treat full `az`/Terraform compatibility as an open work item (needs cloud registration via `az cloud register`, per-type api-versions and property shapes).
3. Cosmos: vNext emulator (HTTP default, no auth enforced; HTTPS selectable for .NET/Java SDKs). Gateway/explorer ports are published host==container because the gateway advertises its own URL. Same for Lowkey Vault (vault URI is `https://localhost:<port>`).
4. SQL Server is amd64-only (`platform: linux/amd64`); on Apple Silicon it needs Rosetta/QEMU. Other emulators publish arm64 tags (Lowkey Vault, Cosmos vNext, Azurite, Redis).
5. When the portal itself runs in Docker (`PORTAL_IN_DOCKER=1`) it joins the `localazure` network and reaches resources by container name (`providers::net`), otherwise via 127.0.0.1 published ports.
6. Query editors are plain textareas for now (Monaco still planned, lazy-loaded) and result grids are not virtualized yet.

**Known gaps / next steps**
- Monaco + virtualized tables; blob listing pagination; Key Vault/Cosmos seed data in environment export.
- Verify `az`/SDK/Terraform against the ARM surface (see decision 2).
- Windows/macOS/Linux test matrix (only Windows 11 + Docker Desktop was tested).
- Phase 2: Functions (spike A still open: does the base image contain the `func` host?), Service Bus, Event Hubs, Postgres/MySQL, App Configuration. Phase 3: Data Factory runner (scope in 5a).
- SQL password is generated per machine; SA connection strings differ between teammates unless secrets are included in the export.

## 9. Low-spec work (2026-12-14, owner rule: support 8-16 GB machines)
- Idle auto-stop: `PORTAL_IDLE_STOP_MINUTES` (default 30, 0 = off). Reaper checks every 60 s; a resource is idle when the portal hasn't touched it and its container network traffic grew < 64 KB since the last tick. Data stays in volumes.
- Start on demand: data-plane calls and the Cosmos explorer proxy call `Manager::ensure_running`. Direct SDK/TCP connections do NOT auto-start (needs the planned gateway on a stable port).
- Memory caps (new containers only): cosmos 1024 MB, key vault 768, redis 192 (+maxmemory 128mb), sql 2048 (+MSSQL_MEMORY_LIMIT_MB=1024), azurite 256.
- DONE 2026-12-14: Home page memory budget card (estimated RAM of running resources vs Docker's memory from `/api/health` `dockerMemoryMb`) and a Create-wizard warning when the new resource would push past 70%. Not enforced, only shown.
- TODO: start imported/sample environments stopped; per-service-type Docker Desktop grouping + data-preserving recreate migration of old containers; host-based gateway (stable port) spike.

## 10. Phase 1 closed, Phase 2 started (2026-12-14)
**Phase 1 gaps closed:** Redis console/key browser/metrics; Key Vault enable/disable/expiry/deleted items; Storage key2 + regenerate (container recreated gracefully, data kept), account SAS generator, blob properties/metadata, container access level; SQL ODBC string + backup/restore (files in /var/opt/mssql/backup); tag editing (resources + groups); per-resource Activity log; memory budget. Parity table: `docs/PHASE1-PARITY.md`.
**ARM vs the official Azure JS SDK (`tools/sdk-compat/check.mjs`, run it after ARM changes):** resource group CRUD/exists (HEAD -> 204/404), Storage create/listKeys/regenerateKey/list/delete, Key Vault create/get/delete all work. Storage `listKeys` returns the real `keys:[{keyName,value,permissions}]` shape (web `normConn` converts back to a map); `properties.primaryEndpoints` and Key Vault `sku/tenantId/vaultUri` are synthesized in `res_json`. POST actions tolerate empty bodies with a JSON content-type. NOT verified: `az` CLI, Terraform (not installed on the dev machine).
**Phase 2 / Functions (Spike A resolved):** the official `mcr.microsoft.com/azure-functions/{node,python,dotnet-isolated,java,powershell}:4-*` images contain the host. Mount code at /home/site/wwwroot (named volume), seed `/azure-functions-host/Secrets/host.json` with our own master key (the env var `AzureWebJobsSecretStorePath` is NOT honoured), then `x-functions-key: <master>` unlocks `/admin/functions`, `/admin/host/status`, `/admin/host/keys`, `POST /admin/functions/{name}` (202) and `/admin/host/restart`. Measured: ready ~6 s, 73-77 MiB idle (node), image ~617 MB. HTTP-only apps work with empty `AzureWebJobsStorage`; queue/timer/blob triggers need a Storage account: set `AzureWebJobsStorage` to the Storage "connection string (internal, for containers)" (verified end to end in `functions_storage_e2e`, host.json needs `extensions.queues.messageEncoding=none` for plain-text messages).
- Provider `Microsoft.Web/sites` (`providers/src/functions.rs`): data paths `status`, `functions`, `invoke`, `files`, `file` (GET/PUT), `deploy` (zip overlay), `settings`; ARM action `configure` (app settings -> recreate container, volume kept) via new trait methods `configure` and `needs_running` (file browsing/deploy don't start a stopped app). `Manager::recreate` is shared with key regeneration. Driver gained `ContainerSpec.files`, `put_files`, `get_files`.
- UI blades: Functions (list + Code+Test), Code & deploy (file list, textarea editor, HTTP template for node/python, zip upload), Configuration (app settings). Editor is a plain textarea (Monaco still planned, lazy).
- Known limits / next: no timer/queue "Run now" UX beyond the admin invoke; no invocation history; no function keys management UI; no auto-link of a Storage account in the wizard; file listing downloads the whole wwwroot tar (large node_modules slows it; consider `ls` via exec); the app URL on its own port does not auto-start a stopped app (only portal data calls do).
- Remaining Phase 2 per PLAN: Service Bus + Event Hubs (heavy: companion containers + EULAs, conflicts with low-spec, decide), Postgres/MySQL (light), App Configuration. Owner's service order puts Data Factory next (plan has it in Phase 3).

## 11. App Service + Container Registry request (2026-12-15) — PLAN ONLY, not built
Owner wants App Service + ACR; was OK with "pretend upload to C:/images/<abc>" only if no correct way exists. A correct way exists: run CNCF `registry:2` (arm64-native) as the ACR data plane so real `docker push` works. Full proposal, build order and 4 open decisions are in `PLAN.md` §13 — **get owner answers before building.**
Also this session: Functions/SQL images are amd64-only (now pulled/created with `linux/amd64`; emulated on Apple Silicon / Windows ARM — untested on Windows ARM); collapsible sidebars (Shell + resource blade); **Traffic shaper** (`providers/src/chaos.rs`, `/api/traffic`, `web/src/pages/Traffic.tsx`) — TCP proxy with latency/bandwidth/refuse/503/hang/cut, verified against Azurite; only the main port of a resource is shaped.

## 12. Dynamic CPU-architecture handling (2026-12-15)
`DockerHost::resolve_platform(image, forced)` (docker-driver) runs before every pull in `Manager::provision`: reads the image's platforms (local image, else registry via `/distribution`), compares with the Docker engine arch, and returns native (no flag) -> else amd64/arm64 under emulation (progress message says so) -> else a clear error. No per-service hardcoding any more (`ContainerSpec.platform` is only an explicit override). Verified on macOS arm64: Functions (amd64-only) pulls as amd64 and runs. Not verified: Windows ARM (QEMU), SQL Server under emulation, offline/private registries (falls back to Docker's default).


## 13. App Service + Registry + simulated Entra + Easy Auth (2026-12-18) — BUILT
Owner answers: offline/local first (real `registry:2`, pulled once), no registry auth for now (full access; IAM later), App Service = Linux container apps only, no hidden default registry (decided by Claude). Steps 1-5 of PLAN §14 are implemented and tested (see the build log at the end of PLAN.md). Run tests: `cargo test --workspace` plus the e2e files `registry_e2e`, `webapp_e2e`, `easyauth_e2e`, `entra_api`. Note `cargo build -p providers` alone fails (pre-existing tokio feature issue); build the workspace.
Gaps to remember: environment export/import does NOT yet include app registrations/users/secrets (stored in the settings table `entra.*`); Easy Auth proxy lives in the portal process (port reconcile every 2 s).

### 13a. UI parity work after the build (2026-12-18, from owner screenshots of the real portal)
- Registry pages (overview, repositories, repository, tag) mirror the real ACR. App registrations list + detail pages mirror the real Entra pages (soft delete/restore, deactivate, per-platform redirect URIs, secrets with description/expiry, manifest, app roles, expose an API). Global search dropdown with history/recent services/recent resources.
- App Service and Function App are two services in the UI over one backend type (`Microsoft.Web/sites`, split by `properties.kind`; see `web/src/services.ts`). Web app pages follow the real Web App blade (menu groups, Environment variables, Deployment Center with Edit container, Log stream); unsupported pages say "not simulated". Web apps accept `startupCommand` (run with `sh -c`).
- Sidebar menus use lucide icons (`web/src/menuIcons.tsx`) and full-width rows with hover. Traffic shaper layout fixed. Icons for App Service, Environments and Certificates are in `web/public/icons/azure/` (az-icons.com, owner-approved).
- `examples/bun-webapp` is a Bun "Notes" app with a UI that stores notes in the portal's Cosmos emulator; `deploy.sh` creates registry + Cosmos + App Service, builds/pushes, wires app settings and checks the connection (idempotent; asks for the Cosmos EULA). Apps reach Cosmos by container name on the `localazure` network (the emulator advertises `localhost`, so the SDK uses `enableEndpointDiscovery: false`).
- Known gaps: environment export/import skips app registrations/users/secrets; Easy Auth is off when the portal runs in Docker and not available for Function Apps; resource lists label every `Microsoft.Web/sites` resource "App Service"; registry Settings/Services/Policies/Monitoring menus are not built; MSAL/az/Terraform not tested against the Entra endpoints.
- Docker hygiene: the e2e tests leave `localhost:<port>/team/*` image tags; remove with `docker images | grep team/ | ...` when needed.

