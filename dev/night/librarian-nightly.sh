#!/bin/bash
# Night run (spec/17-footing.md §3.2): snapshot, the Librarian sweep, the stages and the embedding. It hears no
# voice clips: `enigma-night run` does. It exits non-zero only for a
# run-level failure, so a scheduler that disables a failing job can never be tripped by one bad note.
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
export ENIGMA_EXTRACTOR="${ENIGMA_EXTRACTOR:-claude}" ENIGMA_EXTRACTOR_NO_TOOLS="${ENIGMA_EXTRACTOR_NO_TOOLS:-1}"
night() { python3 -I "$here/night.py" "$@"; }
MANIFEST="$ENIGMA_STATE_DIR/manifest.json"
PRE="$NIGHT_HOME/failures.pre-run.json"

# Removes the lock: its pid file, then the folder. A folder that holds anything else is not a lock and is left
# as it is, whatever NIGHT_LOCK names: nothing here removes a folder with what is in it.
unlock() {
  [ -d "$NIGHT_LOCK" ] || return 0
  [ -z "$(ls -A "$NIGHT_LOCK" 2>/dev/null | grep -vx pid)" ] || return 1
  rm -f "$NIGHT_LOCK/pid"
  rmdir "$NIGHT_LOCK" 2>/dev/null
}

# kept here too: a second run that starts (and then skips) rewrites the stamp, which must not move this run's deadlines
started=$(date +%s)
echo "$started" >"$NIGHT_HOME/night-started.stamp"
say "librarian-nightly start"
if ! ls "$ENIGMA_VAULT_PATH" >/dev/null 2>&1; then
  say "cannot read vault"
  finish 2 "Enigma night: cannot read the vault"
fi
# before the lock and skip checks, so a skipped night still backs up
if ! snap="$("$here/snapshot.sh" take 2>>"$LOG")"; then
  say "snapshot failed; no sweep"
  finish 5 "Enigma night: the snapshot failed, so the sweep did not run"
fi
say "snapshot $snap"
if ! mkdir "$NIGHT_LOCK" 2>/dev/null; then
  pid="$(cat "$NIGHT_LOCK/pid" 2>/dev/null || true)"
  if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then
    say "another sweep (pid $pid) is running; skipped"
    finish 3 "Enigma night: skipped, another sweep is running"
  fi
  # a lock with no pid yet is one being made (mkdir, then the pid): live until it is a minute old
  if [ -z "$pid" ] && [ -z "$(find "$NIGHT_LOCK" -maxdepth 0 -mmin +1 2>/dev/null)" ]; then
    say "a lock without a pid, made under a minute ago; skipped"
    finish 3 "Enigma night: skipped, another sweep is starting"
  fi
  if ! unlock; then
    say "NIGHT_LOCK is not a lock folder; skipped"
    finish 3 "Enigma night: skipped, NIGHT_LOCK is not a lock folder (it holds more than a pid file)"
  fi
  if ! mkdir "$NIGHT_LOCK" 2>/dev/null; then
    say "lock race; skipped"
    finish 3 "Enigma night: skipped, lost the lock"
  fi
fi
# a lock left without a pid would let a second night work beside this one
# (in a subshell: after a failed write bash 3.2 would print the pid into the next command)
if ! (echo $$ >"$NIGHT_LOCK/pid") 2>/dev/null; then
  unlock
  say "the lock's pid could not be written; skipped"
  finish 3 "Enigma night: skipped, the lock's pid could not be written"
fi
# only a lock this run holds is removed at the end
trap '[ "$(cat "$NIGHT_LOCK/pid" 2>/dev/null)" = $$ ] && unlock' EXIT
if indexer_running; then
  say "indexer running; skipped"
  finish 3 "Enigma night: skipped, an index run is in progress"
fi

# a copy left by an earlier night must never be put back, so it goes before the new one is written
rm -f "$PRE"
night save-failures "$MANIFEST" "$PRE" || say "could not save the pre-run failure records"
# The settings file first (spec/17-footing.md §3.2 step 6): a damaged one is put back before the sweep reads it.
# Only these exact answers are a finding; anything else, an older binary's usage error included, changes nothing.
settings=""
sw="$("$ENIGMA_BIN" switch --restore </dev/null 2>/dev/null)"
case "$sw" in
"switches.json was damaged; the last good copy was put back")
  settings="the settings file was damaged; the last good copy was put back, but no note goes to an agent until extractor_lane is set again"
  ;;
"switches.json is damaged and there is no good copy to put back; the defaults are in use")
  settings="the settings file is damaged and there is no good copy to put back; the defaults are in use"
  ;;
"switches.json is damaged and could not be put back; the last good copy is in use")
  settings="the settings file is damaged and could not be put back; the last good copy is in use"
  ;;
