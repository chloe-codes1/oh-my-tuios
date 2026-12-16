#!/bin/bash
# Refuses private text in tracked files. Pass --staged to look only at the files of the next commit.
# Your own words, one per line, go in ~/.config/oh-my-tuios/private-words or $PRIVATE_WORDS.
set -euo pipefail
cd "$(dirname "$0")/.."

if [ "${1:-}" = --staged ]; then
  files() { git diff --cached --name-only -z --diff-filter=d; }
  where=--cached
else
  files() { git ls-files -z; }
  where=
fi
[ -n "$(files | tr -d '\0')" ] || exit 0

search() { # LABEL GREP-ARGUMENTS...
  local label=$1 found
  shift
  # shellcheck disable=SC2086
  found=$(files | xargs -0 git grep -n -I $where "$@" -- 2>/dev/null || true)
  [ -z "$found" ] || { printf '%s:\n%s\n' "$label" "$found" >&2; failed=1; }
}

failed=0
search "Home folder path" -E '/(Users|home)/[A-Za-z][A-Za-z0-9._-]+'
search "Email address" -P '[A-Za-z0-9._%+-]+@(?!example\.|users\.noreply\.|noreply\.)[A-Za-z0-9-]+\.(com|net|org|io|dev|ca|kr|edu)\b'
words=$(mktemp)
trap 'rm -f "$words"' EXIT
{ cat "$HOME/.config/oh-my-tuios/private-words" 2>/dev/null || true; printf '%s\n' "${PRIVATE_WORDS:-}"; } | grep -v '^ *$' > "$words" || true
[ ! -s "$words" ] || search "Private word" -i -F -f "$words"
exit "$failed"
