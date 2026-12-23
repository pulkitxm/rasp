#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
notices="$root/THIRD-PARTY-NOTICES.txt"
version="$(awk -F'"' '/^version = / { print $2; exit }' "$root/Cargo.toml")"
tag="v$version"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
checked=0

quietly() {
  if ! "$@" >"$work/step.log" 2>&1; then
    cat "$work/step.log" >&2
    echo "$* failed" >&2
    exit 1
  fi
}

holds() {
  local name="$1"
  shift
  if ! "$@" 2>/dev/null | cmp -s - "$notices"; then
    echo "$name does not contain THIRD-PARTY-NOTICES.txt as it is in the repository" >&2
    exit 1
  fi
  checked=$((checked + 1))
  echo "ok $name"
}

from_tar() {
  bsdtar -xOf "$1" "*THIRD-PARTY-NOTICES.txt"
}

from_deb() {
  dpkg-deb --fsys-tarfile "$1" | bsdtar -xOf - "*THIRD-PARTY-NOTICES.txt"
}

from_ppa() {
  dpkg-deb --fsys-tarfile "$1" | bsdtar -xOf - "*THIRD-PARTY-NOTICES.txt.gz" | gunzip
}

release="$work/release"
stage="$work/stage"
mkdir -p "$release" "$stage" "$work/stubs"
printf '#!/bin/sh\necho "rasp %s"\n' "$version" >"$stage/rasp"
chmod 755 "$stage/rasp"
cp "$stage/rasp" "$stage/rasp.exe"
cp "$root/LICENSE" "$notices" "$stage/"
for target in aarch64-apple-darwin x86_64-apple-darwin aarch64-unknown-linux-musl x86_64-unknown-linux-musl; do
  tar -C "$stage" -cJf "$release/rasp-$target.tar.xz" rasp LICENSE THIRD-PARTY-NOTICES.txt
done
(cd "$stage" && zip -q "$release/rasp-x86_64-pc-windows-msvc.zip" rasp.exe LICENSE THIRD-PARTY-NOTICES.txt)
(cd "$release" && sha256sum ./rasp-* | sed 's# \./# #' >SHA256SUMS)

cat >"$work/stubs/gh" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
if [ "$1 $2" = "release view" ]; then
  echo 2026-01-01
  exit 0
fi
while [ "$1" != "--dir" ]; do shift; done
cp "$RELEASE"/* "$2/"
STUB
cat >"$work/stubs/npm" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
exec "$REAL_NPM" pack --silent --pack-destination "$NPM_OUT" "${@: -1}"
STUB
cat >"$work/stubs/snapcraft" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
tar -C "$(awk '$1 == "source:" { print $2 }' snap/snapcraft.yaml)" -cf "${@: -1}" .
STUB
chmod 755 "$work"/stubs/*
REAL_NPM="$(command -v npm)"
export REAL_NPM RELEASE="$release" NPM_OUT="$work/npm"
export PATH="$work/stubs:$PATH"
mkdir -p "$NPM_OUT"

"$root/scripts/package.sh" "$tag" "$work/packages" >/dev/null
holds "the release" cat "$work/packages/THIRD-PARTY-NOTICES.txt"
for arch in x86_64 aarch64; do
  holds "rasp-$arch.deb" from_deb "$work/packages/rasp-$arch.deb"
  for format in rpm apk pkg.tar.zst; do
    holds "rasp-$arch.$format" from_tar "$work/packages/rasp-$arch.$format"
  done
done

export GNUPGHOME="$work/gnupg"
install -d -m 700 "$GNUPGHOME"
gpg --batch --quiet --passphrase '' --quick-generate-key rasp-test rsa2048 sign 1d 2>/dev/null
gpg --batch --armor --export-secret-keys >"$work/gpg.key"
openssl genrsa -traditional -out "$work/apk.key" 2048 2>/dev/null
RASP_GPG_KEY_FILE="$work/gpg.key" RASP_APK_KEY_FILE="$work/apk.key" \
  "$root/scripts/sign-packages.sh" "$tag" "$work/signed" >/dev/null
for package in "$work"/signed/*.deb; do
  holds "signed $(basename "$package")" from_deb "$package"
done
for package in "$work"/signed/*.rpm "$work"/signed/*.apk; do
  holds "signed $(basename "$package")" from_tar "$package"
done

"$root/scripts/fetch-binaries.sh" "$tag" "$work/bin"

python3 "$root/scripts/build-wheels.py" "$tag" "$work/bin" "$work/wheels" >/dev/null
for wheel in "$work"/wheels/*.whl; do
  holds "$(basename "$wheel")" from_tar "$wheel"
done

"$root/scripts/publish-npm.sh" "$version" --dry-run >/dev/null
for package in "$NPM_OUT"/pulkitxm-rasp-*-*-*.tgz; do
  holds "$(basename "$package")" from_tar "$package"
done

"$root/scripts/build-snap.sh" "$tag" "$work/bin/x86_64-unknown-linux-musl/rasp" amd64 "$work/snaps" >/dev/null
holds "the snap" from_tar "$work/snaps/rasp_${version}_amd64.snap"

mkdir -p "$work/aur"
tar -xf "$release/rasp-x86_64-unknown-linux-musl.tar.xz" -C "$work/aur"
(
  cd "$work/aur"
  pkgdir="$work/aur-package"
  source "$work/packages/rasp-bin.PKGBUILD"
  package
)
holds "the AUR package" cat "$work/aur-package/usr/share/licenses/rasp-bin/THIRD-PARTY-NOTICES.txt"

quietly "$root/scripts/build-ppa-sources.sh" "$tag" "$work/ppa"
mkdir -p "$work/ppa-build"
quietly dpkg-source -x "$(find "$work/ppa" -name '*.dsc' | sort | head -n 1)" "$work/ppa-build/rasp"
quietly env -C "$work/ppa-build/rasp" dpkg-buildpackage -b -us -uc
holds "the PPA package" from_ppa "$(find "$work/ppa-build" -name 'rasp_*.deb')"

"$root/scripts/stage-image.sh" "$work/bin" "$work/context"
if docker info >/dev/null 2>&1; then
  image="$(docker build --quiet --platform linux/amd64 "$work/context")"
  container="$(docker create "$image")"
  docker cp "$container:/usr/share/licenses/rasp/THIRD-PARTY-NOTICES.txt" "$work/image-notices.txt" >/dev/null
  docker rm "$container" >/dev/null
  holds "the container image" cat "$work/image-notices.txt"
else
  echo "the container image was not checked because Docker does not run" >&2
  [ -z "${CI:-}" ] || exit 1
fi

grep -qF 'prefix.install "THIRD-PARTY-NOTICES.txt"' "$work/packages/rasp.rb" || {
  echo "the Homebrew formula does not install THIRD-PARTY-NOTICES.txt" >&2
  exit 1
}
(cd "$root" && cargo package --package rasp-cli --list --allow-dirty 2>/dev/null) | grep -qx THIRD-PARTY-NOTICES.txt || {
  echo "the crate does not contain THIRD-PARTY-NOTICES.txt" >&2
  exit 1
}
echo "$checked packages contain THIRD-PARTY-NOTICES.txt, and so do the Homebrew formula and the crate"
