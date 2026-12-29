#!/bin/bash
# Shared parts of the V2 cutover scripts (spec/26-cutover.md). Sourced, never run.
set -euo pipefail
die() { echo "cutover: $*" >&2; exit 2; }
say() { echo "cutover: $*"; }
load_conf() {
  [ -r "${1:-}" ] || die "usage: $0 CONF (a shell file setting INSTALL_DIR, NEW_MCP, STATE_DIR, VAULT, BACKUP_ROOT, HARNESS_FILES; optionally NEW_NIGHT, NIGHT_DIR, NEW_NIGHT_SCRIPTS)"
  HARNESS_FILES=() NEW_NIGHT="" NIGHT_DIR="" NEW_NIGHT_SCRIPTS=""
  # shellcheck disable=SC1090
  . "$1"
  for v in INSTALL_DIR STATE_DIR VAULT BACKUP_ROOT; do [ -n "${!v:-}" ] || die "$v is not set in $1"; done
  for v in INSTALL_DIR STATE_DIR VAULT BACKUP_ROOT; do case "${!v}" in /*) ;; *) die "$v must be an absolute path";; esac; done
  plain_dir INSTALL_DIR
}
plain_dir() { # NAME: the process list is matched against this folder as text, so a server started as DIR/enigma-mcp is not DIR//enigma-mcp or DIR/./enigma-mcp
  case "${!1}" in
  */ | *//*) die "$1 must not end with / or hold //: the process list is matched against it as text" ;;
  */. | */.. | */./* | */../*) die "$1 must not hold a . or .. folder: the process list is matched against it as text" ;;
  esac
}
no_night() { # INSTALL_DIR NIGHT_DIR WHAT: dies while a night of this install runs, or when that cannot be told
  # shortcut: a night that starts in the moment after this check is not seen, upgrade to holding the night's lock if that ever bites
  local listing
  listing="$(ps -Ao args=)" && [ -n "$listing" ] || die "the process list could not be read (ps failed); the $3 does not swap on what it cannot tell (nothing was changed)"
  if grep -q -F -e "$1/enigma-night" -e "$1/enigma-mcp librarian" -e "$1/enigma-mcp index" ${2:+-e "$2/librarian-nightly.sh"} <<<"$listing"; then
    die "this install's night is running; run the $3 again when it has ended (nothing was changed)"
  fi
}
newest_backup() { ls -1d "$BACKUP_ROOT"/[0-9]*-[0-9]* 2>/dev/null | sort | tail -1; }
epoch_of_pid() { # start time of a process in seconds since the epoch (macOS ps; C locale, since lstart follows the language)
  local lstart; lstart="$(LC_ALL=C ps -o lstart= -p "$1" 2>/dev/null | sed 's/^ *//')" || return 1
  [ -n "$lstart" ] || return 1
  LC_ALL=C date -j -f "%a %b %d %T %Y" "$lstart" +%s 2>/dev/null
}
