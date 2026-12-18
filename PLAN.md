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
- **Container Registry + App Service (container apps)** — see §13 (proposed, owner to approve before build).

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

---

## 13. App Service + Container Registry (PROPOSED 2026-12-15 — not built; owner approves first)

**Owner request:** add *App Service* and *Azure Container Registry (ACR)* so an app image can be stored in "ACR" and run by App Service. Faking the upload (e.g. copy to `C:/images/<abc>` and say "uploaded") only if there is no real way.

**Finding: there is a real way, no pretending needed.** ACR is, at the data plane, a standard OCI/Docker Registry v2 server. The CNCF Distribution image (`registry:2`, multi-arch incl. arm64 — checked 2026-12-15, ~10-30 MB RAM idle) speaks the same protocol, so `docker push/pull`, `podman`, `crane`, CI pipelines work unchanged against it. Docker treats `localhost:<port>` registries as allowed over plain HTTP, so no TLS setup is needed on the host. Only the ARM/management layer and `az acr login` (Entra tokens) are ours to emulate.

### 13.1 Container Registry (`Microsoft.ContainerRegistry/registries`)
- **Backend:** one `registry:2` container per registry resource (named volume for layers, memory cap ~128 MB, stopped when idle like the others; start on demand). Registry delete API enabled (`REGISTRY_STORAGE_DELETE_ENABLED=true`).
- **Resource shape:** `properties.loginServer = localhost:<port>` (real ACR is `<name>.azurecr.io`; optional later: map `<name>.azurecr.localhost` — `*.localhost` resolves to loopback in browsers/Docker, still plain HTTP), `adminUserEnabled`, `sku` (Basic/Standard/Premium: cosmetic). Admin user: `htpasswd` basic auth (registry `auth: htpasswd`) with generated username=name and two passwords (like ACR `listCredentials`, `regenerateCredential`). Anonymous pull optional toggle. When adminUser is off → no auth (simplest local default; decide).
- **UI blades:** Repositories → tags (via `/v2/_catalog`, `/v2/<repo>/tags/list`, manifest digest/size/created/platform); delete tag/repo; Access keys (admin creds + copy `docker login` / `docker push` commands); **Upload image** (below); Overview with quick-start commands.
- **Getting an image in ("the upload"):**
  1. *Real push from the host:* `docker tag myapp localhost:PORT/myapp:v1 && docker push localhost:PORT/myapp:v1` (blade shows the exact commands).
  2. *Upload an image archive in the UI* (`docker save` tar / OCI tar): portal runs `load` against the Docker engine, retags, pushes to the registry. Works regardless of OS paths; no `C:/images` folder needed.
  3. *Import from a local image already in Docker* (dropdown of local images, like `az acr import`): retag + push.
  4. *Build from a zip/Dockerfile* (ACR Tasks "quick build" equivalent): `docker build` then push. Nice-to-have, Phase 2b.
- **Fallback, only if the owner still wants it:** a watch-folder import (`PORTAL_IMAGES_DIR`, e.g. `C:/images/<abc>.tar`) that auto-loads+pushes. Not needed for correctness; can be added in an hour. The portal must be given the folder as a bind mount when it runs in Docker (Windows path mapping caveat).

### 13.2 App Service (container web apps) (`Microsoft.Web/sites`, kind `app,linux,container`)
- **Reuses the existing `Microsoft.Web/sites` provider** (today = Functions). Kind selects behaviour: `functionapp` (current), `app,linux,container` (new). Keep one provider so ARM paths/SDK compatibility match real Azure.
- **Runs the image from an ACR resource:** `siteConfig.linuxFxVersion = "DOCKER|<loginServer>/<repo>:<tag>"`, or a picker in the wizard/blade listing repositories of registries in the portal. Container gets `WEBSITES_PORT` (default 80; app listens on that), app settings as env vars (existing `configure`), RAM cap (default 512 MB; setting shown in the budget).
- **Pulling from the local registry:** the portal itself pulls the image (it already has the Docker engine) with the registry's admin credentials, then creates the container from the local image — App Service containers never need to reach the registry themselves.
- **Lifecycle:** auto-stop on idle and start on demand exactly like other services; "redeploy / restart" re-pulls the tag; optional "continuous deployment" = re-create container when a push to the linked tag is seen (registry notifications webhook → portal; verify) — Phase 2b.
- **Not in v1:** Windows containers, built-in runtime stacks (Node/Python/.NET "code deploy" non-container), deployment slots, autoscale, custom domains/TLS, VNet integration, Easy Auth. Built-in runtime "code" web apps could reuse the Functions-style volume + a runtime image later (verify demand).
- **Blades:** Overview (URL, state), Deployment center (pick registry/repo/tag, redeploy, history), Configuration (app settings, port, startup command), Log stream (container logs, SSE), Console (docker exec, later).

