#!/usr/bin/env bash
set -euo pipefail

tokei() {
  export CARGO_NET_RETRY=4
  export CARGO_HTTP_TIMEOUT=20
  cargo install tokei --version 15.0.0 --locked
}

rustfmt() {
  export RUST_VERSION=1.100.1
  export RUST_NIGHTLY_VERSION=nightly-2026-09-25
  export RUSTUP_MAX_RETRIES=4
  for version in "$RUST_VERSION" "$RUST_NIGHTLY_VERSION"; do
    rustup toolchain install "$version" --profile minimal --component rustfmt --no-self-update
  done
  echo "RASP_PARITY_RUSTFMT=$(rustup which rustfmt --toolchain "$RUST_VERSION")" >>"$GITHUB_ENV"
  echo "RASP_PARITY_RUSTFMT_NIGHTLY=$(rustup which rustfmt --toolchain "$RUST_NIGHTLY_VERSION")" >>"$GITHUB_ENV"
}

ripgrep() {
  export RG_VERSION=16.0.0
  case "$RUNNER_OS" in
    Linux)
      target=x86_64-unknown-linux-gnu
      ext=tar.gz
      exe=rg
      ;;
    macOS)
      target=aarch64-apple-darwin
      ext=tar.gz
      exe=rg
      ;;
    Windows)
      target=x86_64-pc-windows-msvc
      ext=zip
      exe=rg.exe
      ;;
  esac
  name="ripgrep-$RG_VERSION-$target"
  cd "$RUNNER_TEMP"
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o "ripgrep.$ext" "https://github.com/BurntSushi/ripgrep/releases/download/$RG_VERSION/$name.$ext"
  if [ "$ext" = zip ]; then 7z x -y "ripgrep.$ext" >/dev/null; else tar xzf "ripgrep.$ext"; fi
  echo "RASP_PARITY_RG=$RUNNER_TEMP/$name/$exe" >>"$GITHUB_ENV"
}

ruff() {
  export RUFF_VERSION=0.17.7
  case "$RUNNER_OS" in
    Linux)
      target=x86_64-unknown-linux-gnu
      ext=tar.gz
      exe=ruff
      ;;
    macOS)
      target=aarch64-apple-darwin
      ext=tar.gz
      exe=ruff
      ;;
    Windows)
      target=x86_64-pc-windows-msvc
      ext=zip
      exe=ruff.exe
      ;;
  esac
  name="ruff-$target"
  mkdir -p "$RUNNER_TEMP/ruff"
  cd "$RUNNER_TEMP/ruff"
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o "ruff.$ext" "https://github.com/astral-sh/ruff/releases/download/$RUFF_VERSION/$name.$ext"
  if [ "$ext" = zip ]; then 7z x -y "ruff.$ext" >/dev/null; else tar xzf "ruff.$ext"; fi
  found=$(find "$RUNNER_TEMP/ruff" -name "$exe" -type f | head -n 1)
  echo "RASP_PARITY_RUFF=$found" >>"$GITHUB_ENV"
}

deadcode() {
  export KNIP_VERSION=6.56.2
  export VULTURE_VERSION=2.16
  dir="$RUNNER_TEMP/deadcode"
  mkdir -p "$dir"
  npm install --prefix "$dir" --no-audit --no-fund --fetch-retries 4 --fetch-timeout 180000 "knip@$KNIP_VERSION" typescript@5 @types/node@22 >/dev/null
  python -m venv "$dir/venv"
  case "$RUNNER_OS" in
    Windows)
      bin="$dir/venv/Scripts"
      knip="$dir/node_modules/.bin/knip.cmd"
      exe=.exe
      ;;
    *)
      bin="$dir/venv/bin"
      knip="$dir/node_modules/.bin/knip"
      exe=
      ;;
  esac
  "$bin/python$exe" -m pip install --quiet --retries 4 --timeout 20 "vulture==$VULTURE_VERSION"
  echo "RASP_PARITY_KNIP=$knip" >>"$GITHUB_ENV"
  echo "RASP_PARITY_VULTURE=$bin/vulture$exe" >>"$GITHUB_ENV"
}

