#!/usr/bin/env bash
# One command: Container registry + Cosmos DB + App Service running the Bun "Notes" app, wired together.
#
#   ./examples/bun-webapp/deploy.sh                 # uses http://localhost:8080
#   PORTAL=http://localhost:5173 ./deploy.sh        # another portal URL
#   ACCEPT_COSMOS_EULA=1 ./deploy.sh                # skip the license question
#
# Safe to run again: existing resources are reused, the image is rebuilt, pushed and redeployed.
# Needs: docker, curl, python3, and the portal running.
set -euo pipefail

PORTAL="${PORTAL:-http://localhost:8080}"
RG="${RG:-default}"
REGISTRY="${REGISTRY:-demoregistry}"
COSMOS="${COSMOS:-democosmos}"
APP="${APP:-demonotes}"
IMAGE_NAME="${IMAGE_NAME:-bun/notes}"
TAG="${TAG:-v$(date +%Y%m%d%H%M%S)}"
APP_PORT=3000
SUB=00000000-0000-0000-0000-000000000001
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BASE="$PORTAL/subscriptions/$SUB/resourcegroups/$RG/providers"

say()  { printf '\n\033[1m==> %s\033[0m\n' "$*"; }
die()  { printf '\033[31mError: %s\033[0m\n' "$*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "$1 is required but was not found"; }
# jget <json> <python expression on d>
jget() { python3 -c "import sys,json; d=json.loads(sys.argv[1]); print($2)" "$1" 2>/dev/null || true; }
http() { curl -s -o /dev/null -w '%{http_code}' "$@"; }

need docker; need curl; need python3
docker info >/dev/null 2>&1 || die "Docker is not running"
[ "$(http "$PORTAL/api/health")" = 200 ] || die "The portal is not reachable at $PORTAL (start it with: docker compose up -d)"

# create <type> <name> <json body>  (does nothing when it already exists)
create() {
  local type="$1" name="$2" body="$3"
  if [ "$(http "$BASE/$type/$name")" = 200 ]; then echo "$type/$name already exists, reusing it"; return; fi
  local code; code=$(curl -s -o /tmp/deploy-resp.$$ -w '%{http_code}' -X PUT "$BASE/$type/$name" -H 'content-type: application/json' -d "$body")
  [ "$code" = 201 ] || [ "$code" = 200 ] || die "creating $type/$name failed ($code): $(cat /tmp/deploy-resp.$$)"
  rm -f /tmp/deploy-resp.$$
  echo "created $type/$name"
}
# wait_running <type> <name>  -> echoes the resource JSON
wait_running() {
  local type="$1" name="$2" r st
  for _ in $(seq 1 120); do
    r=$(curl -s "$BASE/$type/$name")
    st=$(jget "$r" "d['properties'].get('provisioningState','')+' '+d['properties'].get('powerState','')")
    case "$st" in
      "Succeeded Running") echo "$r"; return ;;
      Failed*) die "$type/$name failed: $(jget "$r" "d['properties'].get('error','')")" ;;
    esac
    sleep 3
  done
  die "timed out waiting for $type/$name (last state: $st)"
}

say "1/5 Container registry '$REGISTRY'"
create Microsoft.ContainerRegistry/registries "$REGISTRY" '{"location":"local","properties":{"sku":"Basic"}}'
REG_JSON=$(wait_running Microsoft.ContainerRegistry/registries "$REGISTRY")
LOGIN=$(jget "$REG_JSON" "d['properties']['loginServer']")
echo "login server: $LOGIN"

say "2/5 Cosmos DB '$COSMOS' (emulator)"
if [ "$(http "$BASE/Microsoft.DocumentDB/databaseAccounts/$COSMOS")" != 200 ]; then
  if [ "${ACCEPT_COSMOS_EULA:-}" != 1 ]; then
    echo "The Cosmos DB emulator is a Microsoft image with its own license terms."
    read -r -p "Do you accept them? [y/N] " yn
    [ "$yn" = y ] || [ "$yn" = Y ] || die "license not accepted (re-run with ACCEPT_COSMOS_EULA=1 to accept)"
  fi
