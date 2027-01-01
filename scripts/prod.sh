#!/usr/bin/env bash
# Mac-side driver for a remote PRODUCTION DayPlan deployment (configured outside Git).
# Usage: scripts/prod.sh {deploy|update|start|stop|restart|status|logs|backup|rollback|restore <file>}
#
# Separate from scripts/pi.sh (integration): different checkout ($PROD_DIR/src), Compose project
# (dayplan-prod), container, data and credentials. Git sync is fetch + fast-forward-only, verified by exact SHA;
# the deployed commit must already be on origin/$PI_BRANCH.
set -euo pipefail
cd "$(dirname "$0")/.."

# Optional private overrides kept strictly outside Git.
DEPLOY_ENV=${DAYPLAN_DEPLOY_ENV:-$HOME/.config/dayplan/deploy.env}
if [ -f "$DEPLOY_ENV" ]; then
  # shellcheck disable=SC1090
  . "$DEPLOY_ENV"
fi

PI_HOST=${PI_HOST:-your-server}
PROD_DIR=${PROD_DIR:-/opt/dayplan-prod}
PI_BRANCH=${PI_BRANCH:-dev}

die() { echo "prod: error: $*" >&2; exit 1; }
require() { [[ $2 =~ $1 ]] || die "invalid $3: '$2'"; }
require '^[A-Za-z0-9._-]+$' "$PI_HOST" PI_HOST
require '^/[A-Za-z0-9._/-]+$' "$PROD_DIR" PROD_DIR
require '^[A-Za-z0-9._/-]+$' "$PI_BRANCH" PI_BRANCH

ssh_pi() { ssh -o BatchMode=yes -o ConnectTimeout=10 -o ServerAliveInterval=30 "$PI_HOST" "$@"; }

# The revision to deploy: HEAD or an explicit SHA, which must already be on origin/$PI_BRANCH.
intended_sha() {
  local sha
  sha=$(git rev-parse --verify --quiet "${1:-HEAD}^{commit}") || die "'${1:-HEAD}' is not a commit"
  git fetch --quiet origin
  git merge-base --is-ancestor "$sha" "origin/$PI_BRANCH" || die "$sha is not on origin/$PI_BRANCH; commit and push first"
  echo "$sha"
}

# Clone (first time) or fast-forward the production checkout to exactly $1; verify the SHA.
sync_checkout() {
  local sha=$1 url
  url=$(git remote get-url origin)
  require '^[A-Za-z0-9._@:/-]+$' "$url" 'origin URL'
  ssh_pi "bash -s -- '$PROD_DIR' '$PI_BRANCH' '$sha' '$url'" <<'REMOTE'
set -euo pipefail
dir=$1 branch=$2 want=$3 url=$4
die() { echo "prod-sync (remote): $*" >&2; exit 1; }
export GIT_SSH_COMMAND='ssh -o BatchMode=yes -o ConnectTimeout=10'
mkdir -p "$dir"; chmod 700 "$dir"
if [ ! -d "$dir/src/.git" ]; then
  git clone --quiet --branch "$branch" "$url" "$dir/src" || die "clone failed"
fi
cd "$dir/src"
[ "$(git remote get-url origin)" = "$url" ] || die "origin differs from the Mac repository's origin"
[ -z "$(git status --porcelain)" ] || die "production checkout is not clean; refusing"
git fetch --quiet origin || die "git fetch failed"
git cat-file -e "$want^{commit}" 2>/dev/null || die "commit $want not available after fetch"
[ "$(git branch --show-current)" = "$branch" ] || git switch --quiet "$branch"
[ "$(git rev-list --count "origin/$branch..HEAD")" = 0 ] || die "local-only commits; refusing"
git merge-base --is-ancestor HEAD "$want" || die "HEAD is not an ancestor of $want (diverged); refusing"
git merge --ff-only --quiet "$want"
[ "$(git rev-parse HEAD)" = "$want" ] || die "checkout is not at $want after sync"
echo "prod: checkout at $want (clean, fast-forward only)"
REMOTE
}

# Run scripts/prod-remote.sh from the production checkout under a lock.
remote() { # action [args...]
  local action=$1 sha=${EXPECT_SHA:-}
  shift
  ssh_pi "cd '$PROD_DIR/src' && flock -n '$PROD_DIR/.lock' env EXPECT_SHA='$sha' PROD_DIR='$PROD_DIR' scripts/prod-remote.sh '$action' $*"
}

case "${1:-}" in
  deploy | update)
    sha=$(intended_sha "${2:-HEAD}")
    echo "prod: deploying $sha to $PI_HOST:$PROD_DIR"
    sync_checkout "$sha"
    EXPECT_SHA=$sha remote deploy
    ;;
  rollback) remote rollback ;;
  start | stop | restart | status | backup) remote "$1" ;;
  logs) remote logs "${2:-100}" ;;
  restore)
    [[ -n "${2:-}" && "$2" =~ ^[A-Za-z0-9._-]+\.tar\.gz$ ]] || die "usage: $0 restore <backup file name in $PROD_DIR/backups>"
    remote restore "$2"
    ;;
  *) die "usage: $0 {deploy|update [SHA]|start|stop|restart|status|logs [N]|backup|rollback|restore <file>}" ;;
esac