prettier() {
  export PRETTIER_VERSION=3.10.3
  export PRETTIER_SVELTE_VERSION=4.2.0
  export PRETTIER_ASTRO_VERSION=1.1.2
  export SVELTE_VERSION=5.61.1
  dir="$RUNNER_TEMP/prettier"
  mkdir -p "$dir"
  npm install --prefix "$dir" --no-audit --no-fund --fetch-retries 4 --fetch-timeout 180000 "prettier@$PRETTIER_VERSION" "prettier-plugin-svelte@$PRETTIER_SVELTE_VERSION" "svelte@$SVELTE_VERSION" "prettier-plugin-astro@$PRETTIER_ASTRO_VERSION" >/dev/null
  case "$RUNNER_OS" in
    Windows) prettier="$dir/node_modules/.bin/prettier.cmd" ;;
    *) prettier="$dir/node_modules/.bin/prettier" ;;
  esac
  {
    echo "RASP_PARITY_PRETTIER=$prettier"
    echo "RASP_PARITY_PRETTIER_SVELTE=$dir/node_modules/prettier-plugin-svelte/plugin.js"
    echo "RASP_PARITY_PRETTIER_ASTRO=$dir/node_modules/prettier-plugin-astro/dist/index.js"
  } >>"$GITHUB_ENV"
}

oxlint() {
  export OXLINT_VERSION=1.98.0
  case "$RUNNER_OS" in
    Linux)
      target=x86_64-unknown-linux-gnu
      ext=tar.gz
      exe=oxlint
      ;;
    macOS)
      target=aarch64-apple-darwin
      ext=tar.gz
      exe=oxlint
      ;;
    Windows)
      target=x86_64-pc-windows-msvc
      ext=zip
      exe=oxlint.exe
      ;;
  esac
  mkdir -p "$RUNNER_TEMP/oxlint"
  cd "$RUNNER_TEMP/oxlint"
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o "oxlint.$ext" "https://github.com/oxc-project/oxc/releases/download/oxlint_v$OXLINT_VERSION/oxlint-$target.$ext"
  if [ "$ext" = zip ]; then 7z x -y "oxlint.$ext" >/dev/null; else tar xzf "oxlint.$ext"; fi
  found=$(find "$RUNNER_TEMP/oxlint" -name "oxlint-$target*" -type f ! -name "*.$ext" | head -n 1)
  cp "$found" "$RUNNER_TEMP/oxlint/$exe"
  chmod +x "$RUNNER_TEMP/oxlint/$exe"
  echo "RASP_PARITY_OXLINT=$RUNNER_TEMP/oxlint/$exe" >>"$GITHUB_ENV"
}

shell_tools() {
  export SHFMT_VERSION=3.15.0
  export SHELLCHECK_VERSION=0.12.0
  case "$RUNNER_OS" in
    Linux)
      shfmt=linux_amd64
      sc=linux.x86_64.tar.gz
      exe=
      ;;
    macOS)
      shfmt=darwin_arm64
      sc=darwin.aarch64.tar.gz
      exe=
      ;;
    Windows)
      shfmt=windows_amd64.exe
      sc=zip
      exe=.exe
      ;;
  esac
  dir="$RUNNER_TEMP/shell-tools"
  mkdir -p "$dir"
  cd "$dir"
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o "shfmt$exe" "https://github.com/mvdan/sh/releases/download/v$SHFMT_VERSION/shfmt_v${SHFMT_VERSION}_$shfmt"
  chmod +x "shfmt$exe"
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o "shellcheck.$sc" "https://github.com/koalaman/shellcheck/releases/download/v$SHELLCHECK_VERSION/shellcheck-v$SHELLCHECK_VERSION.$sc"
  if [ "$sc" = zip ]; then 7z x -y "shellcheck.$sc" >/dev/null; else tar xzf "shellcheck.$sc"; fi
  found=$(find "$dir" -name "shellcheck$exe" -type f | head -n 1)
  echo "RASP_PARITY_SHFMT=$dir/shfmt$exe" >>"$GITHUB_ENV"
  echo "RASP_PARITY_SHELLCHECK=$found" >>"$GITHUB_ENV"
}

hadolint() {
  export HADOLINT_VERSION=2.16.1
  case "$RUNNER_OS" in
    Linux)
      asset=hadolint-linux-x86_64
      exe=
      ;;
    macOS)
      asset=hadolint-macos-arm64
      exe=
      ;;
    Windows)
      asset=hadolint-windows-x86_64.exe
      exe=.exe
      ;;
  esac
  dir="$RUNNER_TEMP/hadolint"
  mkdir -p "$dir"
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o "$dir/hadolint$exe" "https://github.com/hadolint/hadolint/releases/download/v$HADOLINT_VERSION/$asset"
  chmod +x "$dir/hadolint$exe"
  echo "RASP_PARITY_HADOLINT=$dir/hadolint$exe" >>"$GITHUB_ENV"
}