### 13.3 Architecture / low-spec notes
- ~+40 MB RAM when both are running (registry ~15–30, app depends on image); both start stopped and on demand. Registry image ~25 MB. Budget panel shows both.
- **CPU architecture (Windows 11 ARM / Apple Silicon):** `registry:2` is native arm64. *User images are whatever the user built*: an amd64 image on an arm64 host runs under emulation (slow); an arm64 image on an amd64 host won't start. Plan: read the image's platform on import and show a warning/"runs emulated" badge; create the container with the matching `platform`; encourage multi-arch (`docker buildx build --platform linux/amd64,linux/arm64`).
- **Ports/URLs:** each registry and app has a host port like the others; real-world hostnames (`<app>.azurewebsites.net`, `<reg>.azurecr.io`) are not resolvable locally — show `localhost:<port>` URLs; optionally offer a hosts/DNS helper later.
- **Environment export/import:** registries export metadata + (optional) images as OCI tar (can be big → opt-in, off by default); apps export config + image reference. Import re-creates stopped.

### 13.4 ARM / SDK / CLI compatibility (verify before promising)
- ACR ARM: `registries` PUT/GET/list/delete, `listCredentials`, `regenerateCredential` — implementable in `arm.rs` like Storage/Key Vault; check with `tools/sdk-compat` (`@azure/arm-containerregistry`).
- `az acr login` needs the registry to accept an Entra-token exchange (`/oauth2/exchange`) — **not supported** (verify); use `docker login -u <admin> -p <pwd> localhost:PORT` (admin user) instead. `az acr build` / ACR Tasks: not supported (use blade upload/build).
- Web ARM: extend existing `Microsoft.Web/sites` shape with `siteConfig.linuxFxVersion`, `defaultHostName`, app settings (`config/appsettings/list` already partly there for Functions — verify).

### 13.5 Proposed build order (≈ 3 small steps, each demoable)
1. `Microsoft.ContainerRegistry/registries` provider (+ catalog/icon, create wizard, repositories blade, access keys, push-commands). Demo: real `docker push` then see it in the UI.
2. Upload/import: image-archive upload, import-from-local-Docker; platform detection + emulation badge.
3. App Service container app: wizard kind switch, registry/repo/tag picker, pull+run, port setting, logs, redeploy. Demo: push → create app → open URL.
4. (2b) build-from-zip, redeploy-on-push, watch-folder import, `<name>.azurecr.localhost` naming.

### 13.6 Open decisions for the owner
1. Is "real registry + real `docker push`" acceptable instead of the pretend C:/images upload? (Recommended: yes; keep the watch-folder only as an optional convenience.)
2. Registry auth: no-auth by default for simplicity, or admin-user (htpasswd) on by default like real ACR?
3. App Service v1 = **container apps only** (Linux), with code-deploy runtimes later? (Recommended.)
4. Should one shared registry exist by default ("portal registry") so apps can be created without making an ACR first?

---

## 14. App Service + App Registration + Easy Auth (DRAFT 2026-12-18 — extends §13; owner to confirm)


### Where we are (local-azure-portal)
- Phase 0 and Phase 1 are done and tested: Redis, Storage, Key Vault, SQL, Cosmos, and env export/import.
- Phase 2 has started. Functions is done (`Microsoft.Web/sites`, kind `functionapp`).
- Also done: low-spec work, traffic shaper, arch detection, and ARM-lite checked against the JS SDK.
- Not started: Service Bus, Event Hubs, Postgres/MySQL, App Config, Data Factory runner.
- PLAN §13 (App Service + ACR) is only a proposal. No code exists yet, and the 4 open decisions are unanswered.
- Easy Auth is listed there as "not in v1". Today the OAuth token endpoint is a fake that returns a static string.

### Your confirmation, restated
- Yes: App Service becomes a real provider like the others (container, ARM id, blades, export/import).
- Add a simulated Entra ID: app registrations, a login callback, and Easy Auth in front of the app.
- No real IAM. Tokens and claims should look like real Azure, and nothing is truly secured.

