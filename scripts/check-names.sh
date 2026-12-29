#!/usr/bin/env bash
# Fail when a name from before the rename to Orc Notes appears in a file, text
# or binary, or in a file's path, except where scripts/check-names.allow says
# why it may (rename track FR-012). It reads every file Git tracks, and every
# new one Git doesn't ignore, so a file needs no `git add` first (#58). `task
# check` runs it. The old names are com.exaby73 and "or" then "notes" in any
# case, joined by nothing, a space, `_`, or `-`, where "or" isn't the end of
# a longer word (ornotes, ORNOTES_, OR Notes, or-notes, or_notes), or where it
# starts a camelCase word (fromOrNotes), or split across a line break, as
# wrapped markup or a wrapped comment leaves it.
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
# What may join "or" and "notes": nothing, a space, `_`, `-`, or a
# non-breaking space, as the character, as an HTML entity (`&nbsp;`,
# `&#160;`, `&#xa0;`), or as a JavaScript or Rust escape (`\u00a0`,
# `\u{a0}`).
nbsp=$'\xc2\xa0'
joiner="([ _-]|&nbsp;|$nbsp|&#160;|&#x[aA]0;|\\\\u00[aA]0|\\\\u\\{[aA]0\\})?"
# Matched with case ignored.
pattern="(^|[^a-z0-9])or${joiner}notes|com\\.exaby73"
# Matched with case: a camelCase name, such as fromOrNotes, where a word
# ends just before "Or", which the pattern above lets pass for "major notes".
camel="[a-z0-9](Or|OR)${joiner}(Notes|NOTES)"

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

# What each step below lists, in files rather than pipes, so a step that fails
# stops the script. A list of paths ends each with a NUL byte, so a path is
# read as it is, whatever characters it holds.
lists=$(mktemp -d)
trap 'rm -rf "$lists"' EXIT

# Appends to the file $1 what `git grep` with the rest of $@ finds in the
# files the check covers. `--untracked` leaves out a tracked file that an
# ignore rule matches, so the tracked ones are searched by themselves too, and
# a hit may come twice. Git can't recurse into submodules with it, so a
# `submodule.recurse` setting is overruled.
search() {
  local list=$1 files status
  shift
  for files in --no-untracked --untracked; do
    status=0
    git -c core.quotePath=false grep --no-color --no-recurse-submodules "$files" "$@" \
      -- "${pathspecs[@]}" >>"$list" || status=$?
    # 1 is no match.
    [ "$status" -le 1 ] || fail "git grep failed (status $status), so not every file was read"
  done
}

# The paths of the files the check covers: those Git tracks, and those it
# doesn't track yet and doesn't ignore.
git ls-files -z --cached --others --exclude-standard -- "${pathspecs[@]}" >"$lists/covered" ||
  fail "git ls-files failed, so the files to read aren't known"
# The ones that Git reads as text.
search "$lists/text" -zIl ''

# Whether $1 holds an old name.
has_old_name() {
  local text=$1 status
  [[ "$text" =~ $camel ]] && return 0
  shopt -s nocasematch
  [[ "$text" =~ $pattern ]] && status=0 || status=1
  shopt -u nocasematch
  return "$status"
}

# Each place an old name is split across a line break, as wrapped markup or
# a wrapped comment leaves it, as `path:line:` and the two lines joined. Perl
# gets the paths on standard input and opens each for reading as it is: on the
# command line, one such as `-i`, `>x`, or `x|` is a switch, a mode, or a
# command.
split_names() {
  perl -e '
    # Spaces, including non-breaking ones, that may end the first line, and
    # the comment or quote prefixes, nested or not, that may start the next.
    my $space = qr/(?:[ \t]|&nbsp;|\xc2\xa0|&#160;|&#x[aA]0;)/;
    my $prefix = qr/(?:(?:\/\/[\/!]?|#|\*|<!--|--|>)[ \t]*)/;
    my @files = do { local $/ = "\0"; <STDIN> };
    my %seen;
    for my $file (@files) {
      $file =~ s/\0\z//;
      next if $seen{$file}++;
      open(my $in, "<", $file) or die "$file: $!\n";
      $_ = do { local $/; <$in> };
      while (/(?:^|[^a-z0-9])(or)$space*\r?\n[ \t]*$prefix*notes/gi) {
        my $at = $-[1];
        my $line = 1 + (substr($_, 0, $at) =~ tr/\n//);
        my $start = rindex($_, "\n", $at) + 1;
        my $break = index($_, "\n", $at);
        my $end = index($_, "\n", $break + 1);
        $end = length($_) if $end < 0;
        my $first = substr($_, $start, $break - $start);
        my $second = substr($_, $break + 1, $end - $break - 1);
        $first =~ s/^\s+//;
        $first =~ s/(?:\r|$space)+$//i;
        $second =~ s/^[ \t]*$prefix*//;
        print "$file:$line:$first $second\n";
      }
    }
  ' <"$lists/text"
}

# The binary files the check covers: every file but those Git reads as text.
binary_files() {
  perl -0 -e '
    my %text = map { $_ => 1 } do { open(my $in, "<", $ARGV[0]) or die "$!\n"; <$in> };
    open(my $in, "<", $ARGV[1]) or die "$!\n";
    print sort grep { !$text{$_} } <$in>;
  ' "$lists/text" "$lists/covered"
}

binary_files >"$lists/binary" || fail "the binary files couldn't be listed"
split_names >"$lists/hits" || fail "a file couldn't be read"
search "$lists/hits" -nIiE "$pattern"
search "$lists/hits" -nIE "$camel"
LC_ALL=C sort -u "$lists/hits" >"$lists/sorted"

found=0

# Git's regex matching stops at a NUL byte, so a binary file's printable
# runs are searched instead.
while IFS= read -r -d '' path; do
  [ -f "$path" ] || continue
  strings=$(LC_ALL=C tr -c '[:print:]' '\n' <"$path")
  if LC_ALL=C grep -qiE "$pattern" <<<"$strings" || LC_ALL=C grep -qE "$camel" <<<"$strings"; then
    echo "$path: a binary file with an old name; allow it whole if it must keep it"
    found=$((found + 1))
  fi
done <"$lists/binary"

# A file whose path holds an old name; a whole-file rule allows it.
while IFS= read -r -d '' path; do
  if has_old_name "$path"; then
    echo "$path: a file path with an old name"
    found=$((found + 1))
  fi
done <"$lists/covered"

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
done <"$lists/sorted"

if [ "$found" -gt 0 ]; then
  echo "check-names: $found line(s) above use a name from before the rename to Orc Notes; rename them, or add a line with its reason to $allow_file" >&2
  exit 1
fi