options() {
  export PIP_VERSION=26.3.1
  dir="$RUNNER_TEMP/options"
  python3 -m venv "$dir"
  "$dir/bin/python" -m pip install --quiet --retries 4 --timeout 20 "pip==$PIP_VERSION"
  sudo apt-get -o Acquire::Retries=4 update -qq
  sudo apt-get -o Acquire::Retries=4 install -y -qq --no-install-recommends dnf >/dev/null
  echo "RASP_PARITY_PIP=$dir/bin/pip" >>"$GITHUB_ENV"
  echo "RASP_PARITY_DNF=/usr/bin/dnf" >>"$GITHUB_ENV"
}

typos() {
  export TYPOS_VERSION=1.53.0
  case "$RUNNER_OS" in
    Linux)
      asset=x86_64-unknown-linux-musl.tar.gz
      exe=
      ;;
    macOS)
      asset=aarch64-apple-darwin.tar.gz
      exe=
      ;;
    Windows)
      asset=x86_64-pc-windows-msvc.zip
      exe=.exe
      ;;
  esac
  dir="$RUNNER_TEMP/typos"
  mkdir -p "$dir"
  cd "$dir"
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o "typos-$asset" "https://github.com/crate-ci/typos/releases/download/v$TYPOS_VERSION/typos-v$TYPOS_VERSION-$asset"
  case "$asset" in
    *.zip) 7z x -y "typos-$asset" >/dev/null ;;
    *) tar xzf "typos-$asset" ;;
  esac
  found=$(find "$dir" -name "typos$exe" -type f | head -n 1)
  echo "RASP_PARITY_TYPOS=$found" >>"$GITHUB_ENV"
}

actionlint() {
  export ACTIONLINT_VERSION=1.7.12
  case "$RUNNER_OS" in
    Linux)
      asset=linux_amd64.tar.gz
      exe=
      ;;
    macOS)
      asset=darwin_arm64.tar.gz
      exe=
      ;;
    Windows)
      asset=windows_amd64.zip
      exe=.exe
      ;;
  esac
  dir="$RUNNER_TEMP/actionlint"
  mkdir -p "$dir"
  cd "$dir"
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o "actionlint.$asset" "https://github.com/rhysd/actionlint/releases/download/v$ACTIONLINT_VERSION/actionlint_${ACTIONLINT_VERSION}_$asset"
  case "$asset" in *.zip) 7z x -y "actionlint.$asset" >/dev/null ;; *) tar xzf "actionlint.$asset" ;; esac
  echo "RASP_PARITY_ACTIONLINT=$dir/actionlint$exe" >>"$GITHUB_ENV"
}

sqruff() {
  export SQRUFF_VERSION=0.44.0
  case "$RUNNER_OS" in
    Linux)
      asset=linux-x86_64-musl.tar.gz
      exe=
      ;;
    macOS)
      asset=darwin-aarch64.tar.gz
      exe=
      ;;
    Windows)
      asset=windows-x86_64.zip
      exe=.exe
      ;;
  esac
  dir="$RUNNER_TEMP/sqruff"
  mkdir -p "$dir"
  cd "$dir"
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o "sqruff-$asset" "https://github.com/quarylabs/sqruff/releases/download/v$SQRUFF_VERSION/sqruff-$asset"
  case "$asset" in *.zip) 7z x -y "sqruff-$asset" >/dev/null ;; *) tar xzf "sqruff-$asset" ;; esac
  found=$(find "$dir" -name "sqruff$exe" -type f | head -n 1)
  echo "RASP_PARITY_SQRUFF=$found" >>"$GITHUB_ENV"
}

golang() {
  export GO_VERSION=1.27.5
  case "$RUNNER_OS" in
    Linux)
      asset=linux-amd64.tar.gz
      exe=
      ;;
    macOS)
      asset=darwin-arm64.tar.gz
      exe=
      ;;
    Windows)
      asset=windows-amd64.zip
      exe=.exe
      ;;
  esac
  dir="$RUNNER_TEMP/golang"
  mkdir -p "$dir"
  cd "$dir"
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o "go.$asset" "https://go.dev/dl/go$GO_VERSION.$asset"
  case "$asset" in *.zip) 7z x -y "go.$asset" >/dev/null ;; *) tar xzf "go.$asset" ;; esac
  echo "RASP_PARITY_GO=$dir/go/bin/go$exe" >>"$GITHUB_ENV"
  echo "RASP_PARITY_GOFMT=$dir/go/bin/gofmt$exe" >>"$GITHUB_ENV"
  command -v go >/dev/null || echo "$dir/go/bin" >>"$GITHUB_PATH"
}

