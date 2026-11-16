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
EMBED_NIGHT=off
ENIGMA_NIGHT_BIN=""
EMBED_DEADLINE_MINUTES=55
indexer_running() { pgrep -f "enigma-mcp index " >/dev/null; }
# shellcheck source=/dev/null
. "$conf"
for v in ENIGMA_BIN ENIGMA_VAULT_PATH ENIGMA_STATE_DIR NIGHT_HOME SNAPSHOT_ROOT; do
  [ -n "${!v:-}" ] || { echo "night: $v is not set in $conf" >&2; exit 2; }
done
case "$SNAPSHOT_KEEP" in '' | *[!0-9]* | 0)
  # an empty or zero value would make the prune remove every snapshot, the new one included
  echo "night: SNAPSHOT_KEEP must be a whole number above 0" >&2
  exit 2
  ;;
esac
if [ "$EMBED_NIGHT" = on ] && [ ! -x "$ENIGMA_NIGHT_BIN" ]; then
  # a step that is switched on but cannot run would be skipped every night without anyone noticing
  echo "night: EMBED_NIGHT is on but ENIGMA_NIGHT_BIN is not a program" >&2
  exit 2
fi
export ENIGMA_VAULT_PATH ENIGMA_STATE_DIR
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
