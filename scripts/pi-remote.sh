#!/usr/bin/env bash
# Runs ON the Raspberry Pi, from the integration checkout, at an already-synced revision.
# Started by scripts/pi.sh; not intended to be run by hand. Usage: pi-remote.sh {check|test|build|docker|run|bench}
#
# The Pi has no host Rust/Node by design: toolchains run in throwaway containers with
# DayPlan-named cache volumes (dayplan-it-*), CPU/memory caps and low priority, so the other
# services on the machine (Nextcloud, Caddy, ...) are not disturbed. Nothing global is pruned.
set -euo pipefail
cd "$(dirname "$0")/.."

: "${EXPECT_SHA:?EXPECT_SHA must be set by scripts/pi.sh}"
JOBS=${PI_BUILD_JOBS:-2}
NICE=${PI_NICE:-10}
MEMORY=${PI_MEMORY:-4g}

die() { echo "pi-remote: $*" >&2; exit 1; }

head=$(git rev-parse HEAD)
[ "$head" = "$EXPECT_SHA" ] || die "checkout is at $head, expected $EXPECT_SHA"
[ -z "$(git status --porcelain)" ] || die "working tree is not clean"

RUST_VERSION=$(sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml)
NODE_MAJOR=$(tr -d '[:space:]' <.node-version)
[ -n "$RUST_VERSION" ] && [ -n "$NODE_MAJOR" ] || die "cannot read toolchain versions"
NODE_IMAGE="node:${NODE_MAJOR}-bookworm-slim"
RUST_IMAGE="dayplan-it/rust:${RUST_VERSION}"

# Be a good neighbour: refuse to start an expensive job on a busy or memory-starved host.
avail_kb=$(awk '/MemAvailable/{print $2}' /proc/meminfo)
[ "$avail_kb" -ge 3000000 ] || die "only $((avail_kb / 1024)) MiB available; need >= 3000 MiB"
awk -v l="$(cut -d' ' -f1 /proc/loadavg)" -v c="$(nproc)" 'BEGIN{exit !(l < c)}' \
  || die "load average $(cut -d' ' -f1 /proc/loadavg) >= $(nproc) cores; try again later"

ensure_volumes() {
  docker volume create dayplan-it-node >/dev/null
  docker volume create dayplan-it-cargo >/dev/null
  # Volumes start root-owned; the Node container runs as the checkout owner.
  docker run --rm -u 0 -v dayplan-it-node:/cache "$NODE_IMAGE" chown "$(id -u):$(id -g)" /cache
}

ensure_rust_image() {
  docker image inspect "$RUST_IMAGE" >/dev/null 2>&1 && return 0
  printf 'FROM rust:%s-bookworm\nRUN rustup component add clippy rustfmt\n' "$RUST_VERSION" \
    | docker build -q -t "$RUST_IMAGE" - >/dev/null
}

# Frontend: runs as the checkout owner so node_modules/ and dist/ stay user-owned (both gitignored).
web() {
  docker run --rm --cpus "$JOBS" --memory "$MEMORY" -u "$(id -u):$(id -g)" \
    -e HOME=/cache/home -e COREPACK_HOME=/cache/corepack -e COREPACK_ENABLE_DOWNLOAD_PROMPT=0 \
    -e npm_config_store_dir=/cache/pnpm-store -e CI=true \
    -v dayplan-it-node:/cache -v "$PWD":/src -w /src/web "$NODE_IMAGE" \
    nice -n "$NICE" bash -c "mkdir -p /cache/home && set -e && $1"
}

# Rust: source mounted read-only; build output and registry live in a named volume.
rust() {
  docker run --rm --cpus "$JOBS" --memory "$MEMORY" \
    -e CARGO_HOME=/cache/cargo -e CARGO_TARGET_DIR=/cache/target -e CARGO_BUILD_JOBS="$JOBS" \
    -e CARGO_TERM_COLOR=never \
    -v dayplan-it-cargo:/cache -v "$PWD":/src:ro -w /src "$RUST_IMAGE" \
    nice -n "$NICE" bash -c "set -e && $1"
}

# Image for the exact synced SHA: the same build used by `docker` (smoke) and `run` (integration container).
IMAGE_TAG="dayplan-it/app:$(git rev-parse --short=12 HEAD)"
build_image() {
  DOCKER_BUILDKIT=1 docker build --build-arg RUST_VERSION="$RUST_VERSION" --build-arg NODE_MAJOR="$NODE_MAJOR" \
    --build-arg CARGO_BUILD_JOBS="$JOBS" -t "$IMAGE_TAG" .
  echo "image: $IMAGE_TAG, $(docker image inspect --format '{{.Size}}' "$IMAGE_TAG") bytes"
}

wait_healthy() { # port, seconds
  for _ in $(seq 1 $(($2 * 10))); do
    curl -fsS "http://127.0.0.1:$1/healthz" >/dev/null 2>&1 && return 0
    sleep 0.1
  done
  return 1
}

report() { echo "VALIDATED action=$1 sha=$EXPECT_SHA arch=$(uname -m) result=PASS"; }

