#!/usr/bin/env bash
# Runs ON the Raspberry Pi from the production checkout ($PROD_DIR/src). Started by scripts/prod.sh; not for
# direct use. Usage: prod-remote.sh {deploy|rollback|start|stop|restart|status|logs [N]|backup|restore <file>}
#
# Production layout (all under $PROD_DIR, mode 700, owned by the deploy user):
#   src/            production checkout (fast-forward only, pinned to the deployed SHA)
#   compose.yaml    copy of deploy/compose.production.yml for the deployed SHA
#   .env            non-secret settings (image tag, uid/gid, port, hostname, dirs, storage backend), mode 600
#   data/storage    local task data (kept as backup/rollback copy when using WebDAV)
#   data/auth       passkey credentials (credentials.json)
#   secrets/        protected runtime secrets (e.g. webdav_password, mode 600), mounted read-only; never backed up here
#   backups/        dayplan-prod-<UTC>-<sha12>.tar.gz (+ .sha256), mode 600
#   state/          current, previous (deployed SHAs), deploy.log
# Images dayplan-prod/app:<sha12> are never pruned here, so rollback needs no rebuild.
set -Eeuo pipefail
umask 077
trap 'echo "prod-remote: command failed at line $LINENO" >&2' ERR

: "${PROD_DIR:?PROD_DIR must be set by scripts/prod.sh}"
cd "$PROD_DIR/src"

PROJECT=dayplan-prod
NAME=dayplan-prod-app
DEFAULT_HOSTNAME=dayplan.example.com
DEFAULT_PORT=8080
DEFAULT_TZ=UTC
DATA=$PROD_DIR/data SECRETS=$PROD_DIR/secrets BACKUPS=$PROD_DIR/backups STATE=$PROD_DIR/state
ENVFILE=$PROD_DIR/.env COMPOSEFILE=$PROD_DIR/compose.yaml
KEEP=${KEEP:-14}

