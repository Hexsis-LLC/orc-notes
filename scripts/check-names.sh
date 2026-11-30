#!/usr/bin/env bash
# Fail when a name from before the rename to Orc Notes appears in a tracked
# file, text or binary, except where scripts/check-names.allow says why it
# may (rename track FR-012). `task check` runs it. The old names are
# com.exaby73 and "or" then "notes" in any case, joined by nothing, a space,
# `_`, or `-`, where "or" isn't the end of a longer word: ornotes, ORNOTES_,
# OR Notes, or-notes, or_notes, and so on.
#
#   scripts/check-names.sh [repository root]
#
# Each allowlist line is `<path glob> # <reason>`, allowing the whole file,
# or `<path glob> :: <regex> # <reason>`, allowing in that file only the
# text the extended regex matches: the rest of the line is checked again,
# so the regex must cover the old name it allows. A binary file can only be
# allowed whole. The allowlist itself isn't checked. Every line needs its
# reason. Globs follow Git's pathspecs for whole files and bash's `[[ == ]]`
# for line rules, where `*` also matches `/`.
set -euo pipefail

root=${1:-$(git rev-parse --show-toplevel)}
cd "$root"
allow_file=scripts/check-names.allow
# Matched with case ignored.
pattern='(^|[^a-z0-9])or[ _-]?notes|com\.exaby73'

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

# The allowlist names what it allows.
pathspecs=(. ":(exclude)$allow_file")
for glob in "${whole[@]}"; do
  pathspecs+=(":(exclude,glob)$glob")
done

# Whether $1 holds an old name.
has_old_name() {
  local text=$1 status
  shopt -s nocasematch
  [[ "$text" =~ $pattern ]] && status=0 || status=1
  shopt -u nocasematch
  return "$status"
}

# The tracked binary files the check covers: every file but those Git
# reads as text.
binary_files() {
  comm -23 \
    <(git -c core.quotePath=false ls-files -- "${pathspecs[@]}" | LC_ALL=C sort) \
    <(git -c core.quotePath=false grep -Il '' -- "${pathspecs[@]}" | LC_ALL=C sort)
}

found=0

# Git's regex matching stops at a NUL byte, so a binary file's printable
# runs are searched instead.
while IFS= read -r path; do
  [ -f "$path" ] || continue
  if LC_ALL=C tr -c '[:print:]' '\n' <"$path" | LC_ALL=C grep -qiE "$pattern"; then
    echo "$path: a binary file with an old name; allow it whole if it must keep it"
    found=$((found + 1))
  fi
done < <(binary_files)

while IFS= read -r hit; do
  path=${hit%%:*}
  text=${hit#*:}
  rest=${text#*:}
  for i in "${!line_globs[@]}"; do
    # shellcheck disable=SC2053 # the glob is a pattern on purpose
    [[ "$path" == ${line_globs[$i]} ]] || continue
    # Remove each match, so only the text the rule explains is allowed.
    while [[ "$rest" =~ ${line_regexes[$i]} ]] && [ -n "${BASH_REMATCH[0]}" ]; do
      rest=${rest/"${BASH_REMATCH[0]}"/ }
    done
  done
  if has_old_name "$rest"; then
    echo "$hit"
    found=$((found + 1))
  fi
done < <(git grep -nIiE "$pattern" -- "${pathspecs[@]}" || true)

if [ "$found" -gt 0 ]; then
  echo "check-names: $found line(s) above use a name from before the rename to Orc Notes; rename them, or add a line with its reason to $allow_file" >&2
  exit 1
fi
