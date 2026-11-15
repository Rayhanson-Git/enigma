#!/bin/bash
# Morning check (spec/17-footing.md §3.3): no model. Reports an unfinished night and notes set aside.
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
reasons="$(python3 -I "$here/night.py" morning "$NIGHT_HOME")" && exit 0
while IFS= read -r reason; do say "morning check: $reason"; done <<<"$reasons"
printf 'To retry: ENIGMA_VAULT_PATH=%q ENIGMA_STATE_DIR=%q %q index %q --retry-failures\n' \
  "$ENIGMA_VAULT_PATH" "$ENIGMA_STATE_DIR" "$ENIGMA_BIN" "$ENIGMA_VAULT_PATH"
finish 1 "Enigma morning check: $(printf '%s' "$reasons" | tr '\n' ';')"
