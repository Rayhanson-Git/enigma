#!/bin/bash
# Builds the commit guard's data from a vault copy (spec/17-footing.md §2). Run inside the repository.
set -euo pipefail
[ $# -eq 2 ] || { echo "usage: build-guard.sh VAULT_COPY GUARD" >&2; exit 2; }
vault="$1" guard="$2"
[ -d "$vault" ] || { echo "build-guard: no vault copy at $vault" >&2; exit 2; }
mkdir -p "$guard"
chmod 700 "$guard"
[ -e "$guard/deny.txt" ] || : >"$guard/deny.txt"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
trim_long() { LC_ALL=C sed 's/^[[:space:]]*//;s/[[:space:]]*$//' | LC_ALL=C awk 'length($0) >= 60' | LC_ALL=C sort -u; }
hashes() { xargs -0 shasum -a 256 | cut -d' ' -f1 | LC_ALL=C sort -u; }
# what the repository already publishes is not vault material
git ls-files -z | hashes >"$tmp/repo-hashes"
git ls-files -z | xargs -0 cat | trim_long >"$tmp/repo-lines"
# built under a temporary name: a failed build leaves the previous data, never an empty list that passes everything
find "$vault" -type f -print0 | hashes | LC_ALL=C comm -23 - "$tmp/repo-hashes" >"$tmp/vault-hashes"
find "$vault" -type f \( -name '*.md' -o -name '*.txt' -o -name '*.json' -o -name '*.yaml' -o -name '*.yml' -o -name '*.csv' -o -name '*.canvas' -o -name '*.html' \) -print0 |
  xargs -0 cat | trim_long | LC_ALL=C comm -23 - "$tmp/repo-lines" >"$tmp/vault-lines"
mv "$tmp/vault-hashes" "$guard/vault-hashes.txt"
mv "$tmp/vault-lines" "$guard/vault-lines.txt"
echo "guard data: $(wc -l <"$guard/vault-hashes.txt" | tr -d ' ') file hashes, $(wc -l <"$guard/vault-lines.txt" | tr -d ' ') lines"
