#!/bin/bash
# The cases of spec/acceptance/footing.yaml. Everything runs in one temporary folder that is removed at the end;
# the "binary" is a stub script. Prints one line per check and exits 1 when any failed.
set -u
unset ENIGMA_VAULT_PATH ENIGMA_STATE_DIR ENIGMA_NIGHT_CONF GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE
root="$(cd "$(dirname "$0")/.." && pwd)"
night="$root/dev/night"
# checked before the trap is set: with no folder made, `cd ""` stays where it is and the trap would remove that
T="$(mktemp -d)" && [ -n "$T" ] && T="$(cd "$T" && pwd -P)" && [ -n "$T" ] || { echo "selftest: no temporary folder could be made" >&2; exit 1; }
trap 'rm -rf "$T"' EXIT
fails=0 seq=0 out="" rc=0

# t CASE DESCRIPTION CONDITION: CONDITION is shell text, true when the case holds
t() {
  if eval "$3" >/dev/null 2>&1; then echo "ok   $1 $2"; else
    echo "FAIL $1 $2"
    fails=$((fails + 1))
  fi
}
# GNU first: on Linux `stat -f` means file-system status and prints before it fails; BSD stat refuses -c silently
mode() { stat -c %a "$1" 2>/dev/null || stat -f %Lp "$1"; }
json() { python3 -I -c 'import json,sys; print(json.dumps(json.load(open(sys.argv[1]))'"$2"', sort_keys=True))' "$1"; }

# ---------- commit guard (CG) ----------
repo="$T/repo" guard="$T/guard" vault="$T/vault"
LONG="This is a private sentence from a vault note that is clearly longer than sixty bytes."
SHORT="short private line"
PLUS="++ This private vault line begins with two plus signs and runs past sixty bytes."
PUBLIC="This sentence is published in the repository and also sits in the vault, sixty plus."
mkdir -p "$repo" "$vault/Notes" "$guard"
printf '# Note\n\n%s\n%s\n%s\n%s\n' "$LONG" "$SHORT" "$PUBLIC" "$PLUS" >"$vault/Notes/Note.md"
printf 'binary\0attachment' >"$vault/Notes/pic.bin"
printf '%s\n' "$PUBLIC" >"$vault/pub.txt"
git init -q "$repo"
cd "$repo" || exit 1
git config user.name tester
git config user.email tester@example.invalid
git config commit.gpgsign false
git config core.hooksPath "$root/dev/hooks"
commit() {
  out="$(git commit -q -m "$1" 2>&1)"
  rc=$?
}
stage() {
  mkdir -p "$(dirname "$1")"
  printf '%s\n' "$2" >"$1"
  git add "$1"
}
unstage() { git reset -q --hard; }

stage pub.txt "$PUBLIC"
commit one
t CG-01 "no guard folder configured: refused" '[ $rc -ne 0 ] && grep -q "commit refused: commit guard data is missing (git config enigma.guardDir)" <<<"$out"'
git config enigma.guardDir "$guard"
commit one
t CG-01 "guard files missing: refused" '[ $rc -ne 0 ] && grep -q "commit guard data is missing" <<<"$out"'

touch "$guard/deny.txt" "$guard/vault-hashes.txt" "$guard/vault-lines.txt"
commit one
t CG-08 "guard data never built (empty hash list): refused" '[ $rc -ne 0 ] && grep -q "commit guard data is missing" <<<"$out"'
echo SecretVault >"$guard/deny.txt"
"$root/dev/hooks/build-guard.sh" "$vault" "$guard" >/dev/null
t CG-07 "deny.txt is left as written" '[ "$(cat "$guard/deny.txt")" = SecretVault ]'
t CG-07 "a line the repository already tracks is not vault material" '! grep -qxF "$PUBLIC" "$guard/vault-lines.txt" && grep -qxF "$LONG" "$guard/vault-lines.txt"'
t CG-07 "a tracked file is not vault material" '! grep -qx "$(shasum -a 256 <pub.txt | cut -d" " -f1)" "$guard/vault-hashes.txt"'
commit one
t CG-02 "a clean commit succeeds without hook output" '[ $rc -eq 0 ] && [ -z "$out" ]'

stage Secrets/SecretVault/a.txt x
commit two
t CG-03 "private path refused" '[ $rc -ne 0 ] && grep -q "Secrets/SecretVault/a.txt: path names private material" <<<"$out"'
unstage
stage b.txt "this has SecretVault inside"
commit two
t CG-04 "private string refused, not echoed" '[ $rc -ne 0 ] && grep -q "b.txt: contains a private string" <<<"$out" && ! grep -q SecretVault <<<"$out"'
unstage
cp "$vault/Notes/pic.bin" c.bin
git add c.bin
commit two
t CG-05 "a vault file refused" '[ $rc -ne 0 ] && grep -q "c.bin: is a file from the vault" <<<"$out"'
unstage
stage d.txt "$(printf 'own words\n\t   %s  \nmore own words' "$LONG")"
commit two
t CG-06 "a copied long line refused" '[ $rc -ne 0 ] && grep -q "d.txt: a line is copied from the vault" <<<"$out" && ! grep -q "private sentence" <<<"$out"'
unstage
stage e.txt "$SHORT"
commit two
t CG-06 "a copied short line allowed" '[ $rc -eq 0 ]'
# a refused line stays refused when the guard is rebuilt while the edit is still uncommitted
stage d.txt "$(printf 'own words\n%s\n' "$LONG")"
"$root/dev/hooks/build-guard.sh" "$vault" "$guard" >/dev/null
commit three
t CG-09 "a rebuild does not clear a vault line that is only staged or edited" '[ $rc -ne 0 ] && grep -q "d.txt: a line is copied from the vault" <<<"$out" && grep -qxF "$LONG" "$guard/vault-lines.txt"'
t CG-09 "what is committed is still left out" '! grep -qxF "$PUBLIC" "$guard/vault-lines.txt" && ! grep -qx "$(shasum -a 256 <pub.txt | cut -d" " -f1)" "$guard/vault-hashes.txt"'
unstage
stage f.txt "$(printf 'own words\n%s\n' "$PLUS")"
commit four
t CG-10 "a copied line that starts with '++ ' is refused, though its diff line reads '+++ '" '[ $rc -ne 0 ] && grep -q "f.txt: a line is copied from the vault" <<<"$out"'
unstage
# a mktemp that fails, for this one commit only: the deny list has no file to be read from
mkdir -p "$T/stubs"
printf '#!/bin/bash\nexit 1\n' >"$T/stubs/mktemp"
chmod +x "$T/stubs/mktemp"
stage g.txt "this has SecretVault inside"
out="$(PATH="$T/stubs:$PATH" git commit -q -m five 2>&1)"
rc=$?
t CG-11 "no temporary file for the deny list: refused, never passed without it" '[ $rc -ne 0 ] && [ "$out" = "commit refused: no temporary file could be made" ] && ! git cat-file -e HEAD:g.txt'
unstage
cd "$T" || exit 1

