#!/bin/bash
# Integration test of the Compose package: starts Goldfish Pond with
# ./pond-compose as an operator would and checks each service from outside.
#
#   tests/compose-test.sh              tests the image localhost/goldfish-pond:test
#   POND_IMAGE=ghcr.io/... tests/compose-test.sh
#
# Needs docker compose (or podman with its Docker socket), curl, jq,
# python3, and access to ghcr.io (the cache fetches a small public image).
# Behind an HTTPS proxy with its own CA, set POND_TEST_CA to the CA file:
# tests/compose.proxy.yaml then lets the cache use the proxy.
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
export POND_IMAGE="${POND_IMAGE:-localhost/goldfish-pond:test}"
export COMPOSE_PROJECT_NAME=pond-test
export POND_CONFIG_FILE="$work/pond.json"
export POND_DATA_DIR="$work/data"
export POND_HTTP_PORT=18080
export POND_WAKE_TOKEN
POND_WAKE_TOKEN=$(python3 -c 'import secrets; print(secrets.token_hex(32))')
if [ -n "${POND_TEST_CA:-}" ]; then
    export COMPOSE_FILE="$repo/compose.yaml:$repo/tests/compose.proxy.yaml"
fi
# Small public image for the cache: a Docker-format list and an OCI image.
CACHED_REPO=containerd/busybox
CACHED_TAG=1.36
WAKE_PORT=40009
MANIFEST_TYPES="application/vnd.oci.image.index.v1+json, application/vnd.oci.image.manifest.v1+json, application/vnd.docker.distribution.manifest.list.v2+json, application/vnd.docker.distribution.manifest.v2+json"

failures=0
pass() { echo "PASS: $*"; }
fail() { echo "FAIL: $*"; failures=$((failures + 1)); }
check() { # check DESCRIPTION EXPECTED ACTUAL
    if [ "$2" = "$3" ]; then pass "$1"; else fail "$1: expected '$2', got '$3'"; fi
}

cleanup() {
    status=$?
    if [ "$status" -ne 0 ]; then
        echo "== Logs of the services"
        (cd "$repo" && COMPOSE_PROFILES="*" docker compose logs --no-color 2>&1 | tail -100) || true
    fi
    "$repo/pond-compose" down --volumes --remove-orphans >/dev/null 2>&1 || true
    # The cache writes its files as root; remove them from inside a container.
    if [ -d "$work/data" ]; then
        docker run --rm --user 0 -v "$work:/work" --entrypoint rm "$POND_IMAGE" -rf /work/data >/dev/null 2>&1 || true
    fi
    rm -rf "$work"
}
trap cleanup EXIT

wait_for() { # wait_for URL
    for _ in $(seq 60); do
        curl -fsS -o /dev/null "$1" 2>/dev/null && return 0
        sleep 1
    done
    return 1
}

local_config() { # local_config WAKE(true|false)
    cat > "$POND_CONFIG_FILE" <<EOF
{
  "version": 1,
  "site": "local",
  "tenants": ["test-school"],
  "services": { "cache": true, "wake": $1 },
  "cache": { "images": ["ghcr.io/$CACHED_REPO"] },
  "wake": { "broadcast": "127.0.0.1", "port": $WAKE_PORT }
}
EOF
}

echo "== A refused configuration starts nothing"
cat > "$POND_CONFIG_FILE" <<EOF
{
  "version": 1,
  "site": "remote",
  "tenants": ["test-school"],
  "services": { "cache": true }
}
EOF
if output=$("$repo/pond-compose" up -d 2>&1); then
    fail "pond-compose accepted a remote server with a cache"
else
    case "$output" in
        *"pond.json, line 5: a remote server does not cache"*) pass "remote cache refused with line and reason" ;;
        *) fail "unexpected message: $output" ;;
    esac
fi
check "no container running" "" "$(docker ps -q --filter "label=com.docker.compose.project=$COMPOSE_PROJECT_NAME")"

echo "== Local server: core, cache and wake"
local_config true
mkdir -p "$POND_DATA_DIR"
"$repo/pond-compose" up -d
wait_for "http://127.0.0.1:$POND_HTTP_PORT/healthz" || fail "core did not start"
known=$(curl -fsS "http://127.0.0.1:$POND_HTTP_PORT/.well-known/goldfish-pond")
check "well-known: site" "local" "$(jq -r .site <<<"$known")"
check "well-known: tenants" '["test-school"]' "$(jq -c .tenants <<<"$known")"
check "well-known: exactly the switched-on services" '{"cache":{"port":5000},"wake":{"path":"/wake","port":8081}}' \
    "$(jq -cS .services <<<"$known")"

echo "-- cache"
wait_for "http://127.0.0.1:5000/v2/" || fail "cache did not start"
token=$(curl -fsS "https://ghcr.io/token?scope=repository:$CACHED_REPO:pull" | jq -r .token)
origin_digest=$(curl -fsSI -H "Authorization: Bearer $token" -H "Accept: $MANIFEST_TYPES" \
    "https://ghcr.io/v2/$CACHED_REPO/manifests/$CACHED_TAG" | tr -d '\r' | awk -F': ' 'tolower($1)=="docker-content-digest"{print $2}')
