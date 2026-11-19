#!/bin/bash
# The "no stale server" gate (spec/26-cutover.md §3): exit 1 while a server of the old build still runs, or the process list cannot be read.
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
load_conf "${1:-}"
backup="$(newest_backup)"; [ -n "$backup" ] && [ -r "$backup/SWAPPED_AT" ] || die "no cutover backup with SWAPPED_AT in $BACKUP_ROOT"
swapped="$(cat "$backup/SWAPPED_AT")"
bin="$INSTALL_DIR/enigma-mcp"
# a list that cannot be read never passes the gate (26 §3); this shell itself is always in a real one
if ! listing="$(ps -Ao pid=,ppid=,args=)" || [ -z "$listing" ]; then
  echo "cutover: the process list could not be read (ps failed); the gate does not pass on what it cannot tell" >&2
  exit 1
fi
stale=0
while read -r pid ppid w1 w2 _; do
  [ "$w1" = "$bin" ] || [ "$w2" = "$bin" ] || continue
  if started="$(epoch_of_pid "$pid")"; then
    [ "$started" -lt "$swapped" ] || continue
    why="old build still running"
  else
    ps -p "$pid" >/dev/null 2>&1 || continue # it ended since the listing
    why="start time unreadable, counted as the old build" # the gate never passes on what it cannot tell
  fi
  stale=$((stale + 1))
  parent="$(ps -o comm= -p "$ppid" 2>/dev/null | sed 's#.*/##')"
  say "$why: pid $pid, started by ${parent:-unknown}"
done <<<"$listing"
if [ "$stale" -gt 0 ]; then
  say "$stale server(s) of the old build are running. Restart the agents that started them (Claude Code sessions, the OpenClaw gateway, Hermes, the Claude Desktop app), then run this check again."
  exit 1
fi
say "no server of the old build is running"