"switches.json is not damaged; nothing was changed"$'\n'"settings not allowed: "*)
  n="${sw#*allowed: }"
  case "$n" in '' | 0 | *[!0-9]*) ;; *) settings="$n setting(s) in the settings file are not allowed and stay at their default" ;; esac
  ;;
esac
[ -z "$settings" ] || say "$settings"
OUT="$("$ENIGMA_BIN" librarian "$ENIGMA_VAULT_PATH" ${LIBRARIAN_ARGS[@]+"${LIBRARIAN_ARGS[@]}"} 2>&1)"
RC=$?
printf '%s\n' "$OUT" | grep -v -E 'HTTP|Batches|Loading|Redirects|offline' >>"$LOG"
read -r processed failed errors <<<"$(printf '%s' "$OUT" | night outcome)"
code=0 outage=false text=""
# no numbers at all means the reader itself failed (no interpreter): that is not a clean night
if [ "$processed" = unparsed ] || [ -z "${errors:-}" ]; then
  processed=0 failed=0 errors=1
fi
# every note tried failed for a reason outside the notes: put the tries back so no note is set aside for it
if [ "$processed" -eq 0 ] && [ "$(night take-back "$MANIFEST" "$PRE")" = outage ]; then
  outage=true code=4
  text="Enigma night: all $failed notes failed (outage?). No note lost a try."
fi
if [ "$RC" -ne 0 ] || [ "$errors" -ne 0 ]; then
  code=1
  text="Enigma night: the sweep reported an error (see nightly.log)"
fi
night stamp "$NIGHT_HOME" "$MANIFEST" "$code" "$processed" "$failed" "$outage"
say "librarian-nightly done rc=$code processed=$processed failed=$failed outage=$outage"
# decided here, after the sweep's stamp and before the steps below, whose own code 6 must not replace this text:
# a step that needs attention on such a night adds its clause to it (spec/17-footing.md §3.2 step 7)
found=false
[ -z "$settings" ] || [ "$code" -ne 0 ] || code=6 found=true text="Enigma night: $settings"
# attention STEP: the alert of a night that was clean so far, or one more clause after the settings finding's text.
# Any other code so far keeps its own text.
attention() {
  if [ "$code" -eq 0 ]; then
    code=6 text="Enigma night: the $1 step needs attention (see nightly.log)"
  elif [ "$found" = true ]; then
    text="$text; the $1 step also needs attention (see nightly.log)"
  fi
}
# The stages step (spec/20-night-embedding.md §5, 27 §6) runs before the embedding step, which keeps its minutes.
if [ "$STAGES_NIGHT" = on ] && [ -x "$ENIGMA_NIGHT_BIN" ]; then
  deadline=$((started + EMBED_DEADLINE_MINUTES * 60))
  "$ENIGMA_NIGHT_BIN" stages "$ENIGMA_VAULT_PATH" --state-dir "$ENIGMA_STATE_DIR" --deadline "$deadline" >>"$LOG" 2>&1
  src=$?
  say "stages step rc=$src"
  if [ "$src" -ne 0 ] && [ "$src" -ne 3 ]; then attention stages; fi
elif [ "$STAGES_NIGHT" = on ]; then
  say "stages step: ENIGMA_NIGHT_BIN is not a program"
  attention stages
fi
# The embedding step (spec/20-night-embedding.md §5) runs last: the sweep's result is already written, so the
# step can never change it. Its deadline is absolute, counted from this script's start.
if [ "$EMBED_NIGHT" = on ] && [ ! -x "$ENIGMA_NIGHT_BIN" ]; then
  # switched on but cannot run: it must be noticed, but it must never cost the backup or the sweep
  say "embedding step: ENIGMA_NIGHT_BIN is not a program"
  attention embedding
elif [ "$EMBED_NIGHT" = on ]; then
  deadline=$((started + EMBED_DEADLINE_MINUTES * 60))
  "$ENIGMA_NIGHT_BIN" embed "$ENIGMA_VAULT_PATH" --state-dir "$ENIGMA_STATE_DIR" --deadline "$deadline" >>"$LOG" 2>&1
  erc=$?
  say "embedding step rc=$erc"
  # a step that was killed cannot stop its own model server; after exit 3 the server is the other run's (20 §5)
  [ "$erc" -eq 3 ] || "$ENIGMA_NIGHT_BIN" stop "$ENIGMA_VAULT_PATH" --state-dir "$ENIGMA_STATE_DIR" >>"$LOG" 2>&1 || true
  if [ "$erc" -ge 10 ] && [ "$erc" -le 14 ]; then attention embedding; fi
fi
finish "$code" "$text"