swiftlint() {
  export SWIFTLINT_VERSION=0.65.1
  base="https://github.com/realm/SwiftLint/releases/download/$SWIFTLINT_VERSION"
  dir="$RUNNER_TEMP/swiftlint"
  mkdir -p "$dir"
  cd "$dir"
  case "$RUNNER_OS" in
    Linux)
      curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o s.zip "$base/swiftlint_linux_amd64.zip"
      unzip -q s.zip
      exe="$dir/swiftlint-static"
      ;;
    macOS)
      curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o s.zip "$base/portable_swiftlint.zip"
      unzip -q s.zip
      exe="$dir/swiftlint"
      ;;
    Windows)
      curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o s.zip "$base/SwiftLint.amd64.zip"
      7z x -y s.zip >/dev/null
      exe="$dir/swiftlint.exe"
      ;;
  esac
  echo "RASP_PARITY_SWIFTLINT=$exe" >>"$GITHUB_ENV"
  if [ "$RUNNER_OS" = Windows ]; then
    format=$(command -v swift-format.exe)
    echo "RASP_PARITY_SWIFT_FORMAT=$(cygpath -w "$format")" >>"$GITHUB_ENV"
  fi
  if [ "$RUNNER_OS" = Linux ]; then
    pull() {
      for _ in 1 2 3; do
        for registry in public.ecr.aws/docker mirror.gcr.io docker.io; do
          image="$registry/library/swift:6.4.4-noble"
          if docker pull --quiet "$image"; then
            return
          fi
        done
        sleep 20
      done
      return 1
    }
    pull
    container=$(docker create "$image")
    mkdir -p swift/lib
    docker cp "$container:/usr/bin/swift-format" swift/swift-format
    docker cp --follow-link "$container:/usr/lib/swift/linux" swift/lib/linux
    docker cp --follow-link "$container:/usr/lib/swift/host" swift/lib/host
    docker rm "$container" >/dev/null
    printf '#!/bin/sh\nLD_LIBRARY_PATH="%s" exec "%s" "$@"\n' "$dir/swift/lib/linux:$dir/swift/lib/host" "$dir/swift/swift-format" >swift-format
    chmod +x swift-format
    ./swift-format --version
    echo "RASP_PARITY_SWIFT_FORMAT=$dir/swift-format" >>"$GITHUB_ENV"
  fi
}

swift_format() {
  export SWIFT_VERSION=6.4.4
  release="swift-$SWIFT_VERSION-RELEASE"
  cd "$RUNNER_TEMP"
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 900 -o swift.pkg "https://download.swift.org/swift-$SWIFT_VERSION-release/xcode/$release/$release-osx.pkg"
  pkgutil --check-signature swift.pkg
  installer -pkg swift.pkg -target CurrentUserHomeDirectory
  rm swift.pkg
  format="$HOME/Library/Developer/Toolchains/$release.xctoolchain/usr/bin/swift-format"
  "$format" --version
  echo "RASP_PARITY_SWIFT_FORMAT=$format" >>"$GITHUB_ENV"
}

ktlint() {
  dir="$RUNNER_TEMP/ktlint"
  mkdir -p "$dir"
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o "$dir/ktlint" https://github.com/pinterest/ktlint/releases/download/2.0.0/ktlint
  (cd "$dir" && echo "863fb449dff3d682a28eef9d00efec86e7da80228a413a11d235eda7472478e5  ktlint" | sha256sum -c -)
  echo "RASP_PARITY_KTLINT=$dir/ktlint" >>"$GITHUB_ENV"
  echo "RASP_PARITY_JAVA=$JAVA_HOME/bin/java" >>"$GITHUB_ENV"
}