action=${1:?"usage: pi-remote.sh check|test|build|docker|run|bench"}
echo "pi-remote: $action at $EXPECT_SHA ($(uname -m)), jobs=$JOBS nice=$NICE mem=$MEMORY rust=$RUST_VERSION node=$NODE_MAJOR"

case "$action" in
  check)
    ensure_volumes
    ensure_rust_image
    web 'corepack pnpm install --frozen-lockfile --store-dir /cache/pnpm-store && corepack pnpm format:check && corepack pnpm lint && corepack pnpm typecheck'
    rust 'cargo fmt --all --check && cargo clippy --workspace --all-targets --locked -- -D warnings'
    report check
    ;;
  test)
    ensure_volumes
    ensure_rust_image
    web 'corepack pnpm install --frozen-lockfile --store-dir /cache/pnpm-store && corepack pnpm test'
    rust 'cargo test --workspace --locked'
    report test
    ;;
  build)
    ensure_volumes
    ensure_rust_image
    web 'corepack pnpm install --frozen-lockfile --store-dir /cache/pnpm-store && corepack pnpm build'
    rust 'cargo build --release --locked -p dayplan-server && scripts/smoke.sh /cache/target/release/dayplan-server'
    report build
    ;;
  bench)
    # Cold release build of the storage crate (separate target dir, removed afterwards) and the
    # M1 latency baseline. Local-FS numbers use the docker volume's disk, not tmpfs.
    ensure_volumes
    ensure_rust_image
    rust 'rm -rf /cache/target-cold /cache/bench && mkdir -p /cache/bench \
      && start=$(date +%s) && CARGO_TARGET_DIR=/cache/target-cold cargo build --release --locked -p byos-storage \
      && echo "cold release build of byos-storage (jobs=$CARGO_BUILD_JOBS): $(( $(date +%s) - start )) s" \
      && rm -rf /cache/target-cold \
      && BENCH_DIR=/cache/bench cargo run --release --locked -p byos-storage --example storage_bench; rm -rf /cache/bench'
    report bench
    ;;
  docker)
    tag=$IMAGE_TAG
    name=dayplan-it-smoke
    port=18081
    trap 'docker rm -f "$name" >/dev/null 2>&1 || true' EXIT
    build_image
    # Hardened like production will be; bound to loopback only; fixed name so runs cannot pile up.
    # /data is a throwaway tmpfs owned by the image's nonroot user (no volume is left behind).
    docker run -d --name "$name" --memory 256m --cpus 1 --read-only --cap-drop ALL \
      --security-opt no-new-privileges --tmpfs /data:rw,uid=65532,gid=65532,mode=700,size=64m \
      -e DAYPLAN_STORAGE=local -e DAYPLAN_RP_ID=localhost -e "DAYPLAN_ORIGIN=http://localhost:${port}" \
      -p "127.0.0.1:${port}:8080" "$tag" >/dev/null
    wait_healthy "$port" 10 || { docker logs "$name" >&2; die "container did not become healthy"; }
    [ "$(curl -fsS "http://127.0.0.1:${port}/healthz")" = "ok" ] || die "/healthz is not ok"
    curl -fsS "http://127.0.0.1:${port}/" | grep -q '<div id="root">' || die "UI not served from the image"
    sleep 5
    echo "idle usage: $(docker stats --no-stream --format '{{.MemUsage}} mem, {{.CPUPerc}} cpu' "$name")"
    docker stop -t 10 "$name" >/dev/null
    code=$(docker inspect --format '{{.State.ExitCode}}' "$name")
    [ "$code" = 0 ] || die "container exit code $code on docker stop (expected graceful 0)"
    report docker
    ;;
  run)
    # Persistent integration container: local-FS storage in the named volume dayplan-it-data (never deleted
    # by these scripts), loopback-only port, no Nextcloud credentials. Reach it with an SSH tunnel.
    name=dayplan-it-app
    port=18480
    build_image
    docker volume create dayplan-it-data >/dev/null
    docker rm -f "$name" >/dev/null 2>&1 || true
    docker run -d --name "$name" --memory 256m --cpus 1 --read-only --cap-drop ALL \
      --security-opt no-new-privileges -v dayplan-it-data:/data \
      -e DAYPLAN_STORAGE=local -e DAYPLAN_RP_ID=localhost -e "DAYPLAN_ORIGIN=http://localhost:${port}" \
      -p "127.0.0.1:${port}:8080" "$IMAGE_TAG" >/dev/null
    wait_healthy "$port" 15 || { docker logs "$name" >&2; die "container did not become healthy"; }
    echo "running: $name ($IMAGE_TAG), healthy on 127.0.0.1:${port} (Pi loopback only)"
    code=$(docker logs "$name" 2>&1 | grep -i 'setup code' | head -3 || true)
    if [ -n "$code" ]; then
      echo "== one-time setup code (also in 'make pi-logs') =="
      echo "$code"
    else
      echo "no setup code in the log (an owner passkey is probably already registered)"
    fi
    report run
    ;;
  *) die "unknown action '$action'" ;;
esac