die() { echo "prod-remote: $*" >&2; exit 1; }
log() { printf '%s %s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$*" | tee -a "$STATE/deploy.log" >&2; }
compose() { docker compose -p "$PROJECT" --env-file "$ENVFILE" -f "$COMPOSEFILE" "$@"; }
env_get() { [ -f "$ENVFILE" ] || return 0; sed -n "s/^$1=//p" "$ENVFILE" | tail -n 1; }
read_state() { if [ -s "$STATE/$1" ]; then cat "$STATE/$1"; fi; }

[[ $KEEP =~ ^[0-9]+$ && $KEEP -ge 1 ]] || die "KEEP must be an integer >= 1"

ensure_dirs() {
  mkdir -p "$DATA/storage" "$DATA/auth" "$SECRETS" "$BACKUPS" "$STATE"
  chmod 700 "$PROD_DIR" "$DATA" "$DATA/storage" "$DATA/auth" "$SECRETS" "$BACKUPS" "$STATE"
}

write_env() { # image-tag
  local host port tz storage persistence mode wd_create_verified wd_verified etag_unique mutable_cas req_verified secrets_dir wd_url wd_user wd_pw_file apple_cfg_file
  host=$(env_get DAYPLAN_HOSTNAME); host=${host:-$DEFAULT_HOSTNAME}
  port=$(env_get DAYPLAN_HOST_PORT); port=${port:-$DEFAULT_PORT}
  tz=$(env_get DAYPLAN_TIMEZONE); tz=${tz:-$DEFAULT_TZ}
  storage=$(env_get DAYPLAN_STORAGE); storage=${storage:-local}
  persistence=$(env_get DAYPLAN_PERSISTENCE); persistence=${persistence:-mutable}
  mode=$(env_get DAYPLAN_CONSISTENCY_MODE); mode=${mode:-strict_remote}
  wd_create_verified=$(env_get DAYPLAN_WEBDAV_CONDITIONAL_CREATE_VERIFIED); wd_create_verified=${wd_create_verified:-false}
  wd_verified=$(env_get DAYPLAN_WEBDAV_CONDITIONAL_VERIFIED); wd_verified=${wd_verified:-false}
  etag_unique=$(env_get DAYPLAN_WEBDAV_ETAG_UNIQUE); etag_unique=${etag_unique:-unverified}
  mutable_cas=$(env_get DAYPLAN_WEBDAV_MUTABLE_CAS); mutable_cas=${mutable_cas:-unverified}
  req_verified=$(env_get DAYPLAN_STORAGE_REQUIRE_VERIFIED_CONDITIONAL); req_verified=${req_verified:-false}
  secrets_dir=$(env_get DAYPLAN_SECRETS_DIR); secrets_dir=${secrets_dir:-$SECRETS}
  wd_url=$(env_get DAYPLAN_WEBDAV_URL)
  wd_user=$(env_get DAYPLAN_WEBDAV_USER)
  wd_pw_file=$(env_get DAYPLAN_WEBDAV_PASSWORD_FILE)
  apple_cfg_file=$(env_get DAYPLAN_APPLE_CONFIG_FILE)
  [[ $host =~ ^[a-z0-9.-]+$ && $port =~ ^[0-9]+$ && $tz =~ ^[A-Za-z0-9_/+-]+$ ]] || die "invalid value in $ENVFILE"
  [[ $storage = local || $storage = webdav ]] || die "DAYPLAN_STORAGE must be local or webdav"
  [[ $persistence = mutable || $persistence = immutable_revisions ]] || die "invalid DAYPLAN_PERSISTENCE"
  [[ $mode = strict_remote || $mode = durable_buffered || $mode = local_first ]] || die "invalid DAYPLAN_CONSISTENCY_MODE"
  [[ $wd_create_verified = true || $wd_create_verified = false ]] || die "DAYPLAN_WEBDAV_CONDITIONAL_CREATE_VERIFIED must be true or false"
  [[ $wd_verified = true || $wd_verified = false ]] || die "DAYPLAN_WEBDAV_CONDITIONAL_VERIFIED must be true or false"
  [[ $etag_unique =~ ^(advertised|verified|unverified|not_guaranteed)$ ]] || die "invalid DAYPLAN_WEBDAV_ETAG_UNIQUE"
  [[ $mutable_cas =~ ^(advertised|verified|unverified|not_guaranteed)$ ]] || die "invalid DAYPLAN_WEBDAV_MUTABLE_CAS"
  [[ $req_verified = true || $req_verified = false ]] || die "DAYPLAN_STORAGE_REQUIRE_VERIFIED_CONDITIONAL must be true or false"
  [[ $secrets_dir =~ ^/[A-Za-z0-9._/-]+$ ]] || die "invalid DAYPLAN_SECRETS_DIR"
  if [ -n "$apple_cfg_file" ]; then
    [[ $apple_cfg_file =~ ^/run/secrets/[A-Za-z0-9._-]+$ ]] || die "DAYPLAN_APPLE_CONFIG_FILE must be under /run/secrets/"
  fi
  if [ "$storage" = webdav ]; then
    [[ $wd_url =~ ^https://[A-Za-z0-9._~:/@%+-]+$ ]] || die "invalid or non-HTTPS DAYPLAN_WEBDAV_URL"
    [[ -n $wd_user && $wd_user =~ ^[A-Za-z0-9._@+-]+$ ]] || die "invalid DAYPLAN_WEBDAV_USER"
    [[ $wd_pw_file =~ ^/run/secrets/[A-Za-z0-9._-]+$ ]] || die "DAYPLAN_WEBDAV_PASSWORD_FILE must be under /run/secrets/"
  fi
  {
    echo "DAYPLAN_IMAGE=$1"
    echo "DAYPLAN_UID=$(id -u)"
    echo "DAYPLAN_GID=$(id -g)"
    echo "DAYPLAN_HOST_PORT=$port"
    echo "DAYPLAN_HOSTNAME=$host"
    echo "DAYPLAN_DATA_DIR=$DATA"
    echo "DAYPLAN_SECRETS_DIR=$secrets_dir"
    echo "DAYPLAN_TIMEZONE=$tz"
    echo "DAYPLAN_STORAGE=$storage"
    echo "DAYPLAN_PERSISTENCE=$persistence"
    echo "DAYPLAN_CONSISTENCY_MODE=$mode"
    echo "DAYPLAN_WEBDAV_CONDITIONAL_CREATE_VERIFIED=$wd_create_verified"
    echo "DAYPLAN_WEBDAV_CONDITIONAL_VERIFIED=$wd_verified"
    echo "DAYPLAN_WEBDAV_ETAG_UNIQUE=$etag_unique"
    echo "DAYPLAN_WEBDAV_MUTABLE_CAS=$mutable_cas"
    echo "DAYPLAN_STORAGE_REQUIRE_VERIFIED_CONDITIONAL=$req_verified"
    if [ -n "$apple_cfg_file" ]; then
      echo "DAYPLAN_APPLE_CONFIG_FILE=$apple_cfg_file"
    fi
    if [ "$storage" = webdav ]; then
      echo "DAYPLAN_WEBDAV_URL=$wd_url"
      echo "DAYPLAN_WEBDAV_USER=$wd_user"
      echo "DAYPLAN_WEBDAV_PASSWORD_FILE=$wd_pw_file"
    fi
  } >"$ENVFILE.new"
  chmod 600 "$ENVFILE.new"
  mv -f "$ENVFILE.new" "$ENVFILE"
}

wait_healthy() { # seconds
  local i status state
  for i in $(seq 1 "$1"); do
    state=$(docker inspect --format '{{.State.Status}}' "$NAME" 2>/dev/null || echo missing)
    status=$(docker inspect --format '{{if .State.Health}}{{.State.Health.Status}}{{end}}' "$NAME" 2>/dev/null || true)
    if [ "$status" = healthy ]; then return 0; fi
    if [ "$state" = exited ] || [ "$state" = dead ]; then return 1; fi
    sleep 1
  done
  return 1
}

current_sha12() { read_state current | cut -c1-12; }

do_backup() { # echoes the backup path
  ensure_dirs
  local ts name tmp f cur
  ts=$(date -u +%Y%m%dT%H%M%SZ)
  cur=$(current_sha12)
  name="dayplan-prod-$ts-${cur:-nodeploy}"
  tmp="$BACKUPS/.$name.tmp"
  # Both files are replaced atomically by the app (write temp + rename), so a copy taken while it runs is consistent per file.
  tar -C "$DATA" -czf "$tmp" storage auth
  tar -tzf "$tmp" >/dev/null || { rm -f "$tmp"; die "backup archive failed verification"; }
  mv "$tmp" "$BACKUPS/$name.tar.gz"
  (cd "$BACKUPS" && sha256sum "$name.tar.gz" >"$name.tar.gz.sha256")
  chmod 600 "$BACKUPS/$name.tar.gz" "$BACKUPS/$name.tar.gz.sha256"
  # Prune only our own regular backups beyond the newest $KEEP (names are timestamped, so sorted == chronological).
  ls -1 "$BACKUPS" | grep -E '^dayplan-prod-[0-9]{8}T[0-9]{6}Z-[0-9a-z]+\.tar\.gz$' | sort | head -n "-$KEEP" | while read -r f; do
    rm -f -- "$BACKUPS/$f" "$BACKUPS/$f.sha256"
  done
  echo "$BACKUPS/$name.tar.gz"
}

switch_to() { # sha12 -> point .env at the image, start, wait; returns 1 if unhealthy
  write_env "dayplan-prod/app:$1"
  compose config -q
  compose up -d --no-build
  wait_healthy 60
}

running() { docker ps -q --filter "name=^$NAME\$" | grep -q .; }

action=${1:?"usage: prod-remote.sh deploy|rollback|start|stop|restart|status|logs|backup|restore"}

case "$action" in
  deploy)
    : "${EXPECT_SHA:?EXPECT_SHA must be set by scripts/prod.sh}"
    [ "$(git rev-parse HEAD)" = "$EXPECT_SHA" ] || die "checkout is at $(git rev-parse HEAD), expected $EXPECT_SHA"
    [ -z "$(git status --porcelain)" ] || die "production checkout is not clean"
    new=$(git rev-parse --short=12 HEAD)
    image="dayplan-prod/app:$new"
    ensure_dirs
    old=$(current_sha12)
    port=$(env_get DAYPLAN_HOST_PORT); port=${port:-$DEFAULT_PORT}
    if ss -ltn "sport = :$port" 2>/dev/null | grep -q LISTEN && ! running; then
      die "port $port is in use by something other than $NAME"
    fi
    if ! docker image inspect "$image" >/dev/null 2>&1; then
      avail_kb=$(awk '/MemAvailable/{print $2}' /proc/meminfo)
      [ "$avail_kb" -ge 2500000 ] || die "only $((avail_kb / 1024)) MiB available; need >= 2500 MiB to build"
      RUST_VERSION=$(sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml)
      NODE_MAJOR=$(tr -d '[:space:]' <.node-version)
      [ -n "$RUST_VERSION" ] && [ -n "$NODE_MAJOR" ] || die "cannot read toolchain versions"
      log "build $image (rust $RUST_VERSION, node $NODE_MAJOR)"
      DOCKER_BUILDKIT=1 nice -n 10 docker build --build-arg RUST_VERSION="$RUST_VERSION" --build-arg NODE_MAJOR="$NODE_MAJOR" \
        --build-arg CARGO_BUILD_JOBS=2 --label "org.opencontainers.image.revision=$EXPECT_SHA" -t "$image" .
    fi
    if running; then
      echo "pre-deploy backup: $(do_backup)"
    fi
    cp deploy/compose.production.yml "$COMPOSEFILE.new" && chmod 600 "$COMPOSEFILE.new" && mv -f "$COMPOSEFILE.new" "$COMPOSEFILE"
    log "deploy $new (previous: ${old:-none})"
    if switch_to "$new"; then
      if [ -n "$old" ] && [ "$old" != "$new" ]; then echo "$old" >"$STATE/previous"; fi
      echo "$EXPECT_SHA" >"$STATE/current"
      log "deploy $new OK"
      echo "DEPLOYED sha=$EXPECT_SHA image=$image container=$NAME"
    else
      log "deploy $new FAILED (container unhealthy)"
      docker logs --tail 30 "$NAME" >&2 || true
      if [ -n "$old" ] && [ "$old" != "$new" ] && docker image inspect "dayplan-prod/app:$old" >/dev/null 2>&1; then
        log "reverting to $old"
        if switch_to "$old"; then log "reverted to $old OK"; else log "revert to $old ALSO FAILED"; fi
      else
        compose stop || true
      fi
      die "deploy failed"
    fi
    ;;
  rollback)
    ensure_dirs
    cur=$(current_sha12); prev=$(read_state previous | cut -c1-12)
    [ -n "$prev" ] || die "no previous deployment recorded"
    docker image inspect "dayplan-prod/app:$prev" >/dev/null 2>&1 || die "image dayplan-prod/app:$prev is gone"
    echo "pre-rollback backup: $(do_backup)"
    log "rollback $cur -> $prev"
    prev_full=$(read_state previous); cur_full=$(read_state current)
    if switch_to "$prev"; then
      echo "$cur_full" >"$STATE/previous"
      echo "$prev_full" >"$STATE/current"
      log "rollback to $prev OK"
      echo "ROLLED BACK to $prev (data is not rolled back; restore a backup separately if needed)"
    else
      log "rollback to $prev FAILED; reverting to $cur"
      switch_to "$cur" || true
      die "rollback failed"
    fi
    ;;
  start)
    [ -f "$ENVFILE" ] || die "not deployed yet; run deploy first"
    compose up -d --no-build
    wait_healthy 60 && echo "started and healthy" || die "container did not become healthy"
    ;;
  stop)
    compose stop && echo "stopped (data and images kept; 'start' or 'deploy' brings it back)"
    ;;
  restart)
    compose restart
    wait_healthy 60 && echo "restarted and healthy" || die "container did not become healthy"
    ;;
  status)
    host=$(env_get DAYPLAN_HOSTNAME); host=${host:-$DEFAULT_HOSTNAME}
    port=$(env_get DAYPLAN_HOST_PORT); port=${port:-$DEFAULT_PORT}
    storage=$(env_get DAYPLAN_STORAGE); storage=${storage:-local}
    echo "current:  $(read_state current)"
    echo "previous: $(read_state previous)"
    if [ "$storage" = webdav ]; then
      echo "storage:  webdav ($(env_get DAYPLAN_WEBDAV_URL))"
    else
      echo "storage:  local ($DATA/storage)"
    fi
    docker inspect --format 'container: {{.Name}} {{.State.Status}} health={{if .State.Health}}{{.State.Health.Status}}{{end}} restarts={{.RestartCount}} started={{.State.StartedAt}}
