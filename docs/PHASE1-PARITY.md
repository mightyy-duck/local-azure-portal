# Phase 1 parity check vs. the real Azure portal (2026-12-14)

Method: compared each service's blade against Microsoft Learn docs for the real portal, and against what our UI/API actually does
(code + browser checks + e2e tests). "Emulator" = limit comes from the Docker image, not from us.

| Area | Real Azure | Ours today | Gap |
|---|---|---|---|
| **Common** | Overview/Essentials, Activity log, Access control, Tags, Settings, Properties, Locks, Export template | Essentials (copy buttons), Endpoints, Runtime, JSON view, Connection, Logs; group page with filter/group-by-type; typed-name group delete | Resource-level activity log tab, tags editing, rename/move group, IAM (n/a locally) |
| **Storage** | Access keys (2 keys, rotate), SAS generator, Containers (public access level, lease, metadata), blob upload/download/delete/properties/tier/snapshots, Queues (peek/add/clear), Tables (entities, query), File shares, Static website, CORS, Lifecycle | Storage browser: containers create/delete, blob upload/download/delete, folders (prefix nav), queues (add/clear), tables (insert/query); Connection (account name, key1, conn string, 3 endpoints) | blob tier change, snapshots, leases, file shares (Azurite has none), CORS, lifecycle, blob listing pagination, container-level/user-delegation SAS. Added 2026-12-14: key2 + regenerate key1/key2 (container recreated, data kept), account SAS generator (verified against Azurite), blob properties + metadata editor, container public access level |
| **Key Vault** | Secrets/Keys/Certificates list, versions, enable/disable, set expiry/activation, tags, deleted (soft-delete) + recover/purge, access policies/RBAC, networking | Secrets/Keys/Certificates: list, create, versions, reveal value, new version, delete, key detail, certificate create (self-signed); vault URI copy | import cert, key operations (encrypt/sign), access policies (emulator accepts any token). Added 2026-12-14: enable/disable (per object and per version), activation/expiry dates, Expired/Not-yet-active status, deleted items with Recover/Purge |
| **Cosmos DB** | Data Explorer (items, queries, new container, scale & settings, stored procs), Keys (URI, primary/secondary, conn strings), Containers/Throughput | The emulator's own Data Explorer embedded (via same-origin proxy), URI + well-known key + connection string, explorer link | read-only keys, throughput/autoscale settings are emulator-defined, Mongo/Cassandra/Table/Gremlin APIs not offered (vNext = NoSQL only) |
| **SQL** | Server + databases, Query editor, firewall rules, connection strings (ADO.NET/JDBC/ODBC/PHP), failover, backups, Entra admin | Server with SQL Server 2022 container, Query editor (run T-SQL, results grid, database picker, create/drop database, object tree), connection strings (ADO.NET/JDBC/sqlcmd), login `sa` | firewall (n/a locally), scheduled/automatic backups. Added 2026-12-14: ODBC connection string, backup (to the server's data volume), backup list, restore (as new name or overwrite) |
| **Redis** | Overview (name, endpoint, tier, metrics: memory, server load), Access keys, Scale, Console, Metrics, Private endpoints | Overview, Connection (host, password, redis-url, StackExchange string), **Console & data blade (added 2026-12-14)**: key browser (SCAN filter, type/TTL, hash/list/set/zset/stream/string values, add/delete), console (quotes, history, admin commands blocked like Azure), live metrics from INFO | scale/tier (n/a), metrics history charts (only live values), non-string key editing outside the console |

## Test status
See the end of this file for the latest full-suite run.

## Priority gaps to close for "Phase 1 complete"
1. ~~Redis console/key browser blade~~ DONE (e2e-tested through the API, vitest for the console parser, clicked through in the browser).
2. ~~Key Vault enable/disable + expiry + deleted items recover/purge~~ DONE (e2e-tested via API, clicked in browser).
3. ~~Storage: key2/rotate, SAS generator, blob properties~~ DONE (e2e: SAS accepted by Azurite, tampered SAS rejected, data survives rotation).
4. ~~SQL: ODBC connection string, backup/restore~~ DONE (e2e round trip: backup -> restore -> data present).
5. ~~Resource tags editing and per-resource activity log~~ DONE (resource + group tags, Activity log tab). Also added: Home memory budget card + Create-wizard RAM warning.
6. ~~Verify the ARM surface~~ DONE for the official JS SDK (`tools/sdk-compat/check.mjs`: RG create/get/list/exists/delete, Storage create/listKeys/regenerateKey/list/delete, Key Vault create/get/delete). Fixed on the way: HEAD existence 204, list-by-type routes, ARM-shaped storage keys + primaryEndpoints, Key Vault sku/vaultUri, empty-body POSTs. NOT verified: `az` CLI and Terraform (not installed here).
7. SQL Query editor browser-tested (query, backup list). Still not browser-tested: Samples/Environment pages.

## Latest full test run (cargo test --workspace --no-fail-fast, 2026-12-14)
All green: core unit (4), api (4), cosmos_e2e, environment_e2e, keyvault_e2e, redis_e2e, samples_e2e, sql_e2e, storage_e2e, crypto unit; web vitest (2).
Fixed during this run:
- redis_e2e was flaky (Docker Desktop's port proxy keeps accepting for a moment after a container stops): the test now waits for the port to close.
- samples_e2e collided with a real portal's `samples` group (same container/volume names). Names now take `PORTAL_NAME_PREFIX` (default `lap`); tests use `laptest`.
Not covered by automated tests: browser flows for SQL Query editor, Environment page, embedded Cosmos explorer, idle auto-stop (checked by hand), ARM compatibility with az/SDK/Terraform.

## Phase 2 progress
| Service | Status |
|---|---|
| Functions | Provider + blades done and e2e-tested (create, code in volume, HTTP invoke, queue trigger via Azurite, app settings, zip deploy, logs). Gaps: invocation history, function keys UI, Monaco editor, timer "run now" UX, auto-link storage in wizard. |
