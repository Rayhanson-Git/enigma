#!/bin/bash
# V2 cutover, step 1: back up, swap the binaries and night scripts by rename, then the stale gate (spec/26-cutover.md §1).
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
[ -z "${CLAUDECODE:-}" ] || die "run this from a plain Terminal, not from an agent session (restarting the Desktop app would end it)"
load_conf "${1:-}"
[ -n "${NEW_MCP:-}" ] && [ -x "$NEW_MCP" ] || die "NEW_MCP is not an executable file"
"$NEW_MCP" --version >/dev/null 2>&1 || die "$NEW_MCP --version failed; nothing was changed"
[ -x "$INSTALL_DIR/enigma-mcp" ] || die "no installed enigma-mcp in $INSTALL_DIR"
if [ -n "$NEW_NIGHT" ]; then
  [ -x "$NEW_NIGHT" ] || die "NEW_NIGHT is not an executable file"
  "$NEW_NIGHT" --version >/dev/null 2>&1 || die "$NEW_NIGHT --version failed; nothing was changed"
fi
scripts=() # the new night scripts, by name; night.conf is the owner's and is never copied
if [ -n "$NIGHT_DIR$NEW_NIGHT_SCRIPTS" ]; then
  [ -n "$NIGHT_DIR" ] && [ -n "$NEW_NIGHT_SCRIPTS" ] || die "NIGHT_DIR and NEW_NIGHT_SCRIPTS are set together or not at all"
  plain_dir NIGHT_DIR
  case "$NIGHT_DIR" in /*) ;; *) die "NIGHT_DIR must be an absolute path";; esac
  [ -d "$NIGHT_DIR" ] && [ -d "$NEW_NIGHT_SCRIPTS" ] || die "NIGHT_DIR and NEW_NIGHT_SCRIPTS must be folders"
  for f in "$NEW_NIGHT_SCRIPTS"/*; do
    [ -f "$f" ] && [ "${f##*/}" != night.conf ] || continue
    scripts+=("${f##*/}")
  done
  [ "${#scripts[@]}" -gt 0 ] || die "NEW_NIGHT_SCRIPTS holds no script"
fi
# A night of this install must not be running: its programs and scripts are about to be swapped (26 §1).
# shortcut: a night that starts in the moment after this check is not seen, upgrade to holding the night's lock if that ever bites
listing="$(ps -Ao args=)" && [ -n "$listing" ] || die "the process list could not be read (ps failed); the cutover does not swap on what it cannot tell"
if grep -q -F -e "$INSTALL_DIR/enigma-night" -e "$INSTALL_DIR/enigma-mcp librarian" -e "$INSTALL_DIR/enigma-mcp index" ${NIGHT_DIR:+-e "$NIGHT_DIR/librarian-nightly.sh"} <<<"$listing"; then
  die "this install's night is running; run the cutover again when it has ended (nothing was changed)"
fi

backup="$BACKUP_ROOT/$(date +%Y%m%d-%H%M%S)"
mkdir -p "$BACKUP_ROOT"
# made once: a second cutover in the same second would write the swapped-in build over the kept old one
if ! err="$(mkdir "$backup" 2>&1)"; then
  [ ! -e "$backup" ] || die "the backup folder $backup already exists (a cutover in this same second); nothing was changed, run it again"
  die "the backup folder $backup could not be made ($err); nothing was changed"
fi
chmod 700 "$BACKUP_ROOT" "$backup"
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
for f in manifest.json graph.db switches.json switches.good.json; do keep "$STATE_DIR/$f" "state/$f"; done
keep "$VAULT/Claude/Graph" vault/Claude/Graph
i=0
for h in "${HARNESS_FILES[@]+"${HARNESS_FILES[@]}"}"; do i=$((i + 1)); keep "$h" "harness/$i-$(basename "$h")"; done
for s in "${scripts[@]+"${scripts[@]}"}"; do keep "$NIGHT_DIR/$s" "night/$s"; done
printf '%s\n' "$VAULT" >"$backup/VAULT_PATH" # rollback.sh looks there for transcript notes; plain VAULT is the folder vault on a Mac's disk
(cd "$backup" && find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 shasum -a 256 >SHA256SUMS)
say "backup: $backup ($(wc -l <"$backup/WHERE" | tr -d ' ') item(s))"

cp "$NEW_MCP" "$INSTALL_DIR/.enigma-mcp.new"
chmod 755 "$INSTALL_DIR/.enigma-mcp.new"
mv -f "$INSTALL_DIR/.enigma-mcp.new" "$INSTALL_DIR/enigma-mcp"
date +%s >"$backup/SWAPPED_AT"
say "swapped: $INSTALL_DIR/enigma-mcp is now $("$INSTALL_DIR/enigma-mcp" --version 2>/dev/null)"
if [ -n "$NEW_NIGHT" ]; then
  cp "$NEW_NIGHT" "$INSTALL_DIR/.enigma-night.new"
  chmod 755 "$INSTALL_DIR/.enigma-night.new"
  mv -f "$INSTALL_DIR/.enigma-night.new" "$INSTALL_DIR/enigma-night"
  say "swapped: $INSTALL_DIR/enigma-night is now $("$INSTALL_DIR/enigma-night" --version 2>/dev/null)"
fi
for s in "${scripts[@]+"${scripts[@]}"}"; do
  cp -p "$NEW_NIGHT_SCRIPTS/$s" "$NIGHT_DIR/.$s.new"
  mv -f "$NIGHT_DIR/.$s.new" "$NIGHT_DIR/$s"
done
[ -z "$NIGHT_DIR" ] || say "night scripts: ${#scripts[@]} copied into $NIGHT_DIR; night.conf is unchanged: a step it sets off stays off, a step it does not name runs (EMBED_NIGHT and STAGES_NIGHT are on by default)"
say "switches.json is unchanged: a value it holds wins, a setting it does not hold takes its mode's default (enigma-mcp switch lists them); rollback: $(dirname "${BASH_SOURCE[0]}")/rollback.sh $backup"
exec "$(dirname "${BASH_SOURCE[0]}")/stale-check.sh" "$1"
