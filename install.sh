#!/bin/sh
{
  set -eu

  repo="pulkitxm/rasp"
  default_dir="$HOME/.rasp/bin"
  dir="${RASP_INSTALL_DIR:-$default_dir}"

  for tool in curl tar; do
    if ! command -v "$tool" >/dev/null 2>&1; then
      printf 'rasp: install %s first\n' "$tool" >&2
      exit 1
    fi
  done
  refused=""
  if curl --retry-connrefused --version >/dev/null 2>&1; then
    refused="--retry-connrefused"
  fi

  fetch() {
    tries=3
    while :; do
      code=0
      curl -fsSL --connect-timeout 20 --speed-limit 1024 --speed-time 30 \
        --retry 3 ${refused:+"$refused"} --retry-max-time 60 "$@" || code=$?
      tries=$((tries - 1))
      case "$code:$tries" in
        18:[1-9] | 35:[1-9] | 52:[1-9] | 56:[1-9] | 92:[1-9]) sleep 1 ;;
        *) return "$code" ;;
      esac
    done
  }

  say() {
    printf '%s\n' "$*"
  }

  fail() {
    printf 'rasp: %s\n' "$*" >&2
    exit 1
  }

  tilde() {
    case "$1" in
      "$HOME") printf '~' ;;
      "$HOME"/*) printf '%s/%s' '~' "${1#"$HOME"/}" ;;
      *) printf '%s' "$1" ;;
    esac
  }

  escape() {
    printf '%s' "$1" | sed 's/[\\"$`]/\\&/g'
  }

  sum_of() {
    if command -v sha256sum >/dev/null 2>&1; then
      sha256sum <"$1" | cut -d' ' -f1
    else
      shasum -a 256 <"$1" | cut -d' ' -f1
    fi
  }

  other_rasp() {
    rest="$PATH:"
    while [ -n "$rest" ]; do
      folder="${rest%%:*}"
      folder="${folder:-.}"
      rest="${rest#*:}"
      found="${folder%/}/rasp"
      if [ -f "$found" ] && [ -x "$found" ]; then
        if [ "$(sum_of "$found")" != "$(sum_of "$dir/rasp")" ]; then
          printf '%s' "$found"
        fi
        return
      fi
    done
  }

  case "$(uname -s)" in
    Darwin) os="apple-darwin" ;;
    Linux) os="unknown-linux-musl" ;;
    *) fail "unsupported OS $(uname -s); use cargo install rasp-cli" ;;
  esac

  case "$(uname -m)" in
    arm64 | aarch64) arch="aarch64" ;;
    x86_64 | amd64) arch="x86_64" ;;
    *) fail "unsupported CPU $(uname -m)" ;;
  esac

  target="$arch-$os"
  asset="rasp-$target.tar.xz"
  tag="${RASP_VERSION:-}"
  if [ -z "$tag" ]; then
    latest="$(fetch -o /dev/null -w '%{url_effective}' "https://github.com/$repo/releases/latest")" ||
      fail "could not find the latest release"
    tag="${latest##*/}"
  fi
  case "$tag" in
    v*) ;;
    *) tag="v$tag" ;;
  esac
  base="https://github.com/$repo/releases/download/$tag"

  tmp="$(mktemp -d 2>/dev/null || TMPDIR=/tmp mktemp -d 2>/dev/null)" ||
    fail "could not create a temporary folder; set TMPDIR to a folder that you can write to"
  new=""
  trap 'rm -rf "$tmp" ${new:+"$new"}' EXIT
  trap 'exit 129' HUP
  trap 'exit 130' INT
  trap 'exit 143' TERM

  say "Downloading rasp ${tag#v} for $target"
  fetch "$base/SHA256SUMS" -o "$tmp/SHA256SUMS" || fail "could not download $base/SHA256SUMS"
  fetch "$base/$asset" -o "$tmp/$asset" || fail "could not download $base/$asset"

  expected="$(grep " \*\{0,1\}$asset\$" "$tmp/SHA256SUMS" | cut -d' ' -f1)"
  actual="$(sum_of "$tmp/$asset")"
  if [ -z "$expected" ]; then
    fail "$base/SHA256SUMS has no checksum for $asset; a proxy or a login page may have answered instead of GitHub"
  fi
  if [ "$expected" != "$actual" ]; then
    fail "checksum mismatch for $asset: the download is $actual, SHA256SUMS says $expected"
  fi

  tar -xJf "$tmp/$asset" -C "$tmp" rasp ||
    fail "could not unpack $asset; if tar found no xz above, install xz (xz-utils on Debian and Ubuntu) and try again"
  mkdir -p "$dir" || fail "could not create $dir, so nothing was installed"
  dir="$(cd "$dir" && pwd)"
  new="$dir/.rasp.$$"
  install -m 755 "$tmp/rasp" "$new" || fail "could not write to $dir, so nothing was installed"
  version="$("$new" --version 2>/dev/null)" || fail "the downloaded rasp does not run in $dir, so nothing was installed"
  mv -f "$new" "$dir/rasp"
  say "Installed ${version} to $(tilde "$dir")/rasp"

  other="$(other_rasp 2>/dev/null)"
  if [ -n "$other" ]; then
    folder="${other%/rasp}"
    about="$("$other" --version </dev/null 2>/dev/null | head -n 1)" 2>/dev/null || about=""
    case "$about" in
      "rasp "*) ;;
      *) about="version unknown" ;;
    esac
    about="$(tilde "$other") ($about)"
    remedy="remove that one, or put $(tilde "$dir") before $(tilde "${folder:-/}") on PATH"
    cargo="${CARGO_HOME:-$HOME/.cargo}"
    case "$folder:$(readlink "$other" 2>/dev/null || :)" in
      *:*/Cellar/rasp/*) remedy="remove that one:  brew uninstall rasp" ;;
      */bin:../lib/node_modules/@pulkitxm/rasp/*)
        remedy="remove that one:  npm uninstall -g --prefix \"$(escape "${folder%/bin}")\" @pulkitxm/rasp"
        ;;
      "$cargo/bin:"*)
        if grep -q '^"rasp-cli ' "$cargo/.crates.toml" 2>/dev/null; then
          remedy="remove that one:  cargo uninstall rasp-cli"
        fi
        ;;
    esac
  fi

  case ":$PATH:" in
    *":$dir:"*)
      if [ -n "$other" ]; then
        say "But rasp still starts $about, which comes first on PATH"
        say "To start the new one, $remedy"
      else
        say "Then try:  rasp init"
      fi
      exit 0
      ;;
  esac

  if [ -z "${RASP_INSTALL_DIR:-}" ] || [ "$dir" = "$(cd "$default_dir" 2>/dev/null && pwd)" ]; then
    shown_dir="\$HOME/.rasp/bin"
    patterns="\$HOME/.rasp/bin
\${HOME}/.rasp/bin
~/.rasp/bin
$default_dir
$dir"
  else
    shown_dir="$(escape "$dir")"
    patterns="$dir"
  fi

  shell_name="$(basename "${SHELL:-sh}")"
  case "$shell_name" in
    fish)
      line="fish_add_path \"$shown_dir\""
      now="fish_add_path \"$shown_dir\""
      ;;
    *)
      line="export PATH=\"$shown_dir:\$PATH\""
      now="$line"
      ;;
  esac

  bash_login_file() {
    for name in .bash_profile .bash_login .profile; do
      if [ -e "$HOME/$name" ]; then
        printf '%s' "$HOME/$name"
        return
      fi
    done
    printf '%s' "$HOME/.bash_profile"
  }

  case "$shell_name" in
    zsh) set -- "${ZDOTDIR:-$HOME}/.zshrc" ;;
    bash)
      set -- "$HOME/.bashrc"
      if [ "$os" = "apple-darwin" ]; then
        set -- "$@" "$(bash_login_file)"
      fi
      ;;
    fish) set -- "${XDG_CONFIG_HOME:-$HOME/.config}/fish/conf.d/rasp.fish" ;;
    *) set -- "$HOME/.profile" ;;
  esac

  mentions_dir() {
    [ -f "$1" ] || return 1
    printf '%s\n' "$patterns" | while IFS= read -r pattern; do
      if [ -n "$pattern" ] && grep -Fq -- "$pattern" "$1"; then
        echo found
        break
      fi
    done | grep -q found
  }

  writable() {
    if [ -e "$1" ]; then
      [ -f "$1" ] && [ -w "$1" ]
    else
      parent="$(dirname "$1")"
      while [ ! -e "$parent" ]; do
        parent="$(dirname "$parent")"
      done
      [ -d "$parent" ] && [ -w "$parent" ]
    fi
  }

  add_line() {
    mkdir -p "$(dirname "$1")"
    if [ -s "$1" ] && [ "$(tail -c 1 "$1")" != "" ]; then
      printf '\n' >>"$1"
    fi
    printf '%s\n' "$line" >>"$1"
  }

  case "$(printf '%s' "${RASP_NO_MODIFY_PATH:-}" | tr -d '[:space:]' | tr '[:upper:]' '[:lower:]')" in
    "" | 0 | false | no | off) ;;
    *)
      say "$(tilde "$dir") is not on PATH; RASP_NO_MODIFY_PATH=$RASP_NO_MODIFY_PATH, so no startup file was changed"
      if [ -n "$other" ]; then
        say "For now, rasp still starts $about"
      fi
      say "To use rasp, add it to PATH:  $now"
      exit 0
      ;;
  esac

  pending=""
  for file; do
    if mentions_dir "$file"; then
      say "$(tilde "$dir") is already on PATH in $(tilde "$file")"
    elif writable "$file"; then
      add_line "$file"
      say "Added $(tilde "$dir") to PATH in $(tilde "$file")"
    else
      say "Could not write $(tilde "$file"); add this line to it yourself:  $line"
      pending=1
    fi
  done

  if [ -n "$other" ]; then
    say "For now, rasp still starts $about"
    say "If a new terminal starts it too, $remedy"
  fi
  if [ -n "$pending" ]; then
    say "To use rasp now, run:  $now"
  else
    say "To use rasp in this terminal, run:  $now"
  fi
  say "Then try:  rasp init"
}
