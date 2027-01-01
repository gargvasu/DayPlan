#!/usr/bin/env bash
# Starts a built dayplan-server binary on loopback, checks it, reports measurements, stops it.
# Works on macOS and Linux (used by `make smoke` and inside the Pi validation container).
# Usage: scripts/smoke.sh <path-to-binary> [port]
set -euo pipefail

bin=${1:?usage: smoke.sh <binary> [port]}
port=${2:-18480}
base="http://127.0.0.1:${port}"
log=$(mktemp)
data=$(mktemp -d)
pid=""

cleanup() {
  if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then kill -TERM "$pid" 2>/dev/null || true; fi
  rm -rf "$log" "$data"
}
trap cleanup EXIT
fail() { echo "smoke: FAIL: $*" >&2; echo "--- server log ---" >&2; cat "$log" >&2; exit 1; }

[ -x "$bin" ] || fail "$bin is not an executable file"
echo "binary: $bin ($(wc -c <"$bin" | tr -d ' ') bytes)"

# Throwaway storage and credentials; RP/origin match the loopback address the checks use.
mkdir -p "$data/storage" "$data/auth"
DAYPLAN_BIND="127.0.0.1:${port}" DAYPLAN_STORAGE=local DAYPLAN_LOCAL_DIR="$data/storage" \
  DAYPLAN_AUTH_DIR="$data/auth" DAYPLAN_RP_ID=localhost DAYPLAN_ORIGIN="http://localhost:${port}" \
  "$bin" >"$log" 2>&1 &
pid=$!

# Poll every 50 ms for up to 10 s; the count approximates startup time.
ready=""
for i in $(seq 1 200); do
  if curl -fsS "$base/healthz" >/dev/null 2>&1; then ready=$((i * 50)); break; fi
  kill -0 "$pid" 2>/dev/null || fail "server exited during startup"
  sleep 0.05
done
[ -n "$ready" ] || fail "server not ready within 10s"
echo "ready after ~${ready} ms (50 ms polling granularity)"

[ "$(curl -fsS "$base/healthz")" = "ok" ] || fail "/healthz body is not 'ok'"
curl -fsS "$base/" | grep -q '<div id="root">' || fail "/ did not serve the embedded index.html"
code=$(curl -s -o /dev/null -w '%{http_code}' "$base/api/does-not-exist")
[ "$code" = "404" ] || fail "/api/does-not-exist returned $code, expected 404"

sleep 2 # let startup settle before sampling idle memory
rss_kb=$(ps -o rss= -p "$pid" | tr -d ' ')
echo "idle RSS: ${rss_kb} KiB"

kill -TERM "$pid"
status=0
wait "$pid" || status=$?
pid=""
[ "$status" -eq 0 ] || fail "server did not exit cleanly on SIGTERM (status $status)"
echo "smoke: PASS (graceful shutdown ok)"
