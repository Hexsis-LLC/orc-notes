#!/usr/bin/env bash
# Build the Linux release bundle on the owner's Arch machine: the desktop app
# and the orcnotes CLI, checked, as the tarball the AUR package orc-notes-bin
# installs, with its SHA256SUMS-linux-x86_64, the PKGBUILD and .SRCINFO
# rendered for it, and a build record (docs/operations/release.md, ADR 0014).
#
# Needs Linux x86_64 with pacman (Arch Linux), the tools .tool-versions pins
# (scripts/bootstrap.sh), and the system packages the desktop app builds
# against. It installs nothing: a missing tool or package is named with the
# command that installs it.
#
# A real release needs a clean tree, and marks the app's build with
# ORCNOTES_RELEASE_BUILD=1, so the installed app may move the data folder from
# before the rename (ADR 0012). RELEASE_DRY_RUN=1 builds a dry run instead
# (scripts/release/dry-run-linux.sh), which may come from a changed tree, is
# never marked, and which publish-linux.sh refuses.
#
# It reads the network only to install the locked Cargo and pnpm packages,
# signs nothing, and publishes nothing.
set -euo pipefail
# sort and comm compare in one collation.
export LC_ALL=C

: "${RELEASE_OUT:=target/release-bundle-linux}"
: "${RELEASE_DRY_RUN:=}"

# What the package depends on without linking it, so the check of `depends`
# against the binaries' NEEDED libraries leaves these out: xdg-utils opens
# links and folders, and hicolor-icon-theme holds the icon folders.
REVIEWED_EXTRAS=(xdg-utils hicolor-icon-theme)

fail() {
  echo "build-linux: $*" >&2
  exit 1
}

cd "$(git rev-parse --show-toplevel)"
root=$(pwd)

# The output folder is deleted and rebuilt, so it must be a folder under
# target/, never a path that could hold anything else.
case "$RELEASE_OUT" in
  target/?*) ;;
  *) fail "RELEASE_OUT is \"$RELEASE_OUT\"; it must be a folder under target/, such as target/release-bundle-linux, because the build deletes it first" ;;
esac
case "$RELEASE_OUT" in
  *..*) fail "RELEASE_OUT is \"$RELEASE_OUT\"; it must not contain .." ;;
esac

# Only 1 asks for a dry run and only empty for a release: any other value
# would otherwise give a marked build.
case "$RELEASE_DRY_RUN" in
  "") dry_run=false ;;
  1) dry_run=true ;;
  *) fail "RELEASE_DRY_RUN is \"$RELEASE_DRY_RUN\"; set it to 1 for a dry run, or unset it (\`unset RELEASE_DRY_RUN\`) for a release" ;;
esac
if ! $dry_run; then
  [ -z "$(git status --porcelain)" ] \
    || fail "the working tree has uncommitted changes; a release is built only from a commit (\`git status\` lists them), or set RELEASE_DRY_RUN=1 for a dry run"
fi

# --- Preflight: refuse before building anything that couldn't ship. ---

[ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ] \
  || fail "the Linux release builds only on Linux x86_64, not $(uname -s) $(uname -m)"
command -v pacman >/dev/null \
  || fail "\`pacman\` isn't on PATH; the Linux release builds on Arch Linux, which checks the package's dependencies with it"
for cmd in cargo pnpm; do
  command -v "$cmd" >/dev/null || fail "\`$cmd\` isn't on PATH; run scripts/bootstrap.sh"
done
# Each command the build runs, and the Arch package that has it.
missing=()
for pair in readelf:binutils ldconfig:glibc sha256sum:coreutils tar:tar desktop-file-validate:desktop-file-utils pkg-config:pkgconf; do
  command -v "${pair%%:*}" >/dev/null || missing+=("${pair#*:}")