# ---------- night sandbox ----------
fresh() {
  seq=$((seq + 1))
  N="$T/n$seq"
  mkdir -p "$N/vault/Folder" "$N/state/caretaker.lock" "$N/home/.claude" "$N/home/.codex" "$N/home/tokens" "$N/home/dir"
  echo "note one" >"$N/vault/Note.md"
  echo "inner" >"$N/vault/Folder/In.md"
  echo '{"hashes": {"Note.md": "h1"}, "failures": {}}' >"$N/state/manifest.json"
  for f in .claude/settings.json .codex/config.toml .codex/auth.json .claude/.credentials.json tokens/x.json; do echo "$f" >"$N/home/$f"; done
  result 5 0 '{}'
  echo 0 >"$N/stub.rc"
  cat >"$N/stub" <<EOF
#!/bin/bash
# the settings check (spec/17 §3.2 step 6): unless a case says otherwise, a binary that does not know --restore
if [ "\$1" = switch ]; then
  { echo "\$*"; [ ! -e "$N/stub.calls" ] || echo "after the sweep"; } >>"$N/stub.switch"
  [ ! -e "$N/stub.settings" ] || { cat "$N/stub.settings"; exit "\$(cat "$N/stub.settings.rc")"; }
  echo "error: unexpected argument '--restore' found" >&2
  exit 2
fi
echo called >>"$N/stub.calls"
[ ! -x "$N/stub.hook" ] || "$N/stub.hook"
cat "$N/stub.out"
exit "\$(cat "$N/stub.rc")"
EOF
  cat >"$N/bump" <<EOF
#!/bin/bash
python3 -I - "$N/state/manifest.json" "\$@" <<'PY'
import json, os, sys
path = sys.argv[1]
manifest = json.load(open(path))
for key in sys.argv[2:]:
    record = manifest["failures"].setdefault(key, {"error": "", "attempts": 0})
    record["attempts"] += 1
    record["error"] = os.environ.get("BUMP_ERROR", "boom")
json.dump(manifest, open(path, "w"))
PY
EOF
  printf '#!/bin/bash\necho "$1" >>"%s/alerts"\n' "$N" >"$N/alert"
  chmod +x "$N/stub" "$N/bump" "$N/alert"
  cat >"$N/night.conf" <<EOF
ENIGMA_BIN="$N/stub"
ENIGMA_VAULT_PATH="$N/vault"
ENIGMA_STATE_DIR="$N/state"
NIGHT_HOME="$N/night"
SNAPSHOT_ROOT="$N/snaps"
SNAPSHOT_HOME="$N/home"
SNAPSHOT_FILES=(.claude/settings.json .codex/config.toml .codex/auth.json .claude/.credentials.json tokens/x.json dir missing.json)
ALERT_CMD="$N/alert"
NIGHT_LOCK="$N/lock"
indexer_running() { false; }
EMBED_NIGHT=off
STAGES_NIGHT=off
EOF
  export ENIGMA_NIGHT_CONF="$N/night.conf"
}
# result PROCESSED FAILED ERRORS: what the stub prints, shaped like the real sweep output (noise, then indented JSON)
result() { printf 'Loading model\n{\n  "steps": {\n    "index": {\n      "processed": %s,\n      "failed": %s,\n      "remaining": 0\n    }\n  },\n  "errors": %s,\n  "applied": true\n}\n' "$1" "$2" "$3" >"$N/stub.out"; }
hook() { printf '#!/bin/bash\n"%s/bump" %s\n' "$N" "$*" >"$N/stub.hook" && chmod +x "$N/stub.hook"; }
# the same, failing the notes for a reason of their own
hook_fault() { printf '#!/bin/bash\nBUMP_ERROR="IoError: disk hiccup" "%s/bump" %s\n' "$N" "$*" >"$N/stub.hook" && chmod +x "$N/stub.hook"; }
# settings RC LINE…: what the stub answers to 'switch --restore'
settings() {
  echo "$1" >"$N/stub.settings.rc"
  shift
  printf '%s\n' "$@" >"$N/stub.settings"
}
# a night log without what differs between two runs: the clock, the folder names and the snapshot's name
plain_log() { sed -e 's/^\[[^]]*\] //' -e "s|$N|N|g" -e 's/[0-9-]*_[0-9]*$/SNAP/' "$N/night/nightly.log"; }
run_night() {
  out="$("$night/librarian-nightly.sh" 2>&1)"
  rc=$?
}
run_morning() {
  out="$("$night/morning-check.sh" 2>&1)"
  rc=$?
}
snap() {
  out="$("$night/snapshot.sh" "$@" 2>"$N/err")"
  rc=$?
}
stamp() { json "$N/night/night-finished.stamp" "[\"$1\"]"; }
count() { if [ -e "$1" ]; then wc -l <"$1" | tr -d ' '; else echo 0; fi; }