### Decisions I'm proposing (please confirm or change)
1. App Service v1 runs Linux container apps only. Code-deploy runtimes come later.
2. ACR is a real `registry:2`, so a real `docker push` works. No fake C:/images upload.
3. Registry auth is admin-user on by default, as in real ACR.
4. Easy Auth is done as a reverse proxy in portal-core, not inside the app container.
5. Entra is simulated in-process. There's no extra container and RAM stays near zero.

### Step 1: Container Registry (PLAN §13.1)
- `Microsoft.ContainerRegistry/registries` provider on `registry:2`, with a memory cap and idle auto-stop.
- Blades: repositories and tags, access keys, quick-start push commands.
- Check it against `@azure/arm-containerregistry` using `tools/sdk-compat`.

### Step 2: App Service container apps (PLAN §13.2)
- Extend `Microsoft.Web/sites` with kind `app,linux,container`.
- Image comes from `linuxFxVersion` (`DOCKER|<registry>/<repo>:<tag>`). The portal pulls it and runs it with `WEBSITES_PORT`.
- Blades: Overview, Deployment center, Configuration, Log stream.
- Add an App Service plan resource, cosmetic only, for SKU and RAM budget.

### Step 3: Simulated Entra ID (new core module)
- One local tenant with a fixed tenant id and RSA signing keys, generated once and stored in SQLite.
- Real-shaped endpoints:
  - `/{tenant}/v2.0/.well-known/openid-configuration`
  - `/discovery/v2.0/keys` (JWKS)
  - `/oauth2/v2.0/authorize`
  - `/oauth2/v2.0/token`
  - `/oauth2/v2.0/logout`
- Flows: auth code with PKCE, client credentials, refresh token, implicit/id_token.
- Local users and groups are seeded, and the login page is a simple "pick a user" page.
- Claims match the real v2 shape: `aud`, `iss`, `tid`, `oid`, `sub`, `preferred_username`, `name`, `roles`, `scp`, `groups`, `ver`, `azp`, `iat/nbf/exp`.
- Replace the current fake token endpoint with this. ARM/CLI keep working with the same bearer shape.

### Step 4: App registrations
- New resource type with a blade UI like "Microsoft Entra ID, App registrations".
- Fields: client id, redirect URIs (callback), client secrets, app roles, exposed scopes, and implicit grant toggles.
- Optional per-app user assignment, so login can be refused ("assignment required").
- Included in env export/import. Secrets are excluded unless a passphrase is set.

### Step 5: Easy Auth on App Service
- An `authsettingsV2` config blade, shaped like the real ARM config.
- Settings: identity provider (Microsoft), client id/secret, issuer URL, require auth or allow anonymous, unauthenticated action (redirect 302 or 401), allowed audiences.
- The portal proxy sits in front of the app and handles the real Easy Auth endpoints:
  - `/.auth/login/aad`
  - `/.auth/login/aad/callback`
  - `/.auth/logout`
  - `/.auth/me`
  - `/.auth/refresh`
- It sets the `AppServiceAuthSession` cookie and injects headers into the app:
  - `X-MS-CLIENT-PRINCIPAL`
  - `X-MS-CLIENT-PRINCIPAL-ID`
  - `X-MS-CLIENT-PRINCIPAL-NAME`
  - `X-MS-CLIENT-PRINCIPAL-IDP`
  - `X-MS-TOKEN-AAD-ID-TOKEN`
  - `X-MS-TOKEN-AAD-ACCESS-TOKEN`
- Functions apps get the same Easy Auth, so one proxy serves both kinds.

### Step 6: Wiring, testing, docs
- App Service wizard: a "Create app registration automatically" checkbox that sets the callback to the app URL + `/.auth/login/aad/callback`.
- Env export/import covers registrations, auth config, and the app image reference.
- Tests: unit tests for JWT/claims and PKCE, plus e2e where a sample container app requires login.
- Verify the tokens with a standard JWT library and with MSAL against the local authority.
- Update PLAN §13, CONTEXT, and a parity doc, and record the owner decisions.

### Open questions for you
- Should the sample login page support multiple users and groups, or a single admin?
- Do you want `<name>.azurewebsites.net` style hostnames via `*.localhost`, since the callback URL depends on it?
- Is MSAL compatibility (authority = local URL) a must-have, or are Easy Auth headers enough?
- Which should come first if time is short: ACR, or Entra + Easy Auth on Functions?

### Risks
- MSAL insists on trusted authority hosts and https. A `localhost` http authority may need a flag.
- Low-spec: proxying adds little RAM, because it lives in the single portal process.
- Scope creep: no conditional access, MFA, B2C, or Graph API. Say so in the UI.