done
[ ${#missing[@]} -eq 0 ] \
  || fail "the build needs ${missing[*]}; ask the owner to run \`sudo pacman -S --needed ${missing[*]}\`, then run this again"
# The system libraries Tauri builds the app against.
missing=()
for pair in webkit2gtk-4.1:webkit2gtk-4.1 gtk+-3.0:gtk3 libsoup-3.0:libsoup3; do
  pkg-config --exists "${pair%%:*}" || missing+=("${pair#*:}")
done
[ ${#missing[@]} -eq 0 ] \
  || fail "the desktop app builds against ${missing[*]}; ask the owner to run \`sudo pacman -S --needed ${missing[*]}\`, then run this again"

pkgbuild_template=packaging/aur/PKGBUILD.in
srcinfo_template=packaging/aur/SRCINFO.in
desktop_file=packaging/linux/com.hexsis.orcnotes.desktop
icons=apps/desktop/src-tauri/icons
for file in "$pkgbuild_template" "$srcinfo_template" "$desktop_file" LICENSE \
  "$icons/32x32.png" "$icons/128x128.png" "$icons/128x128@2x.png" "$icons/icon.png"; do
  [ -f "$file" ] || fail "$file doesn't exist; the package needs it"
done
desktop-file-validate "$desktop_file" >/dev/null \
  || fail "desktop-file-validate refuses $desktop_file; \`desktop-file-validate $desktop_file\` says why"

version=$(cargo run --quiet --locked -p release-tools -- version)
echo "Building Orc Notes $version for Linux x86_64"

rm -rf "$RELEASE_OUT"
mkdir -p "$RELEASE_OUT"
out=$(cd "$RELEASE_OUT" && pwd)

# --- The CLI and the app. ---

cargo build --release --locked -p orcnotes --bin orcnotes
(cd apps/desktop && pnpm install --frozen-lockfile)
# Marks a real release's build: only a marked build, running as the
# installed /usr/bin/orc-notes, may move the data folder from before the
# rename (apps/desktop/src-tauri/src/state.rs). The mark comes from this
# script alone, and never for a dry run, whose app can then never move real
# data, even if it's installed.
if $dry_run; then
  unset ORCNOTES_RELEASE_BUILD
else
  export ORCNOTES_RELEASE_BUILD=1
fi
(cd apps/desktop && pnpm tauri build --ci --no-bundle)

app=target/release/orcnotes-desktop
cli=target/release/orcnotes
[ -x "$app" ] || fail "the build made no $app"
[ -x "$cli" ] || fail "the build made no $cli"

# --- Check what was built before anything is written to publish. ---

reported=$("$cli" --version)
[ "$reported" = "orcnotes $version" ] \
  || fail "the CLI reports \"$reported\", not \"orcnotes $version\""
for binary in "$app" "$cli"; do
  header=$(readelf -h "$binary")
  grep -q 'Class:[[:space:]]*ELF64' <<<"$header" && grep -q 'Machine:[[:space:]]*Advanced Micro Devices X86-64' <<<"$header" \
    || fail "$binary isn't an x86-64 ELF binary"
done

# The package's depends, from its template: the reviewed extras, plus the
# packages that own every library the binaries link, no more and no fewer.
declared=$(sed -n '/^depends=(/,/^)/p' "$pkgbuild_template" | sed -n "s/^[[:space:]]*'\([^']*\)'.*/\1/p" | sort -u)
expected_extras=$(printf '%s\n' "${REVIEWED_EXTRAS[@]}" | sort -u)
owners=$(
  for binary in "$app" "$cli"; do
    readelf -d "$binary" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p'
  done | sort -u | while read -r soname; do
    path=$(ldconfig -p | awk -v so="$soname" '$1 == so && /x86-64/ { print $NF; exit }')
    [ -n "$path" ] || fail "no x86-64 library $soname is installed, which the build links"
    pacman -Qoq "$path" || fail "no package owns $path, which the build links"
  done | sort -u
)
wanted=$(printf '%s\n%s\n' "$owners" "$expected_extras" | sort -u)
missing_depends=$(comm -13 <(printf '%s\n' "$declared") <(printf '%s\n' "$wanted") | paste -sd ' ')
extra_depends=$(comm -23 <(printf '%s\n' "$declared") <(printf '%s\n' "$wanted") | paste -sd ' ')
[ -z "$missing_depends" ] \
  || fail "$pkgbuild_template's depends lacks $missing_depends, which the binaries link; add it in a reviewed pull request"
[ -z "$extra_depends" ] \
  || fail "$pkgbuild_template's depends lists $extra_depends, which the binaries don't link and isn't a reviewed extra; remove it in a reviewed pull request, or add it to REVIEWED_EXTRAS with its reason"

# --- The tarball. ---

top="orc-notes-$version"
stage="$out/stage/$top"
mkdir -p "$stage/icons"
install -m755 "$app" "$stage/orc-notes"
install -m755 "$cli" "$stage/orcnotes"
install -m644 "$desktop_file" "$stage/com.hexsis.orcnotes.desktop"
install -m644 "$icons/32x32.png" "$stage/icons/32x32.png"
install -m644 "$icons/128x128.png" "$stage/icons/128x128.png"
install -m644 "$icons/128x128@2x.png" "$stage/icons/256x256.png"
install -m644 "$icons/icon.png" "$stage/icons/512x512.png"
install -m644 LICENSE "$stage/LICENSE"

asset="Orc.Notes_${version}_linux_x86_64.tar.gz"
# The same files in the same order, owned by root, at the commit's time, and
# with the same modes whatever the umask: folders and the binaries 0755, the
# other files 0644.
mtime=$(git log -1 --format=%ct)
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime="@$mtime" --mode='u=rwX,go=rX' \
  -czf "$out/$asset" -C "$out/stage" "$top"

listed=$(tar -tzf "$out/$asset" | grep -v '/$' | sort)
expected=$(printf '%s\n' \
  "$top/LICENSE" "$top/com.hexsis.orcnotes.desktop" \
  "$top/icons/128x128.png" "$top/icons/256x256.png" "$top/icons/32x32.png" "$top/icons/512x512.png" \
  "$top/orc-notes" "$top/orcnotes" | sort)
[ "$listed" = "$expected" ] \
  || fail "the tarball holds other files than the package installs: $(comm -3 <(echo "$expected") <(echo "$listed") | tr -s ' \t\n' ' ')"
rm -rf "$out/stage"

sha256=$(sha256sum "$out/$asset" | awk '{ print $1 }')
(cd "$out" && sha256sum "$asset" >SHA256SUMS-linux-x86_64)

# --- The AUR package's files, and the build record. ---

mkdir -p "$out/aur"
cargo run --quiet --locked -p release-tools -- pkgbuild \
  --template "$pkgbuild_template" --sha256 "$sha256" >"$out/aur/PKGBUILD"
cargo run --quiet --locked -p release-tools -- srcinfo \
  --template "$srcinfo_template" --sha256 "$sha256" >"$out/aur/.SRCINFO"

commit=$(git rev-parse HEAD)
clean=true
[ -z "$(git status --porcelain)" ] || clean=false
printf 'platform=linux-x86_64\nversion=%s\ncommit=%s\nclean=%s\ndry_run=%s\n' \
  "$version" "$commit" "$clean" "$dry_run" >"$out/build-info"

echo "Built Orc Notes $version for Linux into ${out#"$root"/}:"
ls -l "$out" "$out/aur"
