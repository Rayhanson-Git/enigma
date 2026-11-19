#!/bin/bash
# V2 cutover, step 1: back up, swap the binary by rename, then the stale gate (spec/26-cutover.md §1).
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
[ -z "${CLAUDECODE:-}" ] || die "run this from a plain Terminal, not from an agent session (restarting the Desktop app would end it)"
now=$((10#$(date +%H%M)))
if [ "$now" -ge 415 ] && [ "$now" -lt 630 ]; then die "not between 04:15 and 06:30: the night runs then"; fi
load_conf "${1:-}"
[ -n "${NEW_MCP:-}" ] && [ -x "$NEW_MCP" ] || die "NEW_MCP is not an executable file"
"$NEW_MCP" --version >/dev/null 2>&1 || die "$NEW_MCP --version failed; nothing was changed"
[ -x "$INSTALL_DIR/enigma-mcp" ] || die "no installed enigma-mcp in $INSTALL_DIR"

backup="$BACKUP_ROOT/$(date +%Y%m%d-%H%M%S)"
mkdir -p "$backup"; chmod 700 "$BACKUP_ROOT" "$backup"
: >"$backup/WHERE"
keep() { # keep ORIGINAL NAME: a clone of a file or a folder, recorded in WHERE
  local from="$1" name="$2"
  [ -e "$from" ] || return 0
  mkdir -p "$(dirname "$backup/$name")"
  cp -cRp "$from" "$backup/$name" 2>/dev/null || cp -Rp "$from" "$backup/$name"
  printf '%s\t%s\n' "$name" "$from" >>"$backup/WHERE"
}
keep "$INSTALL_DIR/enigma-mcp" bin/enigma-mcp
keep "$INSTALL_DIR/enigma-night" bin/enigma-night
for f in manifest.json graph.db switches.json; do keep "$STATE_DIR/$f" "state/$f"; done
keep "$VAULT/Claude/Graph" vault/Claude/Graph
i=0
for h in "${HARNESS_FILES[@]+"${HARNESS_FILES[@]}"}"; do i=$((i + 1)); keep "$h" "harness/$i-$(basename "$h")"; done
(cd "$backup" && find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 shasum -a 256 >SHA256SUMS)
say "backup: $backup ($(wc -l <"$backup/WHERE" | tr -d ' ') item(s))"

cp "$NEW_MCP" "$INSTALL_DIR/.enigma-mcp.new"
chmod 755 "$INSTALL_DIR/.enigma-mcp.new"
mv -f "$INSTALL_DIR/.enigma-mcp.new" "$INSTALL_DIR/enigma-mcp"
date +%s >"$backup/SWAPPED_AT"
say "swapped: $INSTALL_DIR/enigma-mcp is now $("$INSTALL_DIR/enigma-mcp" --version 2>/dev/null)"
say "every new part is off until switched on (enigma-mcp switch NAME on); rollback: $(dirname "${BASH_SOURCE[0]}")/rollback.sh $backup"
exec "$(dirname "${BASH_SOURCE[0]}")/stale-check.sh" "$1"
