#!/usr/bin/env bash
# Fail when a name from before the rename to Orc Notes (ornotes, ORNOTES_,
# OR Notes, com.exaby73, or-notes) appears in a tracked file, except where
# scripts/check-names.allow says why it may (rename track FR-012). `task
# check` runs it.
#
#   scripts/check-names.sh [repository root]
#
# Each allowlist line is `<path glob> # <reason>`, allowing the whole file,
# or `<path glob> :: <regex> # <reason>`, allowing only its lines that match
# the extended regex. Every line needs its reason. Globs follow Git's
# pathspecs for whole files and bash's `[[ == ]]` for line rules, where `*`
# also matches `/`.
set -euo pipefail

root=${1:-$(git rev-parse --show-toplevel)}
cd "$root"
allow_file=scripts/check-names.allow
pattern='ornotes|ORNOTES|OR Notes|com\.exaby73|(^|[^A-Za-z0-9_-])or-notes'

fail() {
  echo "check-names: $*" >&2
  exit 2
}

[ -f "$allow_file" ] || fail "$allow_file doesn't exist"

whole=()
line_globs=()
line_regexes=()
number=0
while IFS= read -r raw || [ -n "$raw" ]; do
  number=$((number + 1))
  case "$raw" in
    '' | '#'*) continue ;;
  esac
  [[ "$raw" == *' # '* ]] || fail "$allow_file:$number has no reason: end it with ' # <why this file or line may keep an old name>'"
  rule=${raw%% # *}
  if [[ "$rule" == *' :: '* ]]; then
    line_globs+=("${rule%% :: *}")
    line_regexes+=("${rule#* :: }")
  else
    whole+=("$rule")
  fi
done <"$allow_file"

pathspecs=(.)
for glob in "${whole[@]}"; do
  pathspecs+=(":(exclude,glob)$glob")
done

found=0
while IFS= read -r hit; do
  path=${hit%%:*}
  text=${hit#*:}
  text=${text#*:}
  allowed=no
  for i in "${!line_globs[@]}"; do
    # shellcheck disable=SC2053 # the glob is a pattern on purpose
    if [[ "$path" == ${line_globs[$i]} ]] && [[ "$text" =~ ${line_regexes[$i]} ]]; then
      allowed=yes
      break
    fi
  done
  if [ "$allowed" = no ]; then
    echo "$hit"
    found=$((found + 1))
  fi
done < <(git grep -nIE "$pattern" -- "${pathspecs[@]}" || true)

if [ "$found" -gt 0 ]; then
  echo "check-names: $found line(s) above use a name from before the rename to Orc Notes; rename them, or add a line with its reason to $allow_file" >&2
  exit 1
fi