# ---------- snapshot (SN) ----------
fresh
snap take
S="$out"
t SN-01 "take prints the new dated folder" '[ $rc -eq 0 ] && [ -d "$S" ] && grep -qE "^$N/snaps/[0-9]{4}-[0-9]{2}-[0-9]{2}_[0-9]{6}\$" <<<"$S"'
t SN-01 "vault and state are byte-identical, lock left out" 'diff -r "$N/vault" "$S/vault" && diff -r -x caretaker.lock "$N/state" "$S/state" && [ ! -e "$S/state/caretaker.lock" ]'
t SN-01 "harness files copied, folder is owner-only, nothing partial" 'cmp "$N/home/.claude/settings.json" "$S/harness/.claude/settings.json" && cmp "$N/home/.codex/config.toml" "$S/harness/.codex/config.toml" && [ "$(mode "$N/snaps")" = 700 ] && ! ls "$N/snaps" | grep -q partial'
t SN-02 "credential files and folders are never copied" '[ -z "$(find "$S/harness" \( -name auth.json -o -name .credentials.json -o -name x.json -o -name dir \))" ] && [ "$(grep -c "(credential file or folder)" "$N/err")" = 4 ]'

echo "note changed" >"$N/vault/Note.md"
snap restore latest vault Note.md
t SN-05 "restore without --apply shows the difference only" '[ $rc -eq 0 ] && grep -q "^+note one" <<<"$out" && [ "$(cat "$N/vault/Note.md")" = "note changed" ]'
snap restore latest vault Folder
t SN-05 "an unchanged folder is reported as same" '[ "$out" = same ]'
rm "$N/vault/Folder/In.md"
echo extra >"$N/vault/Folder/Extra.md"
snap restore latest vault Note.md --apply
snap restore latest vault Folder --apply
t SN-06 "one file and one folder restored byte for byte" 'cmp "$N/vault/Note.md" "$S/vault/Note.md" && diff -r "$N/vault/Folder" "$S/vault/Folder"'
t SN-06 "the replaced versions are kept, not deleted" '[ -n "$(find "$N/snaps/replaced" -name Note.md)" ] && [ -n "$(find "$N/snaps/replaced" -name Extra.md)" ]'
echo "note changed again" >"$N/vault/Note.md"
chmod 000 "$S/vault/Note.md"
snap restore latest vault Note.md --apply
chmod 600 "$S/vault/Note.md"
t SN-12 "a restore whose copy fails leaves the target as it was" '[ $rc -eq 1 ] && [ "$(cat "$N/vault/Note.md")" = "note changed again" ] && grep -q "restore: cannot copy Note.md" "$N/err" && [ "$(ls -A "$N/vault")" = "$(printf "Folder\nNote.md")" ]'
snap restore latest vault Note.md --apply
t SN-12 "the same restore then goes through" '[ $rc -eq 0 ] && cmp "$N/vault/Note.md" "$S/vault/Note.md"'
before="$(find "$N/home" "$N/vault" -type f | sort | xargs shasum)"
snap restore latest harness .codex/auth.json --apply
t SN-07 "a credential file is refused" '[ $rc -eq 2 ] && grep -q "restore: refusing credential file .codex/auth.json" "$N/err"'
for bad in ../x /etc/x '' a/../b; do
  snap restore latest vault "$bad" --apply
  t SN-07 "bad path '$bad' refused" '[ $rc -eq 2 ] && grep -q "restore: bad path" "$N/err"'
done
snap restore 2000-01-01_000000 vault Note.md --apply
t SN-07 "unknown snapshot refused" '[ $rc -eq 2 ]'
snap restore latest vault Nope.md --apply
t SN-07 "a path that is not in the snapshot refused, nothing changed" '[ $rc -eq 2 ] && [ "$before" = "$(find "$N/home" "$N/vault" -type f | sort | xargs shasum)" ]'

snap restore latest harness .claude --apply
t SN-09 "a harness folder is never restored whole" '[ $rc -eq 2 ] && grep -q "restore: harness files are restored one at a time" "$N/err" && [ -f "$N/home/.claude/.credentials.json" ] && [ -f "$N/home/.claude/settings.json" ]'
echo "SNAPSHOT_KEEP=0" >>"$N/night.conf"
snap take
t SN-10 "SNAPSHOT_KEEP 0 is refused before anything runs" '[ $rc -eq 2 ] && grep -q "SNAPSHOT_KEEP must be a whole number above 0" "$N/err"'
echo "SNAPSHOT_KEEP=00" >>"$N/night.conf"
kept="$(ls "$N/snaps" | wc -l | tr -d ' ')"
snap take
t SN-10 "SNAPSHOT_KEEP 00 is zero too: refused, and no snapshot is removed" '[ $rc -eq 2 ] && grep -q "SNAPSHOT_KEEP must be a whole number above 0" "$N/err" && [ "$kept" -gt 0 ] && [ "$(ls "$N/snaps" | wc -l | tr -d " ")" = "$kept" ]'
echo "SNAPSHOT_KEEP=014" >>"$N/night.conf"
snap list
t SN-10 "SNAPSHOT_KEEP 014 is fourteen: accepted" '[ $rc -eq 0 ] && [ ! -s "$N/err" ]'

fresh
for day in 01 02 03 04 05 06 07 08 09 10 11 12 13 14 15 16; do mkdir -p "$N/snaps/2026-01-${day}_000000"; done
mkdir -p "$N/snaps/replaced/keep" "$N/snaps/other" "$N/snaps/2026-01-16_000001.partial"
snap take
t SN-03 "the newest 14 dates are kept, other folders untouched" '[ ! -e "$N/snaps/2026-01-03_000000" ] && [ -e "$N/snaps/2026-01-04_000000" ] && [ -d "$N/snaps/replaced/keep" ] && [ -d "$N/snaps/other" ] && [ "$("$night/snapshot.sh" list | wc -l | tr -d " ")" = 14 ] && ! ls "$N/snaps" | grep -q partial'

