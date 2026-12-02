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
# What the repository already publishes is not vault material. That is what is committed, never an uncommitted
# edit: a rebuild after a refusal must not clear the line the commit was refused for. Before the first commit
# the tracked files stand in, because the guard has to exist before anything can be committed.
if git rev-parse -q --verify HEAD >/dev/null 2>&1; then
  mkdir "$tmp/head"
  git -C "$(git rev-parse --show-toplevel)" archive HEAD | tar -xf - -C "$tmp/head"
  find "$tmp/head" -type f -print0 | hashes >"$tmp/repo-hashes"
  find "$tmp/head" -type f -print0 | xargs -0 cat | trim_long >"$tmp/repo-lines"
else
  git ls-files -z | hashes >"$tmp/repo-hashes"
  git ls-files -z | xargs -0 cat | trim_long >"$tmp/repo-lines"
fi
# built under a temporary name: a failed build leaves the previous data, never an empty list that passes everything
find "$vault" -type f -print0 | hashes | LC_ALL=C comm -23 - "$tmp/repo-hashes" >"$tmp/vault-hashes"
find "$vault" -type f \( -name '*.md' -o -name '*.txt' -o -name '*.json' -o -name '*.yaml' -o -name '*.yml' -o -name '*.csv' -o -name '*.canvas' -o -name '*.html' \) -print0 |
  xargs -0 cat | trim_long | LC_ALL=C comm -23 - "$tmp/repo-lines" >"$tmp/vault-lines"
mv "$tmp/vault-hashes" "$guard/vault-hashes.txt"
mv "$tmp/vault-lines" "$guard/vault-lines.txt"
echo "guard data: $(wc -l <"$guard/vault-hashes.txt" | tr -d ' ') file hashes, $(wc -l <"$guard/vault-lines.txt" | tr -d ' ') lines"
