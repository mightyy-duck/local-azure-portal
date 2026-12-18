<h1 align="center">Local Azure Portal</h1>

<p align="center">
  A self-hosted, Azure-Portal-style web app that starts <b>real local containers</b> for Azure-like services,<br>
  so a whole team can build and test against the same cloud-shaped setup on a laptop, offline.
</p>

<p align="center">
  <img alt="Backend: Rust" src="https://img.shields.io/badge/backend-Rust-000000?logo=rust">
  <img alt="Web server: axum" src="https://img.shields.io/badge/web-axum-5B3FD0">
  <img alt="Docker API: bollard" src="https://img.shields.io/badge/docker-bollard-2496ED?logo=docker&logoColor=white">
  <img alt="Frontend: React" src="https://img.shields.io/badge/frontend-React%2019-149ECA?logo=react&logoColor=white">
  <img alt="TypeScript" src="https://img.shields.io/badge/TypeScript-5-3178C6?logo=typescript&logoColor=white">
  <img alt="Vite" src="https://img.shields.io/badge/Vite-8-646CFF?logo=vite&logoColor=white">
  <img alt="Fluent UI v9" src="https://img.shields.io/badge/UI-Fluent%20UI%20v9-0F6CBD">
  <img alt="SQLite" src="https://img.shields.io/badge/state-SQLite-003B57?logo=sqlite&logoColor=white">
  <img alt="Runs locally" src="https://img.shields.io/badge/runs-local%20only-2EA043">
  <img alt="Status: early development" src="https://img.shields.io/badge/status-early%20development-orange">
</p>

> **Not affiliated with Microsoft.** This is an independent open project. It is not an Azure emulator
> and does not talk to Azure. There is no real IAM: registries are open and sign-in has no passwords.
> Use it for development and testing only.

## What is it?

Cloud apps usually need a database, a storage account, a vault, a queue and some sign-in before they
run at all. Setting each of those up locally is slow, and every developer ends up with a different setup.

Local Azure Portal gives you one place for it. Open `http://localhost:8080`, click **Create a resource**
the way you would in the Azure Portal, and the portal starts the matching container for you (Azurite,
Cosmos DB emulator, Redis, SQL Server and so on). It wires up connection strings and keys, shows the
data in built-in explorers, and stops idle services to save memory. Your apps connect to the same
endpoints they would use in the cloud, only on your own machine.

Who it is for: developers building Azure apps, teams that want identical local environments, and
anyone teaching or demoing Azure services without a cloud subscription.

## Features

**Services** (each one is a real container, created from the portal)

- **Storage account**: Azurite, with a Storage browser for blobs, queues and tables.
- **Key Vault**: Lowkey Vault, with a secrets, keys and certificates explorer.
- **SQL Server**: with a query editor.
- **Azure Cosmos DB (emulator)**: the vNext emulator with its Data Explorer.
- **Cache for Redis**: Redis with a key browser.
- **Container registry**: a real local `registry:2`. `docker push localhost:<port>/...` works, and
  no internet is needed once the images are pulled.
- **App Service**: Linux container web apps that run an image from your registry, with Environment
  variables, Deployment Center and Log stream pages.
- **Function App**: the official Azure Functions host (Node and PowerShell).

**Sign-in (simulated Microsoft Entra ID)**

- OIDC discovery, JWKS signing keys, authorize with a pick-a-user page, authorization code with PKCE,
  client credentials, refresh tokens, and v2-shaped claims in RS256 JWTs.
- An **App registrations** area: redirect URIs, client secrets, app roles, deactivate and restore.
- **Easy Auth** for App Service web apps (`/.auth/login/aad`, `/.auth/me`, `X-MS-CLIENT-PRINCIPAL*`
  headers). It needs the portal to run on the host for now (see Known limits).

**Around the services**

- **Traffic shaper**: put slow or flaky network in front of a service to test how your app copes.
- **Environment export and import**, so a team shares one setup, plus a sample environment.
- Global search, Activity log, light and dark themes, and an ARM-style REST API
  (`/subscriptions/.../providers/...`) that scripts and SDKs can call.
- **Low-spec first**: every container has a memory cap, idle services stop by themselves
  (`PORTAL_IDLE_STOP_MINUTES`, 30 by default) and start again on use. It is meant to run on 8 to 16 GB laptops.

## Tech stack