### Owner answers + build log (2026-12-18)
- Local-first/offline: use real `registry:2` (pulled once, works offline after). Registry auth: none for now (full access); real IAM/user management later (revisit with Entra sim). App Service v1: Linux container apps only. No hidden default registry: the App Service wizard will offer "create registry" inline (decision by Claude).
- DONE Step 1: `Microsoft.ContainerRegistry/registries` provider (`providers/src/registry.rs`), Repositories blade, icon, `tests/registry_e2e.rs` (real `docker push`, list, manifest, delete tag) passing.
- NEXT: Step 2 App Service container apps, Step 3 Entra sim, Step 4 app registrations, Step 5 Easy Auth.
- DONE Step 2: `Microsoft.Web/sites` now has `kind: webapp` (container apps from the portal registry): `image`, `port`, app settings, `linuxFxVersion`, auto-starts a stopped registry, always re-pulls from the portal registry on (re)deploy, Deployment center blade (redeploy). Test: `tests/webapp_e2e.rs` (real push -> run -> HTTP 200; bad image fails clearly).
- DONE Step 3+4: simulated Entra ID in `portal-server/src/entra.rs`: OIDC discovery, JWKS (RS256, persisted key), authorize with pick-a-user login (PKCE, code/id_token, query/fragment/form_post), token (authorization_code, client_credentials, refresh_token), userinfo, logout, AADSTS-style errors. Real v2 claims (iss, aud, tid, oid, sub, preferred_username, name, email, nonce, roles, groups, scp, azp, ver). App registrations + users API (`/api/entra/*`), UI page "App registrations". Unknown clients get app-only tokens on client_credentials (so az/SDK/Terraform pointed at the local cloud work: "full access first"); registered clients must present a valid secret. Tests: `tests/entra_api.rs`.
- DONE Step 5: Easy Auth for web apps (`portal-server/src/easyauth.rs`): the portal owns the web app's public port and proxies to the container (`ports.backend`); `/.auth/login/aad`, `/callback`, `/me`, `/refresh`, `/logout`, session cookie `AppServiceAuthSession`, `X-MS-CLIENT-PRINCIPAL[-ID|-NAME|-IDP]`, `X-MS-TOKEN-AAD-*`, bearer-token validation (aud = client id or allowedAudiences), RedirectToLoginPage/Return401/Return403/AllowAnonymous, spoofed principal headers dropped, callback auto-registered on the app registration, start-on-demand. Authentication blade. Test: `tests/easyauth_e2e.rs` (full browser-like login flow).
- Known limits: Easy Auth only for container web apps (not Function Apps yet); not available when the portal itself runs in Docker (proxy must own the port); one tenant, local users only (edit via `PUT /api/entra/users`); no MFA/conditional access/Graph/B2C; MSAL against http authority needs its insecure-authority flag; no ARM `authsettingsV2` endpoint yet; Traffic shaper on a web app shapes the proxy port only; ARM SDK check (`tools/sdk-compat`) not rerun for the new types.
- NEXT candidates: Easy Auth for Function Apps, ARM authsettingsV2 + `Microsoft.Graph`-lite (`/v1.0/me`), registry admin-user/IAM, env export/import coverage for registrations (entra settings are not exported yet), MSAL compatibility test.
- DONE (2026-12-18, UI parity with real ACR, from owner screenshots): registry Overview essentials in the portal's two-column layout (Login server, Creation date, Pricing plan, Provisioning state, Soft delete, Domain name label scope), menu order (Overview, Activity log, Access control (IAM), Quick start, Repositories, ...), Repositories list (filter, tags count, cache rule, artifact streaming), repository page (Tag count, Manifest count, Last updated, tags table with digest + last modified, delete tag/repository), tag detail with manifest + pull command. Handles OCI index pushes from recent Docker. Limitation: registry:2 does not record push time, so "Last modified" is the image build time. Not implemented (cosmetic in real ACR): Settings/Services/Repository permissions/Policies/Monitoring groups, Resource visualizer, Events, Favorites grouping, JSON view link, "Get started" tabs.
- DONE (2026-12-18, UI parity with real Azure, from owner screenshots): (1) global search box: history, recent services (icon tiles), recent resources, live results for services/resources/resource groups, "G then /" shortcut; (2) App registrations list (New registration, Endpoints, Refresh, Download CSV, tabs All/Owned/Deleted/Deactivated, filter, avatar, Created on, Certificates & secrets Expired/Current) and detail page with the real menu (Overview with essentials + expired-secret banner, Quickstart, Branding & properties, Authentication with web/SPA/public-client redirect URIs, Certificates & secrets with description/expiry, Expose an API, App roles, Manifest, plus "Users and groups (local)"); Deactivate/Activate, soft delete + restore, permanent delete; deactivated or deleted apps cannot sign in. Not simulated (info pages only): Integration assistant, Diagnose, Token configuration, API permissions, Owners, Roles and administrators, Support. "Owned applications" = "All" (single local user).
- DONE (2026-12-18): Traffic shaper layout fixed (responsive grids, unit inside each input, no overlap/clipping; unit tests for presets/intensity scaling in `pages/Traffic.test.ts`). Lucide icons on every sidebar menu (resource blades, collapsed menu now shows icons only, app registration menu) via `web/src/menuIcons.tsx`.
- DONE (2026-12-18): App Service and Function App are two separate services in the UI (menu, Home tiles, Create a resource, service pages, search, each with its own icon and create wizard showing only its own settings). Backend is unchanged: one `Microsoft.Web/sites` provider, split by `properties.kind` in `web/src/services.ts` (`/service/...?kind=` and `/create/...?kind=`). Resources without a kind count as function apps.
- DONE (2026-12-18, App Service web app UI parity, from owner screenshots of the real portal): web app Overview (Essentials two columns, Properties tabs), Browse in the toolbar, the real Web App menu (Deployment / Settings / Monitoring ... groups with lucide icons; pages not simulated say so), Environment variables (App settings table, Add / Show values / Advanced edit JSON / Apply / Discard; applying restarts the app with the new env), Deployment Center (Containers table + "Edit container" drawer: ACR or other registry, image, tag, port, startup command), Log stream (live container logs, search, pause, clear, download). Backend: `startupCommand` on web apps (runs via `sh -c`). Not simulated: sidecars, slots, managed identity, continuous deployment webhook, FTPS, connection strings (use app settings).