langs() {
  export DART_VERSION=3.14.4
  export TERRAFORM_VERSION=1.17.3
  case "$RUNNER_OS" in
    Linux)
      dart=linux-x64
      tf=linux_amd64
      exe=
      ;;
    macOS)
      dart=macos-arm64
      tf=darwin_arm64
      exe=
      ;;
    Windows)
      dart=windows-x64
      tf=windows_amd64
      exe=.exe
      ;;
  esac
  dir="$RUNNER_TEMP/langs"
  mkdir -p "$dir"
  cd "$dir"
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o dart.zip "https://storage.googleapis.com/dart-archive/channels/stable/release/$DART_VERSION/sdk/dartsdk-$dart-release.zip"
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o tf.zip "https://releases.hashicorp.com/terraform/$TERRAFORM_VERSION/terraform_${TERRAFORM_VERSION}_$tf.zip"
  7z x -y dart.zip >/dev/null
  7z x -y -otf tf.zip >/dev/null
  echo "RASP_PARITY_DART=$dir/dart-sdk/bin/dart$exe" >>"$GITHUB_ENV"
  echo "RASP_PARITY_TERRAFORM=$dir/tf/terraform$exe" >>"$GITHUB_ENV"
}

formatters() {
  export CLANG_FORMAT_VERSION=23.1.8
  export GJF_VERSION=2.0.0
  export BUF_VERSION=1.76.0
  case "$RUNNER_OS" in
    Linux)
      gjf=linux-x86-64
      buf=Linux-x86_64
      exe=
      ;;
    macOS)
      gjf=darwin-arm64
      buf=Darwin-arm64
      exe=
      ;;
    Windows)
      gjf=windows-x86-64.exe
      buf=Windows-x86_64.exe
      exe=.exe
      ;;
  esac
  dir="$RUNNER_TEMP/formatters"
  mkdir -p "$dir"
  python -m pip install --quiet --retries 4 --timeout 20 --target "$dir/cf" "clang-format==$CLANG_FORMAT_VERSION"
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o "$dir/google-java-format$exe" "https://github.com/google/google-java-format/releases/download/v$GJF_VERSION/google-java-format_$gjf"
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o "$dir/buf$exe" "https://github.com/bufbuild/buf/releases/download/v$BUF_VERSION/buf-$buf"
  chmod +x "$dir/google-java-format$exe" "$dir/buf$exe"
  {
    echo "RASP_PARITY_CLANG_FORMAT=$dir/cf/clang_format/data/bin/clang-format$exe"
    echo "RASP_PARITY_GOOGLE_JAVA_FORMAT=$dir/google-java-format$exe"
    echo "RASP_PARITY_BUF=$dir/buf$exe"
  } >>"$GITHUB_ENV"
}

linters() {
  export CLANG_TIDY_VERSION=23.1.7
  export CHECKSTYLE_VERSION=14.5.0
  export PMD_VERSION=7.30.0
  export TFLINT_VERSION=0.66.0
  case "$RUNNER_OS" in
    Linux)
      tfl=linux_amd64
      exe=
      pmd=pmd
      ;;
    macOS)
      tfl=darwin_arm64
      exe=
      pmd=pmd
      ;;
    Windows)
      tfl=windows_amd64
      exe=.exe
      pmd=pmd.bat
      ;;
  esac
  dir="$RUNNER_TEMP/linters"
  mkdir -p "$dir"
  cd "$dir"
  python -m pip install --quiet --retries 4 --timeout 20 --target "$dir/ct" "clang-tidy==$CLANG_TIDY_VERSION"
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o checkstyle.jar "https://github.com/checkstyle/checkstyle/releases/download/checkstyle-$CHECKSTYLE_VERSION/checkstyle-$CHECKSTYLE_VERSION-all.jar"
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o pmd.zip "https://github.com/pmd/pmd/releases/download/pmd_releases%2F$PMD_VERSION/pmd-dist-$PMD_VERSION-bin.zip"
  7z x -y pmd.zip >/dev/null
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o tflint.zip "https://github.com/terraform-linters/tflint/releases/download/v$TFLINT_VERSION/tflint_$tfl.zip"
  7z x -y -otfl tflint.zip >/dev/null
  chmod +x "$dir/pmd-bin-$PMD_VERSION/bin/pmd" "$dir/tfl/tflint$exe"
  {
    echo "RASP_PARITY_CLANG_TIDY=$dir/ct/clang_tidy/data/bin/clang-tidy$exe"
    echo "RASP_PARITY_CHECKSTYLE=$dir/checkstyle.jar"
    echo "RASP_PARITY_PMD=$dir/pmd-bin-$PMD_VERSION/bin/$pmd"
    echo "RASP_PARITY_TFLINT=$dir/tfl/tflint$exe"
  } >>"$GITHUB_ENV"
}

