#!/bin/bash
# V2 rollback (spec/26-cutover.md §4): every backed-up file back in place, byte for byte; nothing deleted.
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
backup="${1:-}"
[ -r "$backup/WHERE" ] && [ -r "$backup/SHA256SUMS" ] || die "usage: $0 BACKUP (a folder made by cutover.sh)"
(cd "$backup" && shasum -a 256 -c --quiet SHA256SUMS) || die "the backup does not match its SHA256SUMS; nothing was changed"
where() { awk -F'\t' -v want="$1" 'index($1, want) == 1 { print $2; exit }' "$backup/WHERE"; } # the first original whose copy's name begins so
installed="$(where bin/enigma-mcp)"; script="$(where night/)"
# a round of notes that is being read ends by writing its own manifest over the restored one (26 §4)
no_night "${installed%/*}" "${script%/*}" rollback

# what cannot be read or put back stops the rollback here, before its first change
while IFS=$'\t' read -r name orig; do
  [ -e "$backup/$name" ] || die "$name is not in the backup; nothing was changed"
  [ -d "$backup/$name" ] || [ ! -e "$orig" ] || { [ -f "$orig" ] && [ -r "$orig" ]; } || die "$orig is not a file that can be read; nothing was changed"
done <"$backup/WHERE"

# A no to cloud calls outlives the way back (26 §4). The lane alone does not hold a 2.0 night, whose focus and keys
# stages ask the day's cap and never the lane, so the cap becomes 0 with it.
js() { osascript -l JavaScript -e "function run(a) { let d; try { d = JSON.parse(a[0]) } catch (e) {}
  if (!d || typeof d !== 'object' || Array.isArray(d)) return 'unreadable'; $1 }" "$(cat "$2")"; }
lane() { # FILE: open, none or unreadable (the file, or a lane that is no lane: it may be the owner's no, as 2.1 reads it)
  if ! iconv -f UTF-8 -t UTF-8 "$1" >/dev/null 2>&1; then echo unreadable; return; fi
  js "const v = d.extractor_lane, w = typeof v === 'string' ? v.trim().toLowerCase() : ''
    return v === undefined || ['claude', 'codex', 'both'].includes(w) ? 'open' : w === 'none' ? 'none' : 'unreadable'" "$1"
}
looked() { # FILE: lane FILE, or the end of the rollback
  local l; l="$(lane "$1")" && [ -n "$l" ] || die "the settings in $1 could not be looked at (osascript failed); nothing was changed"
  echo "$l"
}
state="$(where state/)"; state="${state%/*}"; held=""
main="$state/switches.json"; good="$state/switches.good.json"
if [ -z "$state" ]; then
  say "this backup does not name the state folder: if you recorded a no to cloud calls since the cutover, record it again"
else
  now=open; was=""
  if [ -e "$main" ]; then
    [ -f "$main" ] && [ -r "$main" ] || die "$main is not a file that can be read; nothing was changed"
    now="$(looked "$main")"
  elif [ -f "$good" ]; then
    now="$(looked "$good")"; [ "$now" = none ] || now=open
  fi
  [ ! -f "$backup/state/switches.json" ] || was="$(looked "$backup/state/switches.json")"
  if [ "$now" != open ] && [ "$was" != none ]; then
    held="$(mktemp)"; trap 'rm -f "$held"' EXIT # mode 600, as the settings have it (16)
    echo '{}' >"$held"
    # the settings of the cutover; without them the present ones
    for f in "$backup/state/switches.json" "$backup/state/switches.good.json" "$main" "$good"; do
      [ -f "$f" ] && iconv -f UTF-8 -t UTF-8 "$f" >/dev/null 2>&1 || continue
      text="$(js "return JSON.stringify(d, null, 2)" "$f")" && [ -n "$text" ] || die "the settings in $f could not be looked at (osascript failed); nothing was changed"
      [ "$text" != unreadable ] || continue
      printf '%s\n' "$text" >"$held"
      break
    done
    text="$(js "d.extractor_lane = 'none'; d.daily_calls = '0'; return JSON.stringify(d, null, 2)" "$held")" && [ -n "$text" ] || die "the settings could not be given your no to cloud calls (osascript failed); nothing was changed"
    printf '%s\n' "$text" >"$held"
  fi