### Plan (2026-12-18): Easy Auth, app registration and a Function on the Bun apps
Goal: see Easy Auth, an app registration and an Azure Function working with real Bun web apps, set up the way Azure does it. Each example has its own one-command script, safe to run again.
- Examples: Function app (`examples/bun-function`), web app #1 Notes (Cosmos DB + Easy Auth + calls the Function), web app #2 Everything (`examples/bun-everything`, own script: app registration sign-in with PKCE, calls the Function, one tile per service).
- Part 1, Easy Auth in Docker: the app container keeps its own published port and a proxy listens on a port from 18100-18119 (already published by compose, shared with the traffic shaper). While Easy Auth is on, the public address is the proxy port; when off, the container port. `PORTAL_PUBLIC_URL` (default http://localhost:8080) is used for sign-in redirects. Code started: `Manager::pick_published_port`, Docker path in `functions.rs` configure, proxy bind on 0.0.0.0 in `easyauth.rs`, compose variable. Builds, unit tests pass; not yet tested end to end.
- Part 2, Function example: one HTTP function on the Node runtime; the script prints the URL and key and checks it answers. Both web apps get the URL as an app setting and call it server-side.
- Part 3, web app #1 upgrade: its script also creates an app registration with a secret, turns Easy Auth on (sign-in required), and runs the Function script if the function is missing. The page shows the signed-in user from `X-MS-CLIENT-PRINCIPAL` with a Sign out link, and a button that calls the Function.
- Part 4, web app #2: signs users in itself (authorization code + PKCE) with its own registration, checks the ID token against the portal's signing keys, shows claims. Tiles, each doing one small real action: Cosmos DB (write/read a document), Redis (counter), Storage (upload/list a blob), Key Vault (set/read a secret), SQL Server (insert/read a row), Function App (call it), Container registry (list repositories). A failing tile shows its error and the others keep working. The script creates missing services and passes endpoints and keys as app settings.
- Memory risk: Docker has about 3.8 GB in total; Cosmos and SQL Server are heavy. The script checks free memory and takes `SKIP=sql,cosmos`; skipped services show as off. Idle auto-stop turns services off later.
- Part 5, portal screens: web app Authentication page lists the Microsoft provider with its client ID linked to the registration; the app registration page shows the redirect URI that Easy Auth or the example added.
- Tests: Rust test that Docker-mode port choice never clashes with traffic shaper ports; end-to-end Easy Auth in Docker mode (sign in as a seeded user, check headers); run all three scripts on the 8080 portal twice each and click every tile.
- Not now: real IAM, certificates, multi-tenant sign-in, managed identity.
