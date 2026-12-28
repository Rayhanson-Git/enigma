#!/bin/bash
# V2 rollback (spec/26-cutover.md §4): every backed-up file back in place, byte for byte; nothing deleted.
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
backup="${1:-}"
[ -r "$backup/WHERE" ] && [ -r "$backup/SHA256SUMS" ] || die "usage: $0 BACKUP (a folder made by cutover.sh)"
(cd "$backup" && shasum -a 256 -c --quiet SHA256SUMS) || die "the backup does not match its SHA256SUMS; nothing was changed"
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
say "rolled back from $backup; servers started since the cutover still run the new build until the agents that started them are restarted (stale-check.sh does not find these: it looks for servers older than the cutover)"
