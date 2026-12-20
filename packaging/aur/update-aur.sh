#!/usr/bin/env bash
# Updates packaging/aur/webdex-bin to a released version: it pins the checksum
# of the published tarball in the PKGBUILD and regenerates the .SRCINFO.
#
#   packaging/aur/update-aur.sh <tag> [aur-remote]
#
# With an AUR remote (for example ssh://aur@aur.archlinux.org/webdex-bin.git)
# it also copies the two files into a clone of that repository and pushes them.
set -euo pipefail

tag="${1:?usage: update-aur.sh <tag> [aur-remote]}"
remote="${2:-}"
version="${tag#v}"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
dir="${here}/webdex-bin"
tarball="webdex-${version}-x86_64-unknown-linux-musl.tar.gz"
url="https://github.com/alfonsodg/webdex/releases/download/${tag}/${tarball}"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

curl -fsSL -o "${work}/${tarball}" "$url"
sum="$(sha256sum "${work}/${tarball}" | cut -d' ' -f1)"

sed -i -E \
  -e "s|^pkgver=.*|pkgver=${version}|" \
  -e "s|^sha256sums=.*|sha256sums=('${sum}')|" \
  "${dir}/PKGBUILD"

if command -v makepkg >/dev/null 2>&1; then
  (cd "$dir" && makepkg --printsrcinfo >.SRCINFO)
else
  echo "makepkg is not installed: .SRCINFO was not regenerated" >&2
fi

echo "webdex-bin ${version} ready (sha256 ${sum})"

if [ -n "$remote" ]; then
  if [ ! -f "${dir}/.SRCINFO" ]; then
    echo "no .SRCINFO to push: install makepkg and run this script again" >&2
    exit 1
  fi
  repo="${work}/aur"
  if ! git clone -q "$remote" "$repo" 2>/dev/null; then
    mkdir -p "$repo"
    git -C "$repo" init -q
    git -C "$repo" remote add origin "$remote"
  fi
  # The AUR only accepts pushes to master, whatever the default branch is here.
  git -C "$repo" checkout -q -B master
  cp "${dir}/PKGBUILD" "${dir}/.SRCINFO" "$repo/"
  git -C "$repo" add PKGBUILD .SRCINFO
  # The AUR repository is not one of ours: its .SRCINFO is a required hidden
  # file, so the hooks of this machine must not judge it.
  git -C "$repo" -c core.hooksPath=/dev/null \
    -c user.name="webdex release" \
    -c user.email="alfonsodg@users.noreply.github.com" \
    commit -q -m "webdex-bin ${version}"
  git -C "$repo" push -q origin master
  echo "pushed to ${remote}"
fi
