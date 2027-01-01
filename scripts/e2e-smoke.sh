#!/usr/bin/env bash
# End-to-end smoke of the release binary: fresh temp storage/auth dirs, random loopback port, then
# checks the SPA shell, PWA files, the unauthenticated auth state and the auth wall on data routes.
# (Full passkey ceremony coverage lives in the Rust tests.) Works on macOS and Linux.
# Usage: scripts/e2e-smoke.sh [path-to-binary]   (default target/release/dayplan-server)
set -euo pipefail
cd "$(dirname "$0")/.."

bin=${1:-target/release/dayplan-server}
tmp=$(mktemp -d)
log=$tmp/server.log
pid=""

cleanup() {
  if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then kill -TERM "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true; fi
  rm -rf "$tmp"
}
trap cleanup EXIT
fail() { echo "e2e-smoke: FAIL: $*" >&2; echo "--- server log ---" >&2; cat "$log" >&2 2>/dev/null || true; exit 1; }

[ -x "$bin" ] || fail "$bin is not an executable file"
port=$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
base="http://127.0.0.1:${port}"
mkdir -p "$tmp/storage" "$tmp/auth"

DAYPLAN_BIND="127.0.0.1:${port}" DAYPLAN_STORAGE=local \
  DAYPLAN_LOCAL_DIR="$tmp/storage" DAYPLAN_AUTH_DIR="$tmp/auth" \
  DAYPLAN_RP_ID=localhost DAYPLAN_ORIGIN="http://localhost:${port}" \
  "$bin" >"$log" 2>&1 &
pid=$!

ready=""
for _ in $(seq 1 200); do
  curl -fsS "$base/healthz" >/dev/null 2>&1 && { ready=yes; break; }
  kill -0 "$pid" 2>/dev/null || fail "server exited during startup"
  sleep 0.05
done
[ -n "$ready" ] || fail "server not ready within 10s"

curl -fsS "$base/" | grep -q '<div id="root">' || fail "/ did not serve the SPA html"
curl -fsS -o /dev/null -w '%{content_type}' "$base/manifest.webmanifest" | grep -qi 'manifest+json' \
  || fail "/manifest.webmanifest missing or wrong content type"
curl -fsS "$base/sw.js" | grep -q 'serviceWorker\|addEventListener' || fail "/sw.js not served"
curl -fsS "$base/theme-init.js" >/dev/null || fail "/theme-init.js not served"
curl -fsS "$base/api/auth/status" | grep -Eq '"state" *: *"setup_required"' \
  || fail "/api/auth/status is not state=setup_required on a fresh install"
code=$(curl -s -o /dev/null -w '%{http_code}' "$base/api/plan")
[ "$code" = "401" ] || fail "/api/plan returned $code, expected 401 without a session"
grep -qi 'setup code' "$log" || fail "no setup code in the startup log"

kill -TERM "$pid"
status=0
wait "$pid" || status=$?
pid=""
[ "$status" -eq 0 ] || fail "server did not exit cleanly on SIGTERM (status $status)"
echo "e2e-smoke: PASS"