image:     {{.Config.Image}}
limits:    mem={{.HostConfig.Memory}} nanocpus={{.HostConfig.NanoCpus}} read_only={{.HostConfig.ReadonlyRootfs}} restart={{.HostConfig.RestartPolicy.Name}}' "$NAME" 2>/dev/null || echo "container: not created"
    docker stats --no-stream --format 'usage:     {{.MemUsage}} mem, {{.CPUPerc}} cpu, {{.PIDs}} pids' "$NAME" 2>/dev/null || true
    printf 'loopback:  GET 127.0.0.1:%s/healthz -> %s\n' "$port" "$(curl -sS -m 5 "http://127.0.0.1:$port/healthz" 2>&1 || true)"
    printf 'https:     GET https://%s/healthz -> %s\n' "$host" "$(curl -sS -m 10 -o /dev/null -w '%{http_code} (verify=%{ssl_verify_result})' "https://$host/healthz" 2>&1 || true)"
    if command -v openssl >/dev/null; then
      ip=$(getent ahostsv4 "$host" | awk 'NR==1{print $1}') || ip=""
      echo "cert:      $( (echo | timeout 10 openssl s_client -connect "$ip:443" -servername "$host" 2>/dev/null | openssl x509 -noout -issuer -enddate 2>/dev/null | tr '\n' ' ') || true)"
    fi
    echo "backups:   $( (ls -1 "$BACKUPS" | grep -c '\.tar\.gz$') || true) archive(s), newest: $( (ls -1 "$BACKUPS" | grep '\.tar\.gz$' | sort | tail -n 1) || true)"
    ;;
  logs)
    n=${2:-100}; [[ $n =~ ^[0-9]+$ ]] || die "invalid line count"
    docker logs --tail "$n" "$NAME" 2>&1
    ;;
  backup)
    ensure_dirs
    echo "backup: $(do_backup)"
    ;;
  restore)
    f=${2:?"usage: restore <backup file name>"}
    [[ $f =~ ^dayplan-prod-[0-9]{8}T[0-9]{6}Z-[0-9a-z]+\.tar\.gz$ ]] || die "invalid backup name"
    [ -f "$BACKUPS/$f" ] || die "$BACKUPS/$f not found"
    if [ -f "$BACKUPS/$f.sha256" ]; then (cd "$BACKUPS" && sha256sum -c --quiet "$f.sha256") || die "checksum mismatch"; fi
    # Only storage/ and auth/ entries, no absolute or parent paths.
    if tar -tzf "$BACKUPS/$f" | grep -Evq '^(storage|auth)(/|$)'; then die "archive has unexpected paths"; fi
    if tar -tzf "$BACKUPS/$f" | grep -Eq '(^|/)\.\.(/|$)|^/'; then die "archive has unsafe paths"; fi
    echo "pre-restore backup: $(do_backup)"
    compose stop
    ts=$(date -u +%Y%m%dT%H%M%SZ)
    mkdir -p "$DATA/.pre-restore-$ts"
    mv "$DATA/storage" "$DATA/auth" "$DATA/.pre-restore-$ts/"
    mkdir -p "$DATA/storage" "$DATA/auth"
    tar -C "$DATA" -xzf "$BACKUPS/$f" --no-same-owner
    chmod 700 "$DATA/storage" "$DATA/auth"
    log "restore $f (previous data kept in $DATA/.pre-restore-$ts)"
    compose up -d --no-build
    wait_healthy 60 && echo "restored from $f; previous data kept in $DATA/.pre-restore-$ts" || die "container unhealthy after restore"
    ;;
  *) die "unknown action '$action'" ;;
esac
