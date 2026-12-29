# shellcheck shell=bash
# Whether version <a> is newer than version <b>, each three numbers such as
# 0.12.0, compared as numbers: 0.12.0 is newer than 0.9.0, and a version is
# never newer than itself. scripts/release/publish-release.sh and update-tap.sh
# source this file, so an older release never replaces a newer one. It isn't
# run by itself.
#
#   if newer_version <a> <b>; then …
newer_version() {
  local a_major a_minor a_patch b_major b_minor b_patch
  IFS=. read -r a_major a_minor a_patch <<<"$1"
  IFS=. read -r b_major b_minor b_patch <<<"$2"
  if [ "$a_major" -ne "$b_major" ]; then
    [ "$a_major" -gt "$b_major" ]
  elif [ "$a_minor" -ne "$b_minor" ]; then
    [ "$a_minor" -gt "$b_minor" ]
  else
    [ "$a_patch" -gt "$b_patch" ]
  fi
}
