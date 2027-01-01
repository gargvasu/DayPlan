#!/usr/bin/env bash
# Runs the opt-in real-Nextcloud storage tests with credentials from a private file OUTSIDE the repo.
# Never invoked by `make`, CI or the Pi scripts. See docs/nextcloud-integration-testing.md.
#
# Usage: scripts/nextcloud-live-test.sh [--yes] [env-file]
#   env-file default: ${XDG_CONFIG_HOME:-$HOME/.config}/dayplan/nextcloud-it.env  (must be mode 600)
set -euo pipefail
cd "$(dirname "$0")/.."

yes=no
if [ "${1:-}" = "--yes" ]; then yes=yes; shift; fi
file=${1:-"${XDG_CONFIG_HOME:-$HOME/.config}/dayplan/nextcloud-it.env"}

die() { echo "nextcloud-live-test: $*" >&2; exit 1; }

[ -f "$file" ] || die "credentials file not found: $file (see docs/nextcloud-integration-testing.md)"
real=$(cd "$(dirname "$file")" && pwd -P)/$(basename "$file")
case "$real" in "$(pwd -P)"/*) die "credentials file must live outside the repository" ;; esac
mode=$(stat -f %Lp "$file" 2>/dev/null || stat -c %a "$file")
[ "$mode" = 600 ] || die "$file must be mode 600 (is $mode): chmod 600 '$file'"
[ "$(stat -f %u "$file" 2>/dev/null || stat -c %u "$file")" = "$(id -u)" ] || die "$file is not owned by you"

# Load in a subshell-scoped way; nothing is echoed except the non-secret URL and user.
set -a
# shellcheck disable=SC1090
. "$file"
set +a
for v in BYOS_IT_URL BYOS_IT_USER BYOS_IT_APP_PASSWORD BYOS_IT_CONFIRM; do
  [ -n "${!v:-}" ] || die "$v is missing from $file"
done

echo "About to run WRITE tests against:"
echo "  url:  $BYOS_IT_URL"
echo "  user: $BYOS_IT_USER"
if [ "$yes" != yes ]; then
  read -r -p "Type 'yes' to continue: " answer
  [ "$answer" = yes ] || die "aborted"
fi
exec cargo test -p byos-storage --test nextcloud_live --locked -- --ignored --test-threads=1
