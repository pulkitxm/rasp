#!/usr/bin/env bash
set -euo pipefail

archive="${1:?usage: scripts/check-recipes.sh <rasp-x86_64-unknown-linux-musl.tar.xz>}"
root="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/src" "$work/aur" "$work/brew"
tar -xJf "$archive" -C "$work/src"

(
  cd "$work/src"
  pkgdir="$work/aur" bash -euo pipefail -c 'source "$1" && package' recipe "$root/packaging/aur/PKGBUILD"
)
python3 "$root/scripts/check-package-licenses.py" "$work/aur/usr/share/licenses/rasp-bin"

(
  cd "$work/src"
  PREFIX="$work/brew" ruby -r fileutils -e '
    class Formula
      def self.method_missing(name, *given, **) = (@given ||= {})[name] = given
      def self.respond_to_missing?(*) = true
      def self.test(*) = nil
    end
    class Keg
      def initialize(path) = @path = path
      def install(*files)
        FileUtils.mkdir_p(@path)
        FileUtils.cp(files, @path)
      end
    end
    load ARGV.fetch(0)
    given = Rasp.instance_variable_get(:@given)
    abort "check-recipes: the formula has to name its version" unless given[:version] == ["@VERSION@"]
    formula = Rasp.new
    formula.define_singleton_method(:prefix) { Keg.new(ENV.fetch("PREFIX")) }
    formula.define_singleton_method(:bin) { Keg.new(File.join(ENV.fetch("PREFIX"), "bin")) }
    formula.install
  ' "$root/packaging/homebrew/rasp.rb"
)
python3 "$root/scripts/check-package-licenses.py" "$work/brew"