fresh
for day in 01 02 03 04 05 06 07 08 09 10 11 12 13 14 15 16; do mkdir -p "$N/snaps/2026-01-${day}_000000"; done
snap pin 2026-01-01_000000
pinned="$out"
snap take
t SN-11 "a pinned snapshot outlives the 14 days" '[ "$pinned" = "pinned 2026-01-01_000000" ] && [ -e "$N/snaps/2026-01-01_000000/PINNED" ] && [ ! -e "$N/snaps/2026-01-02_000000" ] && [ -e "$N/snaps/2026-01-04_000000" ]'
snap pin nope
t SN-11 "an unknown snapshot cannot be pinned" '[ $rc -eq 2 ] && grep -q "pin: no snapshot nope" "$N/err"'

fresh
mv "$N/vault" "$N/vault.gone"
snap take
t SN-04 "a failed copy leaves no snapshot behind" '[ $rc -eq 1 ] && [ -z "$(ls "$N/snaps")" ]'

fresh
mkdir -p "$N/snaps/2026-02-02_000000" "$N/snaps/2026-02-01_000000" "$N/snaps/2026-02-03_000000.partial"
snap list
t SN-08 "list prints whole snapshots, oldest first" '[ "$out" = "$(printf "2026-02-01_000000\n2026-02-02_000000")" ]'

# ---------- night run (NW) and morning check (MC) ----------
fresh
run_night
t NW-01 "a clean night exits 0 with a snapshot and a stamp" '[ $rc -eq 0 ] && [ "$("$night/snapshot.sh" list | wc -l | tr -d " ")" = 1 ] && [ "$(stamp exit)" = 0 ] && [ "$(stamp processed)" = 5 ] && [ "$(stamp failed)" = 0 ] && [ "$(stamp benched)" = 0 ] && [ "$(stamp outage)" = false ]'
t NW-01 "history has one line and no alert was sent" '[ "$(count "$N/night/night-history.jsonl")" = 1 ] && [ ! -e "$N/alerts" ]'
run_morning
t MC-01 "morning after a clean night: exit 0, silent" '[ $rc -eq 0 ] && [ -z "$out" ]'
echo $(($(date +%s) + 100)) >"$N/night/night-started.stamp"
run_morning
t MC-03 "a night that started but did not finish alerts" '[ $rc -eq 1 ] && grep -q "night did not finish" <<<"$out"'
echo 0 >"$N/night/night-started.stamp"
printf '{"finished": %s, "exit": 0, "processed": 0, "failed": 0, "benched": 0, "outage": false}\n' $(($(date +%s) - 21 * 3600)) >"$N/night/night-finished.stamp"
run_morning
t MC-03 "a finished stamp older than 20 hours alerts" '[ $rc -eq 1 ] && grep -q "night did not finish" <<<"$out"'
for bad in '' '{"finished": 17' 5; do
  printf '%s' "$bad" >"$N/night/night-finished.stamp"
  run_morning
  t MC-06 "an unreadable finished stamp ('$bad') alerts like a missing one" '[ $rc -eq 1 ] && grep -q "night did not finish" <<<"$out" && ! grep -q Traceback <<<"$out"'
done

fresh
mv "$N/vault" "$N/vault.gone"
run_night
t NW-02 "unreadable vault: exit 2, no sweep, one alert" '[ $rc -eq 2 ] && [ ! -e "$N/night/night-finished.stamp" ] && [ ! -e "$N/stub.calls" ] && [ "$(count "$N/alerts")" = 1 ]'

fresh
mkdir "$N/lock"
echo $$ >"$N/lock/pid"
run_night
t NW-03 "a skipped night exits 3 but still backs up" '[ $rc -eq 3 ] && [ "$("$night/snapshot.sh" list | wc -l | tr -d " ")" = 1 ] && [ ! -e "$N/stub.calls" ] && [ "$(cat "$N/lock/pid")" = $$ ] && [ "$(count "$N/alerts")" = 1 ]'

fresh
mkdir "$N/lock"
echo 1 >"$N/lock/pid"
: >"$N/lock/keep.txt"
run_night
t NW-27 "a folder that holds more than a pid file is not a lock: skipped, and nothing in it is removed" '[ $rc -eq 3 ] && [ -f "$N/lock/keep.txt" ] && [ "$(cat "$N/lock/pid")" = 1 ] && [ ! -e "$N/stub.calls" ] && grep -q "is not a lock folder" "$N/alerts"'
fresh
mkdir "$N/lock"
echo 1 >"$N/lock/pid"
run_night
t NW-27 "a stale lock (a dead pid and nothing else) is taken over, and released at the end" '[ $rc -eq 0 ] && [ -e "$N/stub.calls" ] && [ ! -e "$N/lock" ]'
fresh
mkdir "$N/lock"
run_night
t NW-29 "a lock folder without a pid, made just now, is live: skipped, and left as it is" '[ $rc -eq 3 ] && [ -d "$N/lock" ] && [ ! -e "$N/lock/pid" ] && [ ! -e "$N/stub.calls" ]'
fresh
mkdir "$N/lock"
python3 -I -c 'import os, sys, time; t = time.time() - 300; os.utime(sys.argv[1], (t, t))' "$N/lock"
run_night
t NW-29 "the same lock five minutes old is abandoned: taken over, and released at the end" '[ $rc -eq 0 ] && [ -e "$N/stub.calls" ] && [ ! -e "$N/lock" ]'

