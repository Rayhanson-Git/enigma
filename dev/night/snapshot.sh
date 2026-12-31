#!/bin/bash
# Nightly snapshot of the vault, Enigma's state and named harness files (spec/17-footing.md §3.1).
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
umask 077

# true when any component of path $1 is a credential file name; restoring an old login logs the owner out
is_credential() {
  local part lower IFS=/
  for part in $1; do
    lower="$(printf '%s' "$part" | tr '[:upper:]' '[:lower:]')"
    case "$lower" in
      auth.json | .credentials.json | credentials.json | .env | .netrc | id_rsa | id_ed25519) return 0 ;;
      *.pem | *.key | *.p12 | *.keychain | *.keychain-db) return 0 ;;
      *token* | *secret* | *oauth* | *password*) return 0 ;;
    esac
  done
  return 1
}

# true when the linked settings file $1 leads to a credential file; the home folder's own path counts for nothing
leads_to_credential() {
  local real home
  real="$(readlink -f "$1")" || return 0
  home="$(CDPATH='' cd -- "$SNAPSHOT_HOME" && pwd -P)" || return 0
  is_credential "${real#"$home"/}"
}

# copy-on-write where the file system has it, so a snapshot costs no space until files change
clone() { if [ "$(uname)" = Darwin ]; then cp -cR "$1" "$2"; else cp -R --reflink=auto "$1" "$2"; fi; }

# true when a folder on the way from folder $1 to entry $2 is a link; the entry itself may be one
behind_link() {
  local at="$1" way="$2"
  while [ "$way" != "${way#*/}" ]; do
    at="$at/${way%%/*}"
    way="${way#*/}"
    [ ! -L "$at" ] || return 0
  done
  return 1
}

# the full path of folder $1 with its links followed, also of one that is not there yet
place() {
  local at="$1" rest=""
  while [ ! -d "$at" ]; do
    # a step back out of a folder that is not there leads nowhere yet: mkdir -p would make it
    [ "$(basename "$at")" != .. ] || return 1
    rest="/$(basename "$at")$rest"
    at="$(dirname "$at")"
  done
  # the program and not the shell's own: that one keeps the letters as typed where the disk takes others for the same
  at="$(CDPATH='' cd -- "$at" && env pwd -P)" || return 1
  printf '%s\n' "${at%/}$rest"
}

whole() { ls "$SNAPSHOT_ROOT" 2>/dev/null | grep -E '^[0-9]{4}-[0-9]{2}-[0-9]{2}_[0-9]{6}$' | sort; }

prune() {
  local keep name today yesterday part
  # one of today or yesterday may be another snapshot's that is still being filled
  today="$(date +%F)"
  yesterday="$(date -v-1d +%F 2>/dev/null || date -d yesterday +%F)"
  for part in "${SNAPSHOT_ROOT:?}"/*.partial; do
    case "${part##*/}" in "$today"* | "$yesterday"*) ;; *) rm -rf "$part" ;; esac
  done
  keep="$(whole | sed 's/_.*//' | sort -u | tail -n "$SNAPSHOT_KEEP")"
  for name in $(whole); do
    # a pinned snapshot is the net under something that cannot be redone, so no age removes it
    [ ! -e "$SNAPSHOT_ROOT/$name/PINNED" ] || continue
    printf '%s\n' "$keep" | grep -qxF "${name%%_*}" || rm -rf "${SNAPSHOT_ROOT:?}/$name"
  done
}

pin() {
  local name="$1"
  [ "$name" != latest ] || name="$(whole | tail -1)"
  if [ -z "$name" ] || ! whole | grep -qxF "$name"; then
    echo "pin: no snapshot $name" >&2
    return 2
  fi
  : >"$SNAPSHOT_ROOT/$name/PINNED" && echo "pinned $name"
}