mago() {
  export MAGO_VERSION=1.66.3
  export RUBOCOP_VERSION=1.93.0
  export OLDER_RUBOCOP_VERSION=1.90.0
  export RUBOCOP_AST_VERSION=1.54.0
  export PARSER_VERSION=3.3.14.0
  export RUBOCOP_PERFORMANCE_VERSION=1.27.0
  export STANDARD_CUSTOM_VERSION=1.0.2
  export LYCHEE_VERSION=0.24.2
  case "$RUNNER_OS" in
    Linux)
      target=x86_64-unknown-linux-gnu
      ext=tar.gz
      exe=
      ;;
    macOS)
      target=aarch64-apple-darwin
      ext=tar.gz
      exe=
      ;;
    Windows)
      target=x86_64-pc-windows-msvc
      ext=zip
      exe=.exe
      ;;
  esac
  dir="$RUNNER_TEMP/mago"
  mkdir -p "$dir"
  cd "$dir"
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o "mago.$ext" "https://github.com/carthage-software/mago/releases/download/$MAGO_VERSION/mago-$MAGO_VERSION-$target.$ext"
  case "$ext" in zip) 7z x -y "mago.$ext" >/dev/null ;; *) tar xzf "mago.$ext" ;; esac
  echo "RASP_PARITY_MAGO=$dir/mago-$MAGO_VERSION-$target/mago$exe" >>"$GITHUB_ENV"
  curl -sSfL --retry 4 --retry-all-errors --retry-delay 5 --connect-timeout 20 --max-time 180 -o "lychee.$ext" "https://github.com/lycheeverse/lychee/releases/download/lychee-v$LYCHEE_VERSION/lychee-$target.$ext"
  case "$ext" in zip) 7z x -y "lychee.$ext" >/dev/null ;; *) tar xzf "lychee.$ext" ;; esac
  echo "RASP_PARITY_LYCHEE=$dir/lychee-$target/lychee$exe" >>"$GITHUB_ENV"
  gem install "rubocop-ast:$RUBOCOP_AST_VERSION" "parser:$PARSER_VERSION" "rubocop:$RUBOCOP_VERSION" --no-document
  gem install "rubocop-performance:$RUBOCOP_PERFORMANCE_VERSION" "standard-custom:$STANDARD_CUSTOM_VERSION" --no-document --conservative
  rubocop=$(command -v rubocop)
  if [ "$RUNNER_OS" = Windows ]; then rubocop="$(cygpath -w "$(dirname "$rubocop")")\\rubocop.bat"; fi
  echo "RASP_PARITY_RUBOCOP=$rubocop" >>"$GITHUB_ENV"
  older="$RUNNER_TEMP/older-rubocop"
  if [ "$RUNNER_OS" = Windows ]; then older="$(cygpath -m "$older")"; fi
  gem install rubocop -v "$OLDER_RUBOCOP_VERSION" --no-document --install-dir "$older" --bindir "$older/bin"
  rubocop="$older/bin/rubocop"
  if [ "$RUNNER_OS" = Windows ]; then rubocop="$(cygpath -w "$older/bin")\\rubocop.bat"; fi
  echo "RASP_OLDER_RUBOCOP_HOME=$older" >>"$GITHUB_ENV"
  echo "RASP_OLDER_RUBOCOP=$rubocop" >>"$GITHUB_ENV"
}

tools=("$@")
if [ "$#" -eq 0 ]; then
  tools=(tokei rustfmt ripgrep ruff deadcode prettier oxlint shell_tools hadolint typos actionlint sqruff golang swiftlint ktlint langs formatters linters)
  case "$RUNNER_OS" in
    Linux) tools+=(options) ;;
    macOS) tools+=(swift_format) ;;
  esac
fi

one_tool() {
  export GITHUB_ENV="$work/$1.env" GITHUB_PATH="$work/$1.path"
  : >"$GITHUB_ENV"
  : >"$GITHUB_PATH"
  SECONDS=0
  "$1"
  echo "installed in $SECONDS s"
}

work=$(mktemp -d)
pids=()
for tool in "${tools[@]}"; do
  one_tool "$tool" >"$work/$tool.log" 2>&1 &
  pids+=("$!")
done

failed=()
for index in "${!tools[@]}"; do
  tool=${tools[$index]}
  if ! wait "${pids[$index]}"; then
    failed+=("$tool")
  fi
  echo "::group::$tool"
  cat "$work/$tool.log"
  echo "::endgroup::"
  cat "$work/$tool.env" >>"$GITHUB_ENV"
  cat "$work/$tool.path" >>"$GITHUB_PATH"
done
rm -rf "$work"

if [ "${#failed[@]}" -gt 0 ]; then
  echo "::error::could not install ${failed[*]}"
  exit 1
fi