fresh
echo '{"hashes": {"Note.md": "h1"}, "failures": {"a": {"error": "x", "attempts": 2}}}' >"$N/state/manifest.json"
hook a b c
result 0 3 '{}'
run_night
t NW-04 "an outage exits 4 and uses up no try" '[ $rc -eq 4 ] && [ "$(json "$N/state/manifest.json" "[\"failures\"]")" = "{\"a\": {\"attempts\": 2, \"error\": \"x\"}}" ] && [ "$(json "$N/state/manifest.json" "[\"hashes\"]")" = "{\"Note.md\": \"h1\"}" ]'
t NW-04 "the stamp says outage, nothing benched, one alert" '[ "$(stamp outage)" = true ] && [ "$(stamp benched)" = 0 ] && [ "$(count "$N/alerts")" = 1 ]'

fresh
hook planted
result 2 1 '{}'
codes="" mornings=""
for _ in 1 2 3; do
  run_night
  codes="$codes$rc"
  run_morning
  mornings="$mornings$rc"
  third="$out"
  sleep 1 # snapshot names have one-second resolution
done
t NW-05 "one always-failing note never fails the night" '[ "$codes" = 000 ] && [ "$(stamp benched)" = 1 ] && [ "$(json "$N/state/manifest.json" "[\"failures\"][\"planted\"][\"attempts\"]")" = 3 ]'
rm "$N/stub.hook"
result 0 0 '{}'
run_night
codes="$codes$rc"
run_morning
mornings="$mornings$rc"
t MC-04 "the benched note alerts exactly once" '[ "$codes" = 0000 ] && [ "$mornings" = 0010 ] && grep -q "1 note(s) set aside after three failed tries" <<<"$third" && grep -q -- "--retry-failures" <<<"$third" && [ "$(count "$N/alerts")" = 1 ]'

fresh
result 1 0 '{"index": "boom"}'
run_night
t NW-06 "sweep errors exit 1" '[ $rc -eq 1 ] && [ "$(stamp exit)" = 1 ]'
fresh
printf '{\n  "steps": {\n    "index": null\n  },\n  "errors": {\n    "index": "ExtractorError: index outage"\n  }\n}\n' >"$N/stub.out"
run_night
t NW-06 "a failed index step exits 1" '[ $rc -eq 1 ] && [ "$(stamp exit)" = 1 ] && [ "$(stamp failed)" = 0 ]'
fresh
echo 1 >"$N/stub.rc"
run_night
t NW-06 "a failing binary exits 1" '[ $rc -eq 1 ] && [ "$(stamp exit)" = 1 ]'
fresh
echo "no json here" >"$N/stub.out"
run_night
t NW-06 "unreadable output exits 1" '[ $rc -eq 1 ] && [ "$(stamp exit)" = 1 ]'

fresh
echo x >"$N/snaps"
run_night
t NW-07 "a failed snapshot stops the night: exit 5, no sweep" '[ $rc -eq 5 ] && [ ! -e "$N/stub.calls" ] && [ ! -e "$N/night/night-finished.stamp" ]'

fresh
hook a
result 0 1 '{}'
run_night
t NW-08 "one failing note is not an outage" '[ $rc -eq 0 ] && [ "$(json "$N/state/manifest.json" "[\"failures\"][\"a\"][\"attempts\"]")" = 1 ]'

fresh
hook_fault a b
result 0 2 '{}'
run_night
t NW-09 "two notes failing for their own reasons are not an outage" '[ $rc -eq 0 ] && [ "$(stamp outage)" = false ] && [ "$(json "$N/state/manifest.json" "[\"failures\"][\"a\"][\"attempts\"]")" = 1 ] && [ "$(json "$N/state/manifest.json" "[\"failures\"][\"b\"][\"attempts\"]")" = 1 ]'

fresh
mkdir -p "$N/night"
echo '{"z": {"error": "old", "attempts": 2}}' >"$N/night/failures.pre-run.json"
echo '{broken' >"$N/state/manifest.json"
printf '#!/bin/bash\necho %s >"%s/state/manifest.json"\n"%s/bump" a b\n' "'{\"hashes\": {}, \"failures\": {}}'" "$N" "$N" >"$N/stub.hook"
chmod +x "$N/stub.hook"
result 0 2 '{}'
run_night
t NW-10 "stale pre-run records are never put back" '[ "$(json "$N/state/manifest.json" "[\"failures\"]")" = "{\"a\": {\"attempts\": 1, \"error\": \"boom\"}, \"b\": {\"attempts\": 1, \"error\": \"boom\"}}" ] && [ ! -e "$N/night/failures.pre-run.json" ]'