fi
create Microsoft.DocumentDB/databaseAccounts "$COSMOS" '{"location":"local","properties":{"protocol":"http","acceptEula":true}}'
COSMOS_JSON=$(wait_running Microsoft.DocumentDB/databaseAccounts "$COSMOS")
COSMOS_PORT=$(jget "$COSMOS_JSON" "d['properties']['ports']['main']")
# the web app reaches Cosmos by container name on the portal's Docker network (localhost inside the app means the app itself)
COSMOS_HOST=$(docker ps --format '{{.Names}}' | grep -E -- "-$RG-$COSMOS-cosmos$" | head -1 || true)
[ -n "$COSMOS_HOST" ] || die "could not find the Cosmos container for $COSMOS"
COSMOS_ENDPOINT="http://$COSMOS_HOST:$COSMOS_PORT"
COSMOS_CONN=$(curl -s -X POST "$BASE/Microsoft.DocumentDB/databaseAccounts/$COSMOS/listKeys")
COSMOS_KEY=$(jget "$COSMOS_CONN" "list(d['keys'].values())[0]")
[ -n "$COSMOS_KEY" ] || die "could not read the Cosmos key"
echo "endpoint for apps: $COSMOS_ENDPOINT"

say "3/5 Build and push the image ($LOGIN/$IMAGE_NAME:$TAG)"
docker build -q -t "$LOGIN/$IMAGE_NAME:$TAG" "$HERE" >/dev/null
docker push "$LOGIN/$IMAGE_NAME:$TAG" 2>&1 | tail -1

say "4/5 App Service '$APP'"
SETTINGS=$(python3 -c "import json,sys; print(json.dumps({'COSMOS_ENDPOINT':sys.argv[1],'COSMOS_KEY':sys.argv[2],'COSMOS_DATABASE':'notes','COSMOS_CONTAINER':'items'}))" "$COSMOS_ENDPOINT" "$COSMOS_KEY")
if [ "$(http "$BASE/Microsoft.Web/sites/$APP")" = 200 ]; then
  echo "$APP exists: deploying the new image"
  code=$(curl -s -o /tmp/deploy-resp.$$ -w '%{http_code}' -X POST "$BASE/Microsoft.Web/sites/$APP/configure" -H 'content-type: application/json' \
    -d "{\"image\":\"$LOGIN/$IMAGE_NAME:$TAG\",\"port\":$APP_PORT,\"appSettings\":$SETTINGS}")
  [ "$code" = 200 ] || die "deploying to $APP failed ($code): $(cat /tmp/deploy-resp.$$)"; rm -f /tmp/deploy-resp.$$
else
  create Microsoft.Web/sites "$APP" "{\"location\":\"local\",\"properties\":{\"kind\":\"webapp\",\"image\":\"$LOGIN/$IMAGE_NAME:$TAG\",\"port\":$APP_PORT,\"appSettings\":$SETTINGS}}"
fi
APP_JSON=$(wait_running Microsoft.Web/sites "$APP")
URL="http://$(jget "$APP_JSON" "d['properties']['defaultHostName']")"

say "5/5 Check"
for _ in $(seq 1 30); do
  S=$(curl -s "$URL/api/status" || true)
  [ "$(jget "$S" "d.get('connected')")" = True ] && break
  sleep 2
done
[ "$(jget "$S" "d.get('connected')")" = True ] || die "the app is running but cannot reach Cosmos DB: $S (see Log stream of $APP in the portal)"

cat <<DONE

Done. Notes app (Bun + Cosmos DB): $URL
  Cosmos Data Explorer:  $(jget "$COSMOS_CONN" "d['endpoints']['emulator data explorer']")
  In the portal:         $PORTAL  (App Service > $APP, Cosmos DB > $COSMOS, Container registry > $REGISTRY)
Run this script again after editing the app to rebuild and redeploy it.
DONE
