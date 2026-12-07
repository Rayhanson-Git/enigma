# Shared by the night scripts (spec/17-footing.md §3). Sourced, not run.
set -u
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
conf="${ENIGMA_NIGHT_CONF:-$here/night.conf}"
[ -r "$conf" ] || { echo "night: cannot read $conf" >&2; exit 2; }
SNAPSHOT_KEEP=14
SNAPSHOT_HOME="$HOME"
SNAPSHOT_FILES=()
ALERT_CMD=""
LIBRARIAN_ARGS=(--max-moves 0)
NIGHT_LOCK=/tmp/enigma-librarian.lock
EMBED_NIGHT=on
STAGES_NIGHT=on
ENIGMA_NIGHT_BIN=""
EMBED_DEADLINE_MINUTES=55
indexer_running() { pgrep -f "enigma-mcp index " >/dev/null; }
# shellcheck source=/dev/null
. "$conf"
for v in ENIGMA_BIN ENIGMA_VAULT_PATH NIGHT_HOME SNAPSHOT_ROOT; do
  [ -n "${!v:-}" ] || { echo "night: $v is not set in $conf" >&2; exit 2; }
done
case "$SNAPSHOT_KEEP" in '' | *[!0-9]*) SNAPSHOT_KEEP=0 ;; esac
# an empty or zero value, "00" included, would make the prune remove every snapshot, the new one included
if [ "$((10#$SNAPSHOT_KEEP))" -eq 0 ]; then
  echo "night: SNAPSHOT_KEEP must be a whole number above 0" >&2
  exit 2
fi
[ -n "$ENIGMA_NIGHT_BIN" ] || ENIGMA_NIGHT_BIN="$(dirname "$ENIGMA_BIN")/enigma-night"
mkdir -p "$NIGHT_HOME"
LOG="$NIGHT_HOME/nightly.log"
say() { echo "[$(date '+%F %T')] $*" | tee -a "$LOG"; }
# Ends the script. Delivery of an alert is the scheduler's job; ALERT_CMD is the extra for setups without one.
finish() {
  local rc=$1
  shift
  if [ "$rc" -ne 0 ] && [ -n "$ALERT_CMD" ]; then $ALERT_CMD "$*" || true; fi
  exit "$rc"
}
# Unset: derived as the servers derive it (spec/01-config.md §4 steps 3-4), so the night and the servers share one
# folder. A vault that cannot be resolved fails here: an empty hash would name the whole ~/.enigma-mcp.
if [ -z "${ENIGMA_STATE_DIR:-}" ]; then
  canon="$(CDPATH='' cd -- "$ENIGMA_VAULT_PATH" 2>/dev/null && pwd -P)" || canon=""
  if [ -z "$canon" ]; then
    say "cannot read vault"
    finish 2 "Enigma night: cannot read the vault"
  fi
  sum=sha256sum
  command -v shasum >/dev/null && sum="shasum -a 256"
  hex="$(printf '%s' "$canon" | $sum)"
  case "${hex:0:12}" in ????????????) ;; *)
    say "the state folder could not be derived (no shasum or sha256sum)"
    finish 2 "Enigma night: the state folder could not be derived"
    ;;
  esac
  ENIGMA_STATE_DIR="$HOME/.enigma-mcp/${hex:0:12}"
fi
export ENIGMA_VAULT_PATH ENIGMA_STATE_DIR