# the embedding step: a stub program that logs its arguments and whether the sweep's stamp was already written
embed_stub() {
  cat >"$N/embed" <<STUB
#!/bin/bash
echo "\$*" >>"$N/embed.calls"
[ -e "$N/night/night-finished.stamp" ] && echo stamped >>"$N/embed.calls"
echo "embed: stub output"
exit $1
STUB
  chmod +x "$N/embed"
  printf 'EMBED_NIGHT=on\nENIGMA_NIGHT_BIN="%s/embed"\n' "$N" >>"$N/night.conf"
}
# bare DROP...: night.conf without the lines that start with these names; derived: the state folder the servers
# would use for this vault under HOME=$N/home, worked out apart from lib.sh
bare() {
  local a=()
  for v in "$@"; do a+=(-e "^$v="); done
  grep -v "${a[@]}" "$N/night.conf" >"$N/night.conf.new" && mv "$N/night.conf.new" "$N/night.conf"
}
derived() { python3 -I -c 'import hashlib, os, sys; print(os.path.join(sys.argv[2], ".enigma-mcp", hashlib.sha256(os.path.realpath(sys.argv[1]).encode()).hexdigest()[:12]))' "$N/vault" "$N/home"; }
fresh
bare ENIGMA_STATE_DIR EMBED_NIGHT STAGES_NIGHT
D="$(derived)"
mkdir -p "$N/home/.enigma-mcp" && mv "$N/state" "$D"
echo '{"hashes": {}, "failures": {"x": {"error": "e", "attempts": 1}}}' >"$D/manifest.json"
# beside ENIGMA_BIN, answering as enigma-night does under mode lite
printf '#!/bin/bash\necho "$*" >>"%s/embed.calls"\necho "lite: nothing to do"\n' "$N" >"$N/enigma-night"
chmod +x "$N/enigma-night"
out="$(HOME="$N/home" "$night/librarian-nightly.sh" 2>&1)"
rc=$?
t NW-11 "on by default: stages, embed and stop run from enigma-night beside ENIGMA_BIN; nothing to do is a quiet night" '[ $rc -eq 0 ] && [ ! -e "$N/alerts" ] && [ "$(cut -d" " -f1,3,4 "$N/embed.calls")" = "$(printf "stages --state-dir %s\nembed --state-dir %s\nstop --state-dir %s" "$D" "$D" "$D")" ] && grep -q "^lite: nothing to do" "$N/night/nightly.log"'
t NW-30 "no ENIGMA_STATE_DIR: the night reads the state folder derived from the vault" '[ "$(stamp processed)" = 5 ] && [ "$(json "$N/night/failures.pre-run.json" "[\"x\"][\"attempts\"]")" = 1 ]'
fresh
bare ENIGMA_STATE_DIR
rm -rf "$N/vault"
out="$(HOME="$N/home" "$night/librarian-nightly.sh" 2>&1)"
rc=$?
t NW-30 "no ENIGMA_STATE_DIR and a vault that cannot be read: exit 2 with one alert, no state folder named, no sweep" '[ $rc -eq 2 ] && [ "$(cat "$N/alerts")" = "Enigma night: cannot read the vault" ] && [ ! -e "$N/home/.enigma-mcp" ] && [ ! -e "$N/stub.calls" ]'
fresh
printf 'EMBED_NIGHT=on\nENIGMA_NIGHT_BIN="%s/absent"\n' "$N" >>"$N/night.conf"
run_night
t NW-11 "switched on without a program: backup and sweep still run, then exit 6 with one alert" '[ $rc -eq 6 ] && [ -e "$N/stub.calls" ] && [ "$("$night/snapshot.sh" list | wc -l | tr -d " ")" = 1 ] && [ "$(stamp exit)" = 0 ] && [ "$(count "$N/alerts")" = 1 ] && grep -q "embedding step: ENIGMA_NIGHT_BIN is not a program" "$N/night/nightly.log"'

fresh
embed_stub 0
run_night
want="embed $N/vault --state-dir $N/state --deadline $(($(cat "$N/night/night-started.stamp") + 3300))"
t NW-12 "the step runs once, after the sweep's stamp, with the absolute deadline; then a leftover server is stopped" '[ $rc -eq 0 ] && [ "$(cat "$N/embed.calls")" = "$(printf "%s\nstamped\nstop %s --state-dir %s\nstamped" "$want" "$N/vault" "$N/state")" ]'
t NW-12 "its output and exit code are in the night log" 'grep -q "^embed: stub output" "$N/night/nightly.log" && grep -q "embedding step rc=0" "$N/night/nightly.log"'
# a second run that starts during this one (and skips at the lock) rewrites the start stamp
fresh
embed_stub 0
printf '#!/bin/bash\ncp "%s/night/night-started.stamp" "%s/started.seen"\necho $(($(date +%%s) + 7200)) >"%s/night/night-started.stamp"\n' "$N" "$N" "$N" >"$N/stub.hook"
chmod +x "$N/stub.hook"
run_night
want="embed $N/vault --state-dir $N/state --deadline $(($(cat "$N/started.seen") + 3300))"
t NW-28 "a start stamp rewritten during the night does not move this run's deadline" '[ $rc -eq 0 ] && [ "$(head -1 "$N/embed.calls")" = "$want" ]'

fresh
embed_stub 12
run_night
t NW-13 "a health failure of the step exits 6 with one alert; the sweep's stamp is unchanged" '[ $rc -eq 6 ] && [ "$(count "$N/alerts")" = 1 ] && [ "$(stamp exit)" = 0 ] && [ "$(stamp processed)" = 5 ]'
for other in 75 3 137; do
  fresh
  embed_stub "$other"
  run_night
  t NW-13 "the step exiting $other leaves the night at exit 0, no alert" '[ $rc -eq 0 ] && [ ! -e "$N/alerts" ] && grep -q "embedding step rc=$other" "$N/night/nightly.log"'
done
fresh
embed_stub 3
run_night
t NW-31 "the step exiting 3: another run holds the lock, so its model server is not stopped" '[ $rc -eq 0 ] && grep -q "^embed " "$N/embed.calls" && ! grep -q "^stop " "$N/embed.calls"'
fresh
embed_stub 12
result 5 0 '{"index": "boom"}'
run_night
t NW-13 "a sweep error keeps its own exit code" '[ $rc -eq 1 ] && [ "$(stamp exit)" = 1 ]'

# NW-14/15: the stages step runs before the embedding step, with the same deadline (spec/20 §5)
# stages_stub STAGES_RC [EMBED_RC]
stages_stub() {
  cat >"$N/embed" <<STUB
#!/bin/bash
echo "\$*" >>"$N/embed.calls"
[ -e "$N/night/night-finished.stamp" ] && echo stamped >>"$N/embed.calls"
echo "\$1: stub output"
[ "\$1" = stages ] && exit $1
[ "\$1" = embed ] && exit ${2:-0}
exit 0
STUB
  chmod +x "$N/embed"
  printf 'EMBED_NIGHT=on\nSTAGES_NIGHT=on\nENIGMA_NIGHT_BIN="%s/embed"\n' "$N" >>"$N/night.conf"
}
fresh
stages_stub 0
run_night
d=$(($(cat "$N/night/night-started.stamp") + 3300))
t NW-14 "stages runs after the sweep's stamp and before embed, with the same deadline" '[ $rc -eq 0 ] && [ "$(head -4 "$N/embed.calls")" = "$(printf "stages %s --state-dir %s --deadline %s\nstamped\nembed %s --state-dir %s --deadline %s\nstamped" "$N/vault" "$N/state" "$d" "$N/vault" "$N/state" "$d")" ] && grep -q "stages step rc=0" "$N/night/nightly.log"'
fresh
embed_stub 0
run_night
t NW-14 "STAGES_NIGHT=off never runs stages" '! grep -q "^stages" "$N/embed.calls"'
fresh
stages_stub 2
run_night
t NW-15 "a stages step that fails exits 6 with one alert; the embedding step still runs" '[ $rc -eq 6 ] && [ "$(count "$N/alerts")" = 1 ] && grep -q "^embed " "$N/embed.calls"'
fresh
stages_stub 3
run_night
t NW-15 "another run working (3) is no alert" '[ $rc -eq 0 ] && [ ! -e "$N/alerts" ]'