take() {
  local snap part entry vault root inside
  # joined to a folder, a path with .. parts leads out of it; a full path would only be passed over
  for entry in ${SNAPSHOT_FILES[@]+"${SNAPSHOT_FILES[@]}"}; do
    case "/$entry/" in
      // | //* | */../*)
        echo "snapshot: SNAPSHOT_FILES must be paths under the home folder, such as .claude/settings.json: $entry" >&2
        return 2
        ;;
    esac
  done
  if ! root="$(place "$SNAPSHOT_ROOT")"; then
    echo "snapshot: the snapshot folder must lie outside the vault and the state folder" >&2
    return 2
  fi
  for entry in "$ENIGMA_VAULT_PATH" "$ENIGMA_STATE_DIR"; do
    inside="$(place "$entry")" || continue
    case "$root/" in
      "$inside"/*) ;;
      *) case "$inside/" in "$root"/*) ;; *) continue ;; esac ;;
    esac
    echo "snapshot: the snapshot folder must lie outside the vault and the state folder" >&2
    return 2
  done
  [ -d "$SNAPSHOT_ROOT" ] || mkdir -m 700 -p "$SNAPSHOT_ROOT" || return 1
  snap="$SNAPSHOT_ROOT/$(date '+%F_%H%M%S')"
  part="$snap.partial"
  # names have one-second resolution; mv into an existing folder would nest the copy inside it
  [ ! -e "$snap" ] || { echo "snapshot: $snap already exists" >&2; return 1; }
  mkdir "$part" || return 1
  # the folder itself: a link in its place would be copied as the link it is, with nothing in it
  if ! { vault="$(CDPATH='' cd -- "$ENIGMA_VAULT_PATH" && pwd -P)" && clone "$vault" "$part/vault"; }; then
    echo "snapshot: cannot copy the vault" >&2
    rm -rf "$part"
    return 1
  fi
  if [ -d "$ENIGMA_STATE_DIR" ]; then
    if ! clone "$(CDPATH='' cd -- "$ENIGMA_STATE_DIR" && pwd -P)" "$part/state"; then
      echo "snapshot: cannot copy the state folder" >&2
      rm -rf "$part"
      return 1
    fi
    rm -rf "$part/state/caretaker.lock"
  fi
  for entry in ${SNAPSHOT_FILES[@]+"${SNAPSHOT_FILES[@]}"}; do
    [ -e "$SNAPSHOT_HOME/$entry" ] || continue
    if [ -d "$SNAPSHOT_HOME/$entry" ] || is_credential "$entry" ||
      { [ -L "$SNAPSHOT_HOME/$entry" ] && leads_to_credential "$SNAPSHOT_HOME/$entry"; }; then
      echo "snapshot: skipped $entry (credential file or folder)" >&2
      continue
    fi
    if ! { mkdir -p "$part/harness/$(dirname "$entry")" && cp -L "$SNAPSHOT_HOME/$entry" "$part/harness/$entry"; }; then
      echo "snapshot: cannot copy $entry" >&2
      rm -rf "$part"
      return 1
    fi
  done
  mv "$part" "$snap" || return 1
  prune
  echo "$snap"
}

restore() {
  local name="$1" kind="$2" rel="$3" apply="$4" base src dst kept="" new
  case "$rel" in '' | /* | .. | ../* | */.. | */../*)
    echo "restore: bad path" >&2
    return 2
    ;;
  esac
  case "$kind" in
    vault) base="$ENIGMA_VAULT_PATH" ;;
    state) base="$ENIGMA_STATE_DIR" ;;
    harness) base="$SNAPSHOT_HOME" ;;
    *)
      echo "restore: KIND is vault, state or harness" >&2
      return 2
      ;;
  esac
  if [ "$kind" = harness ] && is_credential "$rel"; then
    echo "restore: refusing credential file $rel" >&2
    return 2
  fi
  [ "$name" != latest ] || name="$(whole | tail -1)"
  if [ -z "$name" ] || ! whole | grep -qxF "$name"; then
    echo "restore: no snapshot $name" >&2
    return 2
  fi
  src="$SNAPSHOT_ROOT/$name/$kind/$rel"
  dst="$base/$rel"
  # a linked folder is kept as a link, so what lies behind it is the live file and was never copied
  if [ ! -e "$src" ] || behind_link "$SNAPSHOT_ROOT/$name/$kind" "$rel"; then
    echo "restore: $rel is not in $name/$kind" >&2
    return 2
  fi
  if [ "$kind" != harness ] && behind_link "$base" "$rel"; then
    echo "restore: $rel lies behind a link in the $kind folder; nothing was changed" >&2
    return 2
  fi
  # a snapshot holds only the listed files; putting a folder back would swap a whole settings folder for those few
  if [ "$kind" = harness ] && [ -d "$src" ]; then
    echo "restore: harness files are restored one at a time" >&2
    return 2
  fi
  if [ "$kind" = harness ] && [ -L "$src" ]; then
    echo "restore: $rel is only a link in $name; there is no copy to put back" >&2
    return 2
  fi
  # a linked settings file is put back where the link leads, so the link stays
  if [ "$kind" = harness ] && [ -L "$dst" ] && [ -e "$dst" ]; then
    if leads_to_credential "$dst"; then
      echo "restore: refusing credential file $rel" >&2
      return 2
    fi
    dst="$(readlink -f "$dst")"
  fi
  if [ "$kind" = harness ] && [ -d "$dst" ]; then
    echo "restore: $rel is a folder now; nothing was changed" >&2
    return 2
  fi
  if [ "$apply" != --apply ]; then
    if [ -d "$src" ]; then diff -rq "$src" "$dst" && echo same; else diff -u "$dst" "$src" && echo same; fi
    return 0
  fi
  # the copy is made beside the target first, under a hidden name: when it fails, the target is still what it was
  new="$(dirname "$dst")/.$(basename "$dst").enigma-restore.$$"
  if ! { mkdir -p "$(dirname "$dst")" && clone "$src" "$new"; }; then
    rm -rf "$new"
    echo "restore: cannot copy $rel from $name; nothing was changed" >&2
    return 1
  fi
  if [ -e "$dst" ] || [ -L "$dst" ]; then
    kept="$SNAPSHOT_ROOT/replaced/$(date '+%F_%H%M%S')-$$/$kind/$rel"
    if ! { mkdir -p "$(dirname "$kept")" && mv "$dst" "$kept"; }; then
      rm -rf "$new"
      echo "restore: cannot keep the present $rel; nothing was changed" >&2
      return 1
    fi
  fi
  if ! mv "$new" "$dst"; then
    [ -z "$kept" ] || mv "$kept" "$dst"
    rm -rf "$new"
    return 1
  fi
  echo "restored $dst"
}

case "${1:-}" in
  take) take ;;
  list) whole ;;
  restore)
    [ $# -ge 4 ] || { echo "usage: snapshot.sh restore SNAPSHOT KIND REL [--apply]" >&2; exit 2; }
    restore "$2" "$3" "$4" "${5:-}"
    ;;
  pin)
    [ $# -ge 2 ] || { echo "usage: snapshot.sh pin SNAPSHOT" >&2; exit 2; }
    pin "$2"
    ;;
  *)
    echo "usage: snapshot.sh take | list | pin SNAPSHOT | restore SNAPSHOT KIND REL [--apply]" >&2
    exit 2
    ;;
esac
