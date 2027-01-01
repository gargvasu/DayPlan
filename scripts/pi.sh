#!/usr/bin/env bash
# Mac-side driver for Raspberry Pi (Linux ARM64) integration validation.
# Usage: scripts/pi.sh {info|sync|check|test|build|docker|run|stop|logs|bench|validate}
#
# Guarantees: only existing SSH config is used (no keys/hosts hard-coded); Git sync is
# fetch + fast-forward-only (never reset/clean/stash); validation runs against an exact,
# verified SHA; overlapping runs are refused. Details: docs/development-workflow.md.
set -euo pipefail
cd "$(dirname "$0")/.."

# Optional private overrides kept strictly outside Git.
DEPLOY_ENV=${DAYPLAN_DEPLOY_ENV:-$HOME/.config/dayplan/deploy.env}
if [ -f "$DEPLOY_ENV" ]; then
  # shellcheck disable=SC1090
  . "$DEPLOY_ENV"
fi

PI_HOST=${PI_HOST:-your-server}
PI_REPO=${PI_REPO:-/opt/dayplan}
PI_BRANCH=${PI_BRANCH:-dev}
PI_BUILD_JOBS=${PI_BUILD_JOBS:-2}
PI_NICE=${PI_NICE:-10}

die() { echo "pi: error: $*" >&2; exit 1; }
require() { [[ $2 =~ $1 ]] || die "invalid $3: '$2'"; }
# Values are interpolated into remote commands, so allow only boring characters.
require '^[A-Za-z0-9._-]+$' "$PI_HOST" PI_HOST
require '^/[A-Za-z0-9._/-]+$' "$PI_REPO" PI_REPO
require '^[A-Za-z0-9._/-]+$' "$PI_BRANCH" PI_BRANCH
require '^[1-9][0-9]*$' "$PI_BUILD_JOBS" PI_BUILD_JOBS
require '^[0-9]+$' "$PI_NICE" PI_NICE

ssh_pi() { ssh -o BatchMode=yes -o ConnectTimeout=10 -o ServerAliveInterval=30 "$PI_HOST" "$@"; }

origin_url() { git remote get-url origin; }

# The revision under test: local HEAD (or an explicit PI_SHA), which must already be on
# origin/$PI_BRANCH. `validate` pins PI_SHA once so later commits cannot change a run mid-way.
intended_sha() {
  local sha
  sha=$(git rev-parse --verify --quiet "${PI_SHA:-HEAD}^{commit}") || die "PI_SHA '${PI_SHA:-}' is not a commit"
  git fetch --quiet origin
  git rev-parse --verify --quiet "origin/$PI_BRANCH" >/dev/null \
    || die "origin/$PI_BRANCH does not exist; push the $PI_BRANCH branch first"
  git merge-base --is-ancestor "$sha" "origin/$PI_BRANCH" \
    || die "HEAD $sha is not on origin/$PI_BRANCH; commit and push first"
  if [ -n "$(git status --porcelain)" ]; then
    echo "pi: warning: Mac working tree has uncommitted changes; only the pushed commit is validated" >&2
  fi
  echo "$sha"
}

cmd_info() {
  ssh_pi "cd '$PI_REPO' && bash -s" <<'REMOTE'
echo "== repository =="
echo "path:    $(pwd)"
echo "branch:  $(git branch --show-current)"
echo "HEAD:    $(git rev-parse --short=12 HEAD 2>/dev/null || echo '(no commits yet)')"
echo "origin:  $(git remote get-url origin | sed 's#//[^@/]*@#//***@#')"
echo "status:  $(git status --porcelain | wc -l | tr -d ' ') changed path(s)"
if GIT_SSH_COMMAND='ssh -o BatchMode=yes -o ConnectTimeout=10' timeout 25 git ls-remote --heads origin >/tmp/dayplan-lsremote.$$ 2>&1; then
  echo "github:  reachable, $(wc -l </tmp/dayplan-lsremote.$$ | tr -d ' ') remote branch(es)"
else
  echo "github:  NOT reachable from the Pi (fetch will fail): $(head -1 /tmp/dayplan-lsremote.$$)"
fi
rm -f /tmp/dayplan-lsremote.$$
echo "== host =="
echo "kernel:  $(uname -srm)"
echo "cores:   $(nproc)"
echo "load:    $(cut -d' ' -f1-3 /proc/loadavg)"
echo "memory:  $(awk '/MemTotal/{t=$2}/MemAvailable/{a=$2}END{printf "%d MiB available of %d MiB", a/1024, t/1024}' /proc/meminfo)"
echo "disk:    $(df -h / | awk 'NR==2{print $4" free of "$2}')"
echo "== tooling (host) =="
for t in docker git make flock; do printf '%-8s' "$t"; command -v "$t" >/dev/null && echo yes || echo MISSING; done
for t in rustc cargo node pnpm; do printf '%-8s' "$t"; command -v "$t" >/dev/null && echo "yes (host)" || echo "no (not needed: validation runs in containers)"; done
echo "docker:  $(docker --version)"
echo "compose: $(docker compose version | head -1)"
echo "buildx:  $(docker buildx version | cut -d' ' -f1-2)"
echo "running containers: $(docker ps -q | wc -l | tr -d ' ') (not touched by DayPlan validation)"
echo "dayplan volumes: $(docker volume ls -q | grep -c '^dayplan-it-' || true)"
REMOTE
}

