#!/usr/bin/env bash
# Install the Linux build's .deb and .rpm in clean containers of every
# supported distribution and check them (docs/operations/release.md,
# docs/adr/0020-deb-and-rpm-packages.md, release-deb-rpm FR-010).
#
#   scripts/release/try-linux-packages.sh <release out dir>
#
# scripts/release/build-linux.sh runs it on every build, a release or a dry
# run, before it writes the build record; it can also be run alone on a
# build's folder. For each image it runs scripts/release/linux-package-check.sh
# in a new container (`docker run --rm`), as root inside the container, with
# only a temporary folder mounted, read-only: the package, the tarball's
# desktop file, and the same package one release higher, which
# `release-tools` makes from the tarball. Each check installs the package with
# its own package manager, checks its libraries, desktop file, CLI, and update
# advice, installs the newer copy over it, and removes it, keeping the data
# folder.
#
# Nothing is installed on this machine, and no app window opens. It needs
# Docker, usable without sudo, and the network for the images and their
# distributions' packages. TRY_LINUX_IMAGES, a space-separated list of
# <image>=<family>, replaces the images it checks; build-linux.sh allows it
# only in a dry run, so a release is always checked on every system.
set -euo pipefail
export LC_ALL=C

: "${TRY_LINUX_IMAGES:=debian:12=debian debian:13=debian ubuntu:22.04=debian ubuntu:24.04=debian fedora:41=fedora fedora:latest=fedora almalinux:10=almalinux}"

fail() {
  echo "try-linux-packages: $*" >&2
  exit 1
}

usage="usage: try-linux-packages.sh <release out dir>"
[ $# -eq 1 ] || fail "$usage"
out=$1
[ -d "$out" ] || fail "$out isn't a folder; $usage"

cd "$(git rev-parse --show-toplevel)"
root=$(pwd)
check="$root/scripts/release/linux-package-check.sh"

command -v docker >/dev/null \
  || fail "\`docker\` isn't on PATH; the Linux build checks its packages in containers (docs/development/setup.md); ask the owner to run \`sudo pacman -S --needed docker\`, then \`sudo systemctl enable --now docker.service\`"
docker info >/dev/null 2>&1 \
  || fail "Docker's daemon can't be reached as $(id -un) without sudo; ask the owner to run \`sudo systemctl enable --now docker.service\` and \`sudo usermod -aG docker $(id -un)\`, then log in again"

version=$(cargo run --quiet --locked -p release-tools -- version)
deb=orc-notes_amd64.deb
rpm=orc-notes.x86_64.rpm
tarball="Orc.Notes_${version}_linux_x86_64.tar.gz"
for name in "$deb" "$rpm" "$tarball"; do
  [ -f "$out/$name" ] || fail "$out/$name is missing; build it with \`scripts/release/build-linux.sh\`"
done

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mount="$work/try"
mkdir -p "$mount/upgrade" "$work/stage"
cp "$out/$deb" "$out/$rpm" "$check" "$mount/"
tar -xzf "$out/$tarball" -C "$work/stage"
stage="$work/stage/orc-notes-$version"
cp "$stage/com.hexsis.orcnotes.desktop" "$mount/"
# The same files one release higher, which the advice's install command must
# install over the release's package.
cargo run --quiet --locked -p release-tools -- deb --stage "$stage" \
  --control packaging/deb/control.in --shlibs packaging/deb/shlibs \
  --mtime 0 --release 2 --out "$mount/upgrade/$deb"
cargo run --quiet --locked -p release-tools -- rpm --stage "$stage" \
  --mtime 0 --release 2 --out "$mount/upgrade/$rpm"
chmod -R a+rX "$mount"

results=()
failed=()
for pair in $TRY_LINUX_IMAGES; do
  image=${pair%%=*}
  family=${pair#*=}
  echo "== $image ($family)"
  docker pull --quiet "$image" >/dev/null \
    || fail "can't pull $image; check the network, then run this again"
  digest=$(docker image inspect --format '{{index .RepoDigests 0}}' "$image")
  log="$work/$(tr '/:' '__' <<<"$image").log"
  status=0
  docker run --rm --network bridge -v "$mount:/try:ro" "$image" \
    bash /try/linux-package-check.sh "$family" "$version" 2>&1 | tee "$log" || status=$?
  if [ "$status" -eq 0 ] && ! grep -q '^FAIL ' "$log"; then
    results+=("PASS $image $digest")
  else
    step=$(sed -n 's/^FAIL //p' "$log" | head -1)
    results+=("FAIL $image $digest: ${step:-the container exited $status}")
    failed+=("$image")
  fi
done

echo "== Results for orc-notes $version"
printf '%s\n' "${results[@]}"
[ ${#failed[@]} -eq 0 ] \
  || fail "the packages failed in ${failed[*]}; the lines above name each step, and the build wrote nothing to publish"
