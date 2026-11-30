#!/bin/bash
# Runs a command (default: cargo test) the way every build session must (spec/01-config.md §10):
# the live path variables are unset and the system sandbox denies writes to every path in .enigma-staged.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
marker="$root/.enigma-staged"
[ -r "$marker" ] || { echo "staged-test: $marker is missing; refusing to run unguarded" >&2; exit 2; }
now=$((10#$(date +%H%M)))
# the live night job runs in this window; a heavy build beside it could make it miss its deadline
if [ "$now" -ge 415 ] && [ "$now" -lt 630 ]; then echo "staged-test: no build work between 04:15 and 06:30" >&2; exit 2; fi
unset ENIGMA_VAULT_PATH ENIGMA_STATE_DIR
# ps is setuid, which a sandbox refuses to start; the nightly runner's tests need the process list
profile='(version 1)(allow default)(allow process-exec (literal "/bin/ps") (with no-sandbox))'
# "|| [ -n ... ]": a last line without a line break is a path too, or it would run with no rule for it
while IFS= read -r line || [ -n "$line" ]; do
  case "$line" in '' | '#'*) continue ;; esac
  esc=${line//\\/\\\\}
  esc=${esc//\"/\\\"}
  profile+="(deny file-write* (subpath \"$esc\"))"
done <"$marker"
[ $# -gt 0 ] || set -- cargo test
cd "$root"
exec sandbox-exec -p "$profile" "$@"