# NW-16…NW-20: the settings check before the sweep (spec/17 §3.2 step 6)
RESTORED="switches.json was damaged; the last good copy was put back"
NO_COPY="switches.json is damaged and there is no good copy to put back; the defaults are in use"
NOT_PUT_BACK="switches.json is damaged and could not be put back; the last good copy is in use"
SAME="switches.json is not damaged; nothing was changed"
fresh
settings 0 "$RESTORED"
run_night
t NW-16 "a restored settings file: the sweep still runs, then exit 6 with the stamp at exit 0" '[ $rc -eq 6 ] && [ "$(count "$N/stub.calls")" = 1 ] && [ "$(stamp exit)" = 0 ] && [ "$(stamp processed)" = 5 ]'
t NW-16 "the binary is asked once, before the sweep" '[ "$(cat "$N/stub.switch")" = "switch --restore" ]'
t NW-16 "one alert and one log line say it" '[ "$(cat "$N/alerts")" = "Enigma night: the settings file was damaged; the last good copy was put back, but no note goes to an agent until extractor_lane is set again" ] && [ "$(grep -c "the settings file was damaged; the last good copy was put back, but no note goes to an agent until extractor_lane is set again" "$N/night/nightly.log")" = 1 ]'
fresh
settings 0 "$RESTORED"
result 5 0 '{"index": "boom"}'
run_night
t NW-16 "a sweep error keeps its own exit code and alert" '[ $rc -eq 1 ] && [ "$(cat "$N/alerts")" = "Enigma night: the sweep reported an error (see nightly.log)" ]'
fresh
settings 0 "$RESTORED"
embed_stub 12
run_night
t NW-16 "an embedding step that needs attention is named after the settings finding, in one alert" '[ $rc -eq 6 ] && [ "$(cat "$N/alerts")" = "Enigma night: the settings file was damaged; the last good copy was put back, but no note goes to an agent until extractor_lane is set again; the embedding step also needs attention (see nightly.log)" ]'

fresh
settings 1 "$NO_COPY"
run_night
t NW-17 "a damaged settings file without a good copy: the sweep still runs, then exit 6 with one alert" '[ $rc -eq 6 ] && [ "$(count "$N/stub.calls")" = 1 ] && [ "$(stamp exit)" = 0 ] && [ "$(cat "$N/alerts")" = "Enigma night: the settings file is damaged and there is no good copy to put back; the defaults are in use" ]'

fresh
settings 1 "$NOT_PUT_BACK"
run_night
t NW-21 "a damaged settings file that could not be put back: the sweep still runs, then exit 6 with one alert" '[ $rc -eq 6 ] && [ "$(count "$N/stub.calls")" = 1 ] && [ "$(stamp exit)" = 0 ] && [ "$(cat "$N/alerts")" = "Enigma night: the settings file is damaged and could not be put back; the last good copy is in use" ] && [ "$(grep -c "the settings file is damaged and could not be put back; the last good copy is in use" "$N/night/nightly.log")" = 1 ]'

fresh
settings 0 "$SAME" "settings not allowed: 2"
run_night
t NW-18 "settings that are not allowed: the sweep still runs, then exit 6 with their number" '[ $rc -eq 6 ] && [ "$(count "$N/stub.calls")" = 1 ] && [ "$(cat "$N/alerts")" = "Enigma night: 2 setting(s) in the settings file are not allowed and stay at their default" ]'
for odd in "settings not allowed: 0" "settings not allowed: two" "settings not allowed: 2"$'\n'"more: 3"; do
  fresh
  settings 0 "$SAME" "$odd"
  run_night
  t NW-18 "'${odd//$'\n'/ / }' is no finding" '[ $rc -eq 0 ] && [ ! -e "$N/alerts" ]'
done

fresh
run_night
older="$(plain_log)"
t NW-20 "a binary that does not know --restore: exit 0, no alert, asked once" '[ $rc -eq 0 ] && [ ! -e "$N/alerts" ] && [ "$(cat "$N/stub.switch")" = "switch --restore" ]'
t NW-20 "nothing of its answer is in the log" '! grep -q -i -e settings -e "unexpected argument" "$N/night/nightly.log"'
fresh
settings 0 "$(cat "$N/stub.out")"
run_night
t NW-20 "a binary that answers every command with the sweep's result: exit 0, no alert, the same log" '[ $rc -eq 0 ] && [ ! -e "$N/alerts" ] && [ "$(plain_log)" = "$older" ]'
fresh
settings 0 "$SAME"
run_night
t NW-19 "a settings file that is not damaged: exit 0, no alert, not one more byte in the log" '[ $rc -eq 0 ] && [ ! -e "$N/alerts" ] && [ -n "$older" ] && [ "$(plain_log)" = "$older" ]'

