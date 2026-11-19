#!/bin/bash
# The "no stale server" gate (spec/26-cutover.md §3): exit 1 while a server of the old build still runs.
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
load_conf "${1:-}"
backup="$(newest_backup)"; [ -n "$backup" ] && [ -r "$backup/SWAPPED_AT" ] || die "no cutover backup with SWAPPED_AT in $BACKUP_ROOT"
swapped="$(cat "$backup/SWAPPED_AT")"
bin="$INSTALL_DIR/enigma-mcp"
stale=0
while read -r pid ppid w1 w2 _; do
  [ "$w1" = "$bin" ] || [ "$w2" = "$bin" ] || continue
  started="$(epoch_of_pid "$pid")" || continue
  if [ "$started" -lt "$swapped" ]; then
    stale=$((stale + 1))
    parent="$(ps -o comm= -p "$ppid" 2>/dev/null | sed 's#.*/##')"
    say "old build still running: pid $pid, started by ${parent:-unknown}"
  fi
done < <(ps -Ao pid=,ppid=,args=)
if [ "$stale" -gt 0 ]; then
  say "$stale server(s) of the old build are running. Restart the agents that started them (Claude Code sessions, the OpenClaw gateway, Hermes, the Claude Desktop app), then run this check again."
  exit 1
fi
say "no server of the old build is running"