fi
replaced="$backup/replaced-$(date +%Y%m%d-%H%M%S)"
put() { # put COPY ORIGINAL NAME: one file back, by rename; the version it replaces is kept first
  local copy="$1" orig="$2" name="$3"
  if [ -f "$orig" ] && ! cmp -s "$copy" "$orig"; then
    mkdir -p "$(dirname "$replaced/$name")"
    cp -p "$orig" "$replaced/$name"
  fi
  mkdir -p "$(dirname "$orig")"
  cp -p "$copy" "$orig.rollback-new"
  mv -f "$orig.rollback-new" "$orig"
}
bad=0
if [ -n "$held" ]; then # first, so no moment is left in which the older programs find the lane of the cutover
  for f in "$main" "$good"; do put "$held" "$f" "state/${f##*/}"; done
fi
while IFS=$'\t' read -r name orig; do
  case "$name" in state/switches.json | state/switches.good.json) [ -z "$held" ] || continue ;; esac
  if [ -d "$backup/$name" ]; then
    while IFS= read -r -d '' f; do
      rel="${f#"$backup/$name/"}"
      put "$f" "$orig/$rel" "$name/$rel"
      cmp -s "$f" "$orig/$rel" || { echo "rollback: $orig/$rel differs" >&2; bad=1; }
    done < <(find "$backup/$name" -type f -print0)
  else
    put "$backup/$name" "$orig" "$name"
    cmp -s "$backup/$name" "$orig" || { echo "rollback: $orig differs" >&2; bad=1; }
  fi
done <"$backup/WHERE"
[ "$bad" = 0 ] || exit 1
# a program from before 2.1 knows no transcript notes (spec/36-transcripts.md)
if [ -r "$backup/VAULT_PATH" ]; then vault="$(cat "$backup/VAULT_PATH")"
else # a backup from an older cutover.sh names the vault only through its graph
  vault="$(awk -F'\t' '$1 == "vault/Claude/Graph" { print $2 }' "$backup/WHERE")"
  vault="${vault%/Claude/Graph}"
fi
if [ -z "$vault" ]; then
  say "this backup does not name the vault: if the vault holds a folder Claude/Transcripts (what was said in voice clips), a program older than 2.1 reads it as ordinary notes and sends them to the cloud agent. Move that folder out of the vault before the next night if you do not want that"
elif [ -d "$vault/Claude/Transcripts" ]; then
  say "$vault/Claude/Transcripts holds transcript notes (what was said in voice clips): a program older than 2.1 reads them as ordinary notes and sends them to the cloud agent. Move that folder out of the vault before the next night if you do not want that"
fi
if [ -n "$held" ]; then
  say "extractor_lane is none and daily_calls is 0 now: a no to cloud calls was recorded since the cutover, or the settings file could not be read and may have held one. A 2.0 program sends nothing this way, and its night reports an error. To allow the calls again set both (enigma-mcp switch extractor_lane claude, enigma-mcp switch daily_calls 60)"
  [ -n "$was" ] || say "CAREFUL: this backup holds no settings file. If the version you go back to is older than 2.0, your no does not hold: a 1.x program reads no settings file and sends notes to its agent. Take its night and Librarian jobs out of the scheduler first"
fi
[ ! -d "$replaced" ] || say "what this replaced is kept in $replaced ($(find "$replaced" -type f | wc -l | tr -d ' ') file(s)). Settings and entity notes are the ones of the cutover, and notes changed since then are read again by the next nights"
say "rolled back from $backup; servers started since the cutover still run the new build until the agents that started them are restarted (stale-check.sh does not find these: it looks for servers older than the cutover)"