# NW-22…NW-26: a step that needs attention on a night with a settings finding (spec/17 §3.2 step 7, spec/20 §5)
FOUND="Enigma night: the settings file was damaged; the last good copy was put back, but no note goes to an agent until extractor_lane is set again"
ALSO_STAGES="; the stages step also needs attention (see nightly.log)"
ALSO_EMBED="; the embedding step also needs attention (see nightly.log)"
absent() { printf '%s=on\n' "$@" >>"$N/night.conf" && printf 'ENIGMA_NIGHT_BIN="%s/absent"\n' "$N" >>"$N/night.conf"; }
fresh
settings 0 "$RESTORED"
stages_stub 2
run_night
t NW-22 "a settings finding and a stages step that fails: exit 6, one alert that names both; the embedding step still runs" '[ $rc -eq 6 ] && [ "$(cat "$N/alerts")" = "$FOUND$ALSO_STAGES" ] && [ "$(stamp exit)" = 0 ] && grep -q "^embed " "$N/embed.calls"'

fresh
settings 1 "$NO_COPY"
absent STAGES_NIGHT
run_night
t NW-23 "a settings finding and a stages step switched on without a program: exit 6, one alert that names both" '[ $rc -eq 6 ] && [ "$(cat "$N/alerts")" = "Enigma night: the settings file is damaged and there is no good copy to put back; the defaults are in use$ALSO_STAGES" ] && grep -q "stages step: ENIGMA_NIGHT_BIN is not a program" "$N/night/nightly.log"'

fresh
settings 0 "$SAME" "settings not allowed: 2"
embed_stub 12
run_night
t NW-24 "a settings finding and an embedding step that exits 12: exit 6, one alert that names both; the stamp is unchanged" '[ $rc -eq 6 ] && [ "$(cat "$N/alerts")" = "Enigma night: 2 setting(s) in the settings file are not allowed and stay at their default$ALSO_EMBED" ] && [ "$(stamp exit)" = 0 ] && [ "$(stamp processed)" = 5 ]'
fresh
settings 0 "$RESTORED"
absent EMBED_NIGHT
run_night
t NW-24 "the same with the embedding step switched on without a program" '[ $rc -eq 6 ] && [ "$(cat "$N/alerts")" = "$FOUND$ALSO_EMBED" ]'

fresh
settings 0 "$RESTORED"
stages_stub 2 12
run_night
t NW-25 "a settings finding and both steps failing: exit 6, one alert with both clauses in the order the steps run" '[ $rc -eq 6 ] && [ "$(cat "$N/alerts")" = "$FOUND$ALSO_STAGES$ALSO_EMBED" ] && [ "$(stamp exit)" = 0 ]'
fresh
settings 0 "$RESTORED"
absent STAGES_NIGHT EMBED_NIGHT
run_night
t NW-25 "the same with both steps switched on without a program" '[ $rc -eq 6 ] && [ "$(cat "$N/alerts")" = "$FOUND$ALSO_STAGES$ALSO_EMBED" ]'

fresh
stages_stub 2 12
run_night
t NW-26 "without a settings finding both steps failing give the stages step's text alone, as before" '[ $rc -eq 6 ] && [ "$(cat "$N/alerts")" = "Enigma night: the stages step needs attention (see nightly.log)" ]'
fresh
embed_stub 12
run_night
t NW-26 "without a settings finding a failing embedding step gives its own text alone, as before" '[ $rc -eq 6 ] && [ "$(cat "$N/alerts")" = "Enigma night: the embedding step needs attention (see nightly.log)" ]'
fresh
settings 0 "$RESTORED"
stages_stub 3 75
run_night
t NW-26 "with a finding, a stages step that exits 3 and an embedding step that exits 75 add nothing" '[ $rc -eq 6 ] && [ "$(cat "$N/alerts")" = "$FOUND" ] && grep -q "stages step rc=3" "$N/night/nightly.log" && grep -q "embedding step rc=75" "$N/night/nightly.log"'
fresh
settings 0 "$RESTORED"
stages_stub 2 12
result 5 0 '{"index": "boom"}'
run_night
t NW-26 "with a sweep error the alert stays the sweep's, whatever the finding and the steps" '[ $rc -eq 1 ] && [ "$(cat "$N/alerts")" = "Enigma night: the sweep reported an error (see nightly.log)" ]'
# the outage of NW-04: a clause keyed on the finding alone, or on "not a sweep error", would show here
fresh
echo '{"hashes": {"Note.md": "h1"}, "failures": {"a": {"error": "x", "attempts": 2}}}' >"$N/state/manifest.json"
hook a b c
result 0 3 '{}'
settings 0 "$RESTORED"
stages_stub 2 12
run_night
t NW-26 "with an outage the alert stays the outage's, whatever the finding and the steps" '[ $rc -eq 4 ] && [ "$(cat "$N/alerts")" = "Enigma night: all 3 notes failed (outage?). No note lost a try." ] && grep -q "the settings file was damaged; the last good copy was put back, but no note goes to an agent until extractor_lane is set again" "$N/night/nightly.log" && grep -q "stages step rc=2" "$N/night/nightly.log" && grep -q "embedding step rc=12" "$N/night/nightly.log"'

fresh
mkdir -p "$N/night"
run_morning
t MC-02 "no finished stamp: exit 1 with the retry command and one alert" '[ $rc -eq 1 ] && grep -q "night did not finish" <<<"$out" && grep -q -- "index .* --retry-failures" <<<"$out" && [ "$(count "$N/alerts")" = 1 ]'

fresh
run_night
failing='{"finished": 1, "exit": 0, "processed": 1, "failed": 1, "benched": 0, "outage": false}'
printf '%s\n%s\n' "$failing" "$failing" >>"$N/night/night-history.jsonl"
run_morning
t MC-05 "two failing nights do not alert" '[ $rc -eq 0 ]'
printf '%s\n' "$failing" >>"$N/night/night-history.jsonl"
run_morning
t MC-05 "three failing nights alert" '[ $rc -eq 1 ] && grep -q "notes failed three nights running" <<<"$out"'

echo "$fails check(s) failed"
[ "$fails" -eq 0 ]