cmd_sync() {
  local sha url
  sha=$(intended_sha)
  url=$(origin_url)
  require '^[A-Za-z0-9._@:/-]+$' "$url" 'origin URL'
  echo "pi: syncing $PI_HOST:$PI_REPO to $sha ($PI_BRANCH)"
  ssh_pi "cd '$PI_REPO' && bash -s -- '$PI_REPO' '$PI_BRANCH' '$sha' '$url'" <<'REMOTE'
set -euo pipefail
repo=$1 branch=$2 want=$3 url=$4
die() { echo "pi-sync (remote): $*" >&2; exit 1; }

[ "$(git rev-parse --show-toplevel)" = "$repo" ] || die "$repo is not a git repository root"
[ "$(git remote get-url origin)" = "$url" ] || die "origin differs from the Mac repository's origin"

# Refuse to touch a checkout that backs a running container (i.e. could be production).
mounts=$(docker ps -q | xargs -r docker inspect --format '{{range .Mounts}}{{println .Source}}{{end}}{{index .Config.Labels "com.docker.compose.project.working_dir"}}' 2>/dev/null || true)
if printf '%s\n' "$mounts" | grep -qF -e "$repo"; then die "a running container references $repo; refusing to treat it as an integration checkout"; fi

[ -z "$(git status --porcelain)" ] || die "working tree is not clean; refusing to continue:
$(git status --short)"

GIT_SSH_COMMAND='ssh -o BatchMode=yes -o ConnectTimeout=10' git fetch --quiet origin \
  || die "git fetch origin failed (the Pi needs read access to GitHub; not configured by this script)"
git rev-parse --verify --quiet "origin/$branch" >/dev/null || die "origin/$branch not found after fetch"
git cat-file -e "$want^{commit}" 2>/dev/null || die "commit $want is not available after fetch"

if [ "$(git branch --show-current)" != "$branch" ]; then
  if git show-ref --verify --quiet "refs/heads/$branch"; then
    git switch "$branch"
  else
    git switch -c "$branch" --track "origin/$branch"
  fi
fi

# Anything unexpected here means a human should look; never "fix" it automatically.
if git rev-parse --verify --quiet HEAD >/dev/null; then
  [ "$(git rev-list --count "origin/$branch..HEAD")" = 0 ] || die "local-only commits on $branch; refusing"
  git merge-base --is-ancestor HEAD "$want" || die "HEAD is not an ancestor of $want (diverged); refusing"
fi
git merge --ff-only --quiet "$want"
got=$(git rev-parse HEAD)
[ "$got" = "$want" ] || die "after sync HEAD is $got, expected $want"
echo "pi: checkout at $got on $(git branch --show-current), tree clean"
REMOTE
}

# Run scripts/pi-remote.sh from the synced checkout, pinned to the intended SHA, under a lock.
remote_run() {
  local action=$1 sha
  sha=$(intended_sha)
  ssh_pi "cd '$PI_REPO' && [ \"\$(git rev-parse HEAD)\" = '$sha' ]" \
    || die "Pi checkout is not at $sha; run 'make pi-sync' first"
  echo "pi: running '$action' on $PI_HOST at $sha"
  ssh_pi "cd '$PI_REPO' && flock -n .git/dayplan-it.lock env EXPECT_SHA='$sha' PI_BUILD_JOBS='$PI_BUILD_JOBS' PI_NICE='$PI_NICE' scripts/pi-remote.sh '$action'" \
    || { rc=$?; [ "$rc" -ne 1 ] || echo "pi: (exit 1 may also mean another validation run holds the lock)" >&2; exit "$rc"; }
}

# Integration container controls: only the fixed name dayplan-it-app; the data volume is never removed.
cmd_stop() {
  ssh_pi "docker rm -f dayplan-it-app >/dev/null 2>&1 && echo 'pi: stopped and removed dayplan-it-app (volume dayplan-it-data kept)' || echo 'pi: dayplan-it-app was not running'"
}
cmd_logs() { ssh_pi "docker logs --tail 100 dayplan-it-app 2>&1"; }

case "${1:-}" in
  info) cmd_info ;;
  sync) cmd_sync ;;
  run)
    remote_run run
    echo
    echo "Open it from the Mac (the container listens on the Pi's loopback only):"
    echo "  ssh -L 18480:127.0.0.1:18480 $PI_HOST"
    echo "  then browse to http://localhost:18480   (passkeys work on http://localhost;"
    echo "  a real iPhone needs an HTTPS hostname, which is out of scope until the hardening phase)"
    echo "Logs: make pi-logs   Stop: make pi-stop (keeps the dayplan-it-data volume)"
    ;;
  check | test | build | docker | bench) remote_run "$1" ;;
  stop) cmd_stop ;;
  logs) cmd_logs ;;
  validate)
    PI_SHA=$(intended_sha)
    export PI_SHA
    cmd_sync
    remote_run check
    remote_run test
    remote_run build
    ;;
  *) die "usage: $0 {info|sync|check|test|build|docker|run|stop|logs|bench|validate}" ;;
esac
