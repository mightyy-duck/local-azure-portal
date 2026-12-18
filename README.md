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

After `git pull`, run the same command again to rebuild the portal image with the new code (your
resources and data are kept in a Docker volume). Needs Docker running and about 4 GB of memory
available to Docker for the Cosmos DB example; the first build and the first use of each service
download images, so allow some time and an internet connection once.

## Develop

```
cargo run -p portal-server               # API on :8080 (PORTAL_DATA=./data)
cd web && npm install && npm run dev     # UI on :5173, proxies the API
cargo test --workspace                   # e2e tests need Docker and pull images
```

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
