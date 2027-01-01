#!/usr/bin/env bash
# Redacted secret scanner for DayPlan. Never prints matched secret values.
# Uses gitleaks if installed, plus a built-in pattern scan across tracked files,
# staged changes, git history (recent/all reachable commits), and .dockerignore checks.
set -euo pipefail
cd "$(dirname "$0")/.."

fail=0
report() {
  echo "secrets-check: FAIL: $*" >&2
  fail=1
}

# 1. Verify critical .dockerignore exclusions exist.
for req in 'secrets' '*.p8' 'AuthKey_*.p8' '*.pem' '*.key' 'apple_auth.env' 'credentials.json' '.env'; do
  if ! grep -Fxq "$req" .dockerignore; then
    report ".dockerignore is missing required exclusion: $req"
  fi
done

# 2. Verify no forbidden secret files are tracked or staged.
FORBIDDEN_FILES='(^|/)(secrets/.*|apple_auth\.env|credentials\.json|AuthKey_[^/]*\.p8|.*\.p8|.*\.pem|.*\.key|\.env(\..*)?)$'
check_paths() {
  local label=$1
  while IFS= read -r path; do
    [ -z "$path" ] && continue
    [ "$path" = ".env.example" ] && continue
    if printf '%s\n' "$path" | grep -Eq "$FORBIDDEN_FILES"; then
      report "$label contains forbidden file path: $path"
    fi
  done
}
git ls-files | check_paths "tracked files"
git diff --cached --name-only | check_paths "staged files"

# 3. Redacted content pattern scan (prints rule + file/commit only, NEVER matched content).
PATTERNS=(
  "private_key:-----BEGIN (EC |RSA |OPENSSH )?PRIVATE KEY-----"
  "apple_auth_key_id:AuthKey_[A-Z0-9]{10}\.p8"
  "jwt_token:eyJ[A-Za-z0-9_-]{15,}\.eyJ[A-Za-z0-9_-]{15,}\.[A-Za-z0-9_-]{15,}"
  "nextcloud_app_pw:BYOS_IT_APP_PASSWORD=['\"]?[A-Za-z0-9-]{20,}"
)

scan_tracked() {
  for entry in "${PATTERNS[@]}"; do
    local name=${entry%%:*}
    local regex=${entry#*:}
    # Ignore this scanner script itself (it contains the regex literals).
    while IFS= read -r match; do
      [ -z "$match" ] && continue
      report "tracked file matches rule '$name': $match"
    done < <(git grep -l -E "$regex" -- . ':!scripts/secrets-check.sh' ':!crates/*/tests/*' 2>/dev/null || true)
  done
}
scan_tracked

scan_staged() {
  local diff_tmp
  diff_tmp=$(mktemp)
  trap 'rm -f "$diff_tmp"' RETURN
  git diff --cached -U0 -- . ':!scripts/secrets-check.sh' ':!crates/*/tests/*' >"$diff_tmp"
  for entry in "${PATTERNS[@]}"; do
    local name=${entry%%:*}
    local regex=${entry#*:}
    if grep -Eq "^\+.*($regex)" "$diff_tmp"; then
      report "staged diff matches rule '$name' (content redacted)"
    fi
  done
}
scan_staged

# 4. Scan reachable git history for forbidden committed paths and private-key headers.
while IFS= read -r path; do
  [ -z "$path" ] && continue
  [ "$path" = ".env.example" ] && continue
  if printf '%s\n' "$path" | grep -Eq "$FORBIDDEN_FILES"; then
    report "git history contains forbidden path: $path"
  fi
done < <(git log --all --name-only --pretty=format: | sort -u)

for commit in $(git log --all -S "BEGIN PRIVATE KEY" --pretty=format:'%h' -- . ':!scripts/secrets-check.sh' ':!crates/*/tests/*' 2>/dev/null || true); do
  report "git history commit $commit contains private key header (redacted)"
done
for commit in $(git log --all -S "BEGIN EC PRIVATE KEY" --pretty=format:'%h' -- . ':!scripts/secrets-check.sh' ':!crates/*/tests/*' 2>/dev/null || true); do
  report "git history commit $commit contains EC private key header (redacted)"
done

# 5. Optional gitleaks pass if installed locally (with --redact so secret values are never printed).
if command -v gitleaks >/dev/null 2>&1; then
  if ! gitleaks detect --source . --redact --no-banner >/dev/null 2>&1; then
    report "gitleaks detected potential secret(s) (run 'gitleaks detect --redact' for locations)"
  fi
else
  echo "secrets-check: note: gitleaks not installed; ran built-in redacted checks (install with 'brew install gitleaks' for full entropy scan)"
fi

if [ "$fail" -ne 0 ]; then
  exit 1
fi
echo "secrets-check: PASS (no secrets or forbidden paths found)"
