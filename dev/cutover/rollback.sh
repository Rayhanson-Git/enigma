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

# A no to cloud calls outlives the way back (26 §4): it is read the way 2.1 reads it (22 §1), where a file that cannot
# be read, or a lane that is none of the known ones, may be the owner's no.
lane() { # FILE: open, none or unreadable; dies when it cannot be told
  if ! iconv -f UTF-8 -t UTF-8 "$1" >/dev/null 2>&1; then echo unreadable; return; fi
  osascript -l JavaScript -e 'function run(a) {
    let d; try { d = JSON.parse(a[0]) } catch (e) { return "unreadable" }
    if (!d || typeof d !== "object" || Array.isArray(d)) return "unreadable"
    const v = d.extractor_lane
    return v === undefined || (typeof v === "string" && ["claude", "codex", "both"].includes(v.trim().toLowerCase())) ? "open" : "none"
  }' "$(cat "$1")"
}
settings="$(where state/switches.json)"; held=""
if [ -n "$settings" ] && [ -e "$settings" ]; then
  now="$(lane "$settings")" && [ -n "$now" ] || die "the settings file could not be looked at (osascript failed); nothing was changed"
  [ "$now" = open ] || held="$(mktemp -d)"
fi
if [ -n "$held" ]; then
  trap 'rm -rf "$held"' EXIT
  for f in switches.json switches.good.json; do
    [ -f "$backup/state/$f" ] || continue
    was="$(lane "$backup/state/$f")" && [ -n "$was" ] || die "the kept settings could not be looked at (osascript failed); nothing was changed"
    [ "$was" = open ] || continue
    cp -p "$backup/state/$f" "$held/$f"
    osascript -l JavaScript -e 'function run(a) { const d = JSON.parse(a[0]); d.extractor_lane = "none"; return JSON.stringify(d, null, 2) }' "$(cat "$backup/state/$f")" >"$held/$f" && [ -s "$held/$f" ] ||
      die "the kept settings could not be given your no to cloud calls (osascript failed); nothing was changed"
  done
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
while IFS=$'\t' read -r name orig; do
  if [ -d "$backup/$name" ]; then
    while IFS= read -r -d '' f; do
      rel="${f#"$backup/$name/"}"
      put "$f" "$orig/$rel" "$name/$rel"
      cmp -s "$f" "$orig/$rel" || { echo "rollback: $orig/$rel differs" >&2; bad=1; }
    done < <(find "$backup/$name" -type f -print0)
  else
    copy="$backup/$name"
    [ -z "$held" ] || [ ! -f "$held/${name#state/}" ] || copy="$held/${name#state/}"
    put "$copy" "$orig" "$name"
    cmp -s "$copy" "$orig" || { echo "rollback: $orig differs" >&2; bad=1; }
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
[ -z "$(ls "$held" 2>/dev/null)" ] || say "extractor_lane is none now: a no to cloud calls was recorded since the cutover, or the settings file could not be read and may have held one. No note is sent, and the older night reports an error, until you set it again (enigma-mcp switch extractor_lane claude)"
[ ! -d "$replaced" ] || say "what stood there before is kept in $replaced ($(find "$replaced" -type f | wc -l | tr -d ' ') file(s), settings and entity notes changed since the cutover among them); notes changed since the cutover are read again by the next nights"
say "rolled back from $backup; servers started since the cutover still run the new build until the agents that started them are restarted (stale-check.sh does not find these: it looks for servers older than the cutover)"