| Layer | Technology |
| --- | --- |
| Backend | Rust, [axum](https://github.com/tokio-rs/axum) web server, tokio |
| Containers | [bollard](https://github.com/fussybeaver/bollard), a Docker Engine API client |
| State | SQLite (bundled `rusqlite`), kept in a Docker volume |
| Frontend | React 19, TypeScript, Vite, Fluent UI v9, TanStack Router and Query, lucide icons |
| Auth simulation | RS256 JWTs (`rsa`), OIDC and OAuth 2.0 endpoints inside the portal process |
| Tests | `cargo test` (unit and Docker end-to-end), Vitest for the frontend |
| Packaging | One small image (Rust build, `distroless` runtime) started with Docker Compose |
| Service images | Azurite, Lowkey Vault, Cosmos DB vNext emulator, SQL Server (Azure SQL Edge on Arm), Redis, `registry:2`, Azure Functions host |

## How it works

```
 Browser (React UI)  ──►  portal (Rust, one container, :8080)  ──►  Docker socket
                              │  ARM-style API, SQLite state,         │
                              │  simulated Entra ID, Easy Auth        ▼
                              └────────────────────────────►  service containers
                                                              (network "localazure")
```

- Each service is a **provider** that implements one trait: create, start and stop, reconfigure, and
  report connection details. A manager runs the lifecycle and stores each resource in SQLite.
- Service containers join the Docker network `localazure`, so they and your app containers reach each
  other by container name, such as `lap-default-<name>-cosmos`.
- Details and decisions are in [PLAN.md](PLAN.md) and [CONTEXT.md](CONTEXT.md).

## Quick start

Requirements: Docker (with the Docker socket available) and about 4 GB of memory for Docker if you use Cosmos DB.

```
git clone https://github.com/mightyy-duck/local-azure-portal.git
cd local-azure-portal
docker compose up -d --build     # then open http://localhost:8080
```

The portal needs the Docker socket to start sibling containers, so it is bound to localhost only.

After `git pull`, run the same command again to rebuild the portal image with the new code. Your
resources and data stay in a Docker volume. The first build and the first use of each service download
images, so allow some time and an internet connection once.

## Develop

```
cargo run -p portal-server               # API on :8080 (PORTAL_DATA=./data)
cd web && npm install && npm run dev     # UI on :5173, proxies the API
cargo test --workspace                   # e2e tests need Docker and pull images
cd web && npx vitest run                 # frontend tests
```

Settings (environment variables): `PORTAL_DATA` (state folder), `PORTAL_ADDR` (listen address),
`PORTAL_PUBLIC_URL` (where browsers reach the portal, used for sign-in redirects),
`PORTAL_IDLE_STOP_MINUTES` (0 = never stop), `PORTAL_NAME_PREFIX` (container name prefix, default `lap`).

Project layout: `crates/portal-server` (HTTP API, Entra, Easy Auth), `crates/providers` (one file per
service), `crates/portal-core` (store and types), `crates/docker-driver` (Docker access), `web/` (UI),
`examples/` (sample apps), `tools/sdk-compat` (checks the API against the Azure JS SDK).

## Known limits

- Easy Auth is not available when the portal itself runs in Docker, and not yet for Function Apps.
  Support for Docker is in progress (see [PLAN.md](PLAN.md)).
- One local tenant and local users only. No MFA, conditional access, Graph API or B2C.
- Not simulated: deployment slots, managed identity, custom domains, scaling, FTPS.
- Environment export and import does not yet include app registrations, users or secrets.
- Tested on macOS with Docker Desktop on Arm. Linux and Windows are not verified yet.

## Contributing

Run `cargo test --workspace` and `cd web && npx vitest run && npx tsc --noEmit` before opening a pull
request. Read [CONTEXT.md](CONTEXT.md) first: it lists the decisions already made (for example, the
stack and the low-memory rules). The Azure service icons come from az-icons.com and the app logo uses
the Azure logo shape; do not add the Microsoft word-mark.

## License

No license file has been added yet. Until one is added, all rights are reserved by the authors.

---

## Try it: a Bun web app with a UI, on App Service, using Cosmos DB

Prerequisites: the portal is running (see **Run** above, rebuilt after any `git pull`), plus `docker`,
`curl` and `python3` on a Linux/macOS shell (on Windows use WSL or Git Bash).

```
./examples/bun-webapp/deploy.sh          # portal at http://localhost:8080
```

One command creates a Container registry, a Cosmos DB account (it asks you to accept Microsoft's
emulator license first, or set `ACCEPT_COSMOS_EULA=1`), builds and pushes the Bun "Notes" app, creates
an App Service from it and wires it to Cosmos DB through app settings (`COSMOS_ENDPOINT`,
`COSMOS_KEY`, ...). It prints the app URL when the app can read and write Cosmos. Run it again after
editing `examples/bun-webapp/index.ts` to rebuild and redeploy. Options: `PORTAL`, `COSMOS` (reuse an
existing Cosmos account by name), `REGISTRY`, `APP`, `RG`.

Apps reach Cosmos by container name on the portal's Docker network (`http://lap-default-<name>-cosmos:<port>`),
not `localhost`, which inside a container is the app itself. Change the image, port or startup command under
*Deployment Center*, variables under *Environment variables*, and watch *Log stream* in the portal.

Not simulated: deployment slots, managed identity, sidecars, custom domains, scaling, FTPS.
