# Local Azure Portal

An Azure-Portal-style web UI that runs locally and provisions real local containers for Azure-like
services, so a team shares the same local setup. Not affiliated with Microsoft.

Services: Storage (Azurite) with a Storage browser, Key Vault (Lowkey Vault) explorer,
SQL Server with a query editor, Cosmos DB (vNext emulator) Data Explorer, Redis, **Container registry**
(a real local `registry:2`, `docker push localhost:<port>/...` works, no internet needed once pulled),
**App Service** (Linux container web apps that run an image from your registry) and **Function App**
(the official Functions host), plus environment export/import. See [PLAN.md](PLAN.md) and [CONTEXT.md](CONTEXT.md).

Also simulated: a local **Microsoft Entra ID** (OIDC discovery, JWKS, authorize with a pick-a-user
sign-in, auth code + PKCE, client credentials, refresh tokens, v2 claims) with an **App registrations**
page, and **Easy Auth** for web apps (`/.auth/login/aad`, `/.auth/me`, `X-MS-CLIENT-PRINCIPAL*`
headers). There is no real IAM: registries are open and sign-in has no passwords. Easy Auth needs the
portal to run on the host (`cargo run`), not inside Docker.

Other pages: Traffic shaper (slow/flaky network in front of a service), global search, Activity log.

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

## Try it: run a Bun app on App Service

1. Create a **Container registry** and note its login server (for example `localhost:32817`).
2. `cd examples/bun-webapp && docker build -t localhost:32817/bun/hello:v1 . && docker push localhost:32817/bun/hello:v1`
3. Create an **App Service** with image `localhost:32817/bun/hello:v1` and port `3000`.
4. Open the app's default domain. Change the image, port or startup command under
   *Deployment Center*, environment variables under *Environment variables*, and watch *Log stream*.

Not simulated: deployment slots, managed identity, sidecars, custom domains, scaling, FTPS.