[ -n "$origin_digest" ] || fail "could not read the digest at the origin"
cached=$(curl -fsS -D "$work/headers" -H "Accept: $MANIFEST_TYPES" "http://127.0.0.1:5000/v2/$CACHED_REPO/manifests/$CACHED_TAG") \
    || fail "the cache did not deliver the image"
cached_digest=$(tr -d '\r' < "$work/headers" | awk -F': ' 'tolower($1)=="docker-content-digest"{print $2}')
check "cache delivers the image with the digest of the origin" "$origin_digest" "$cached_digest"
check "the delivered bytes have that digest" "$origin_digest" "sha256:$(printf '%s' "$cached" | sha256sum | cut -d' ' -f1)"
# By digest, as a device asks after it learned the digest from the origin.
platform=$(jq -r '.manifests[] | select(.platform.architecture=="amd64" and .platform.os=="linux") | .digest' <<<"$cached")
manifest=$(curl -fsS -H "Accept: $MANIFEST_TYPES" "http://127.0.0.1:5000/v2/$CACHED_REPO/manifests/$platform") \
    || fail "no platform manifest by digest"
check "platform manifest by digest" "$platform" "sha256:$(printf '%s' "$manifest" | sha256sum | cut -d' ' -f1)"
layer=$(jq -r '.layers[0].digest' <<<"$manifest")
curl -fsS -o "$work/layer" "http://127.0.0.1:5000/v2/$CACHED_REPO/blobs/$layer" || fail "no layer"
check "layer content matches its digest" "$layer" "sha256:$(sha256sum "$work/layer" | cut -d' ' -f1)"
stored=$(docker run --rm --user 0 -v "$POND_DATA_DIR/cache:/c:ro" --entrypoint sh "$POND_IMAGE" \
    -c "test -f /c/$CACHED_REPO/blobs/sha256/${layer#sha256:} && echo yes || echo no")
check "layer kept on the server's disk" "yes" "$stored"
status=$(curl -s -o /dev/null -w '%{http_code}' -H "Accept: $MANIFEST_TYPES" "http://127.0.0.1:5000/v2/library/alpine/manifests/latest")
check "an image not listed in pond.json is not fetched" "404" "$status"
status=$(curl -s -o /dev/null -w '%{http_code}' -X POST "http://127.0.0.1:5000/v2/$CACHED_REPO/blobs/uploads/")
case "$status" in 401|403) pass "nobody can push to the cache ($status)" ;; *) fail "push to the cache answered $status" ;; esac

echo "-- wake"
wait_for "http://127.0.0.1:8081/healthz" || fail "wake did not start"
python3 - "$WAKE_PORT" > "$work/packets" <<'EOF' &
import socket, sys
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
s.bind(("127.0.0.1", int(sys.argv[1])))
s.settimeout(20)
for _ in range(2):
    data, _ = s.recvfrom(200)
    print(data.hex())
EOF
listener=$!
sleep 1
status=$(curl -s -o /dev/null -w '%{http_code}' -X POST -H "Authorization: Bearer wrong" \
    -H 'Content-Type: application/json' -d '{"tenant":"test-school","devices":["aa:bb:cc:dd:ee:01"]}' http://127.0.0.1:8081/wake)
check "wake refuses a wrong token" "401" "$status"
answer=$(curl -fsS -X POST -H "Authorization: Bearer $POND_WAKE_TOKEN" -H 'Content-Type: application/json' \
    -d '{"tenant":"test-school","devices":["aa:bb:cc:dd:ee:01","aa-bb-cc-dd-ee-02"]}' http://127.0.0.1:8081/wake)
check "wake answers" '{"sent":2}' "$answer"
wait "$listener" || fail "no magic packets received"
expected=$(python3 -c 'for m in ("aabbccddee01", "aabbccddee02"): print("ff" * 6 + m * 16)')
check "magic packets on the broadcast address" "$expected" "$(cat "$work/packets")"

echo "== Switching a service off removes its container"
local_config false
"$repo/pond-compose" up -d
known=$(curl -fsS "http://127.0.0.1:$POND_HTTP_PORT/.well-known/goldfish-pond")
check "well-known after the change" '["cache"]' "$(jq -c '.services | keys' <<<"$known")"
check "wake container gone" "" "$(docker ps -aq --filter "label=com.docker.compose.project=$COMPOSE_PROJECT_NAME" \
    --filter "label=com.docker.compose.service=wake")"
"$repo/pond-compose" down --volumes

echo "== Remote server: core only"
cp "$repo/examples/remote/pond.json" "$POND_CONFIG_FILE"
"$repo/pond-compose" up -d
wait_for "http://127.0.0.1:$POND_HTTP_PORT/healthz" || fail "core did not start"
known=$(curl -fsS "http://127.0.0.1:$POND_HTTP_PORT/.well-known/goldfish-pond")
check "remote: site" "remote" "$(jq -r .site <<<"$known")"
check "remote: no services" "{}" "$(jq -c .services <<<"$known")"
check "remote: only the core container" "core" "$(docker ps --filter "label=com.docker.compose.project=$COMPOSE_PROJECT_NAME" \
    --format '{{.Label "com.docker.compose.service"}}')"

echo
if [ "$failures" -gt 0 ]; then
    echo "$failures check(s) failed"
    exit 1
fi
echo "all checks passed"
