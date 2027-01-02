#!/usr/bin/env bash
set -euo pipefail

usage="usage: scripts/build-ppa-sources.sh <tag> <out-dir> [revision]"
tag="${1:?$usage}"
out="${2:?$usage}"
revision="${3:-1}"
version="${tag#v}"
root="$(cd "$(dirname "$0")/.." && pwd)"
maintainer="Pulkit <pulkitxm@users.noreply.github.com>"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

"$root/scripts/fetch-binaries.sh" "$tag" "$work/bin"
source="$work/rasp-$version"
for arch in x86_64 aarch64; do
  install -D -m 755 "$work/bin/$arch-unknown-linux-musl/rasp" "$source/bin/$arch/rasp"
done
notices="$work/bin/x86_64-unknown-linux-musl"
if [ ! -f "$notices/THIRD-PARTY-LICENSES.txt" ]; then
  notices="$root"
fi
install -m 644 "$notices/LICENSE" "$notices/THIRD-PARTY-LICENSES.txt" "$source"
tar -C "$work" --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner -cf - "rasp-$version" |
  xz -6 --threads=1 >"$work/rasp_$version.orig.tar.xz"
cp "$work/rasp_$version.orig.tar.xz" "$out/"
python3 "$root/scripts/check-package-licenses.py" --against "$notices" "$out/rasp_$version.orig.tar.xz"

mkdir -p "$source/debian/source"
echo "3.0 (quilt)" >"$source/debian/source/format"
cat >"$source/debian/control" <<CONTROL
Source: rasp
Section: devel
Priority: optional
Maintainer: $maintainer
Build-Depends: debhelper-compat (= 13)
Standards-Version: 4.6.0
Homepage: https://rasp.pulkit.page
Vcs-Browser: https://github.com/pulkitxm/rasp
Rules-Requires-Root: no

Package: rasp
Architecture: amd64 arm64
Depends: \${misc:Depends}
Description: one fast binary that keeps any project clean
 Formatters, linters, search, dead code, spelling and git hooks in one
 binary with one config file, for every language in a repository.
CONTROL
cat >"$source/debian/rules" <<'RULES'
#!/usr/bin/make -f

include /usr/share/dpkg/architecture.mk

%:
	dh $@

override_dh_auto_build:

override_dh_auto_test:

override_dh_strip:

override_dh_dwz:

override_dh_compress:
	dh_compress -XTHIRD-PARTY-LICENSES.txt

override_dh_auto_install:
	install -D -m 0755 bin/$(DEB_HOST_GNU_CPU)/rasp debian/rasp/usr/bin/rasp
	install -D -m 0644 THIRD-PARTY-LICENSES.txt debian/rasp/usr/share/doc/rasp/THIRD-PARTY-LICENSES.txt
RULES
chmod 755 "$source/debian/rules"
{
  echo "Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/"
  echo "Upstream-Name: rasp"
  echo "Source: https://github.com/pulkitxm/rasp"
  echo
  echo "Files: *"
  echo "Copyright: 2026 Pulkit"
  echo "License: MIT"
  sed -e 's/^$/./' -e 's/^/ /' "$notices/LICENSE"
  echo "Comment: The licenses of the software inside rasp are in"
  echo " /usr/share/doc/rasp/THIRD-PARTY-LICENSES.txt."
} >"$source/debian/copyright"

date="$(date -R -u)"
while read -r series number; do
  cat >"$source/debian/changelog" <<CHANGELOG
rasp ($version-$revision~ubuntu$number) $series; urgency=medium

  * rasp $version, https://github.com/pulkitxm/rasp/releases/tag/$tag

 -- $maintainer  $date
CHANGELOG
  (cd "$source" && dpkg-buildpackage --build=source -d -nc -sa -us -uc </dev/null >/dev/null)
  find "$work" -maxdepth 1 -type f \( -name '*.dsc' -o -name '*.debian.tar.xz' -o -name '*_source.changes' -o -name '*_source.buildinfo' \) -exec mv {} "$out/" \;
done <<'SERIES'
jammy 22.04
noble 24.04
resolute 26.04
stonking 26.10
tenacious 27.04
SERIES
ls -l "$out"
