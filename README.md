<p align="center">
  <img src="site/public/logo.svg" width="88" height="88" alt="">
</p>

# rasp

One fast binary that keeps any project clean, written in Rust!

rasp walks your repository in parallel and checks, formats, lints and spell checks every language in it. It also runs your git hooks and your CI pipeline, so one tool replaces a pile of linters, formatters and hook managers.

rasp fmt is a median 62.3x faster than prettier and 40.2x faster than Black. rasp lint is a median 40.2x faster than ESLint and 23.5x faster than Flake8. [See the benchmarks](https://rasp.pulkit.page/benchmarks/), with how each number is measured and how to check it.

- Native checks for secrets, conflict markers, invisible Unicode, debug leftovers, whitespace, file budgets and broken JSON or TOML
- `rasp fmt` formats web code, Python, Ruby, Java, Kotlin, Rust, Swift, Dart, Go, shell, PHP, C and C++ with nothing else to install, in the styles of Prettier, Biome, Black, gofmt and RuboCop
- `rasp lint` checks web code, Python, Ruby, PHP, Java, Kotlin, Swift, Dockerfiles, GitHub Actions and Terraform out of the box. It downloads pinned official linters such as ShellCheck and clang-tidy when a project needs them, and uses your own toolchain for `cargo clippy`, `go vet` and `dart analyze`
- `rasp watch` checks again what changed, and what depends on it, after every save
- `rasp grep`, `rasp files`, `rasp loc` and `rasp spell` search code, find files, count lines and catch typos, in place of ripgrep, fd, tokei and typos
- Git hooks, monorepo workspaces and cached, parallel pipelines from one `rasp.toml`
- `rasp i18n` finds missing and broken translations, moves hardcoded text into your catalogs and has a coding agent translate the rest
- `rasp i18n generate` gives a Next.js app [typed texts, links and languages](https://rasp.pulkit.page/docs/i18n/nextjs/) with no translation package. It replaces next-intl in the App Router, and `rasp i18n migrate` moves an app over
- Dead code, env and schema validation, and a Lighthouse report for every page of a site
- A language server, `rasp lsp`, for findings, formatting and fixes as you type in any editor
- Hooks and an MCP server so coding agents run rasp as they edit, and [skills](https://rasp.pulkit.page/docs/agents/#skills) for each job: `npx skills add pulkitxm/rasp`

## Install

| Platform         | Command                                                                                                                                        |
| ---------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| macOS, Linux     | `brew install pulkitxm/tap/rasp`                                                                                                               |
| macOS, Linux     | `curl -fsSL https://rasp.pulkit.page/install.sh \| sh`                                                                                         |
| Windows          | `scoop bucket add pulkitxm https://github.com/pulkitxm/scoop-bucket; scoop install rasp`                                                       |
| Windows          | `choco install rasp`                                                                                                                           |
| Windows          | `powershell -c "irm https://rasp.pulkit.page/install.ps1 \| iex"`                                                                              |
| Node             | `npm i -g @pulkitxm/rasp` (or `bun`, `pnpm`, `yarn`, `deno`; `--prefix ~/.local` without sudo)                                                 |
| Node, one-shot   | `npx @pulkitxm/rasp`, `bunx @pulkitxm/rasp`, `pnpm dlx @pulkitxm/rasp`, `yarn dlx @pulkitxm/rasp` or `deno run -A npm:@pulkitxm/rasp`          |
| Python           | `uv tool install rasp-cli` or `pipx install rasp-cli`                                                                                          |
| Python, one-shot | `uvx --from rasp-cli rasp`, `uv tool run --from rasp-cli rasp` or `pipx run --spec rasp-cli rasp`                                              |
| Rust             | `cargo binstall rasp-cli` or `cargo install rasp-cli --locked`                                                                                 |
| Nix              | `nix profile install github:pulkitxm/rasp`, `nix run github:pulkitxm/rasp` or `nix shell github:pulkitxm/rasp`                                 |
| mise             | `mise use -g github:pulkitxm/rasp`                                                                                                             |
| proto            | `proto plugin add rasp https://raw.githubusercontent.com/pulkitxm/rasp/main/packaging/proto.toml --to user && proto install rasp --pin global` |
| eget, ubi        | `eget pulkitxm/rasp` or `ubi --project pulkitxm/rasp --in ~/.local/bin`                                                                        |
| Docker           | `docker run --rm -v "$PWD:/work" pulkitxm/rasp` (or `ghcr.io/pulkitxm/rasp`)                                                                   |
| Linux            | `sudo snap install rasp`                                                                                                                       |
| Ubuntu           | `sudo add-apt-repository ppa:pulkitxm/rasp && sudo apt install rasp`                                                                           |
| Arch Linux       | `curl -fsSLO https://github.com/pulkitxm/rasp/releases/latest/download/rasp-x86_64.pkg.tar.zst && sudo pacman -U rasp-x86_64.pkg.tar.zst`      |

pnpm 12 installs a new release only once it is a day old (its `minimumReleaseAge` setting); add `--minimum-release-age=0` to `pnpm add -g` or `pnpm dlx` to get it on its first day.

Coming soon: `winget install Pulkitxm.Rasp`, `yay -S rasp-bin`, `conda install -c conda-forge rasp` and `pixi global install rasp`.

<details>
<summary>Debian, Ubuntu, Fedora, RHEL, openSUSE and Alpine repositories</summary>

Debian and Ubuntu:

```bash
sudo install -d -m 0755 /etc/apt/keyrings
curl -fsSL https://rasp.pulkit.page/apt/rasp.asc | sudo tee /etc/apt/keyrings/rasp.asc >/dev/null
echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/rasp.asc] https://rasp.pulkit.page/apt stable main" | sudo tee /etc/apt/sources.list.d/rasp.list >/dev/null
sudo apt update && sudo apt install rasp
```

Fedora, RHEL, Rocky, Alma and Amazon Linux:

```bash
sudo curl -fsSLo /etc/yum.repos.d/rasp.repo https://rasp.pulkit.page/rpm/rasp.repo
sudo dnf install rasp
```

openSUSE:

```bash
sudo zypper addrepo https://rasp.pulkit.page/rpm/rasp.repo
sudo zypper install rasp
```

Alpine, as root:

```bash
wget -qO /etc/apk/keys/rasp.rsa.pub https://rasp.pulkit.page/apk/rasp.rsa.pub
echo https://rasp.pulkit.page/apk >> /etc/apk/repositories
apk add rasp
```

</details>

Every [GitHub release](https://github.com/pulkitxm/rasp/releases) also has `.deb`, `.rpm`, `.apk` and Arch packages. The install scripts check the download against the release `SHA256SUMS` and install to `~/.rasp/bin`; set `RASP_INSTALL_DIR` to choose another directory or `RASP_VERSION`, such as `0.1.6` or `v0.1.6`, to pin a release.

When that directory is not on `PATH`, `install.ps1` adds it to your user `PATH` and `install.sh` adds one line to your shell's startup file, so new terminals find `rasp`: `~/.zshrc` for zsh, `~/.bashrc` for bash (on macOS also `~/.bash_profile`, or the `~/.profile` bash already reads), `~/.config/fish/conf.d/rasp.fish` for fish and `~/.profile` otherwise. It never adds the line twice, and prints the command that adds `rasp` to the current terminal. Set `RASP_NO_MODIFY_PATH=1` to leave the startup files and your user `PATH` alone. To uninstall, delete `~/.rasp` (or your `RASP_INSTALL_DIR`) and that line.

The macOS binaries need macOS 12 or later. On macOS, a release archive downloaded with a browser is quarantined, and macOS kills the `rasp` it contains as soon as it starts, because the binary is not notarized. Run `xattr -d com.apple.quarantine rasp` once after extracting it, or use the install script, whose download is not quarantined.

## Use

Run it anywhere inside a repository:

```bash
rasp
```

Fix what is safe to fix, then format and lint:

```bash
rasp --fix
rasp fmt
rasp lint
```

Run it before every commit and in CI. Add a `[hooks.pre-commit]` table to `rasp.toml`, or import your husky, lefthook or pre-commit setup with `rasp hooks migrate` (and the settings of ESLint, Biome, Prettier, knip, typos, Black, Flake8 and more with `rasp config migrate`), then:

```bash
rasp hooks install
rasp run
rasp init --ci github
```

### Run your CI before you push

Turn the CI you already have (GitHub Actions, GitLab CI, a Makefile, a justfile, a Taskfile or package.json scripts) into tasks in `rasp.toml`, then run it on your machine, with a cache:

```bash
rasp ci import
rasp ci
rasp hooks install --local-ci   # run it before every push
```

Steps that need secrets, services or a deploy target stay on hosted CI, and the import lists them. `rasp init --agents` tells your coding agents to run it too. With `record = true` under `[ci]` and `trust-local: true` in the rasp action, hosted CI skips the pipeline for files that passed on a trusted contributor's machine; it is off by default, because such a result is only as trustworthy as that machine. See [Local CI](https://rasp.pulkit.page/docs/local-ci/).

## Docs

- [Getting started](https://rasp.pulkit.page/docs/): install to a passing CI run
- [Commands](https://rasp.pulkit.page/docs/commands/): every command and its options
- [Configuration](https://rasp.pulkit.page/docs/configuration/): `rasp.toml`, presets and rule levels
- [Languages](https://rasp.pulkit.page/docs/languages/): the formatter and linter behind each language
- [Git hooks](https://rasp.pulkit.page/docs/hooks/), [Pipelines](https://rasp.pulkit.page/docs/pipelines/), [Local CI](https://rasp.pulkit.page/docs/local-ci/), [Deployments](https://rasp.pulkit.page/docs/deployments/) and [CI](https://rasp.pulkit.page/docs/ci/)
- [Coding agents](https://rasp.pulkit.page/docs/agents/)
- [Rules](https://rasp.pulkit.page/docs/rules/)

## License

rasp is available under the [MIT License](LICENSE). The licenses of the software inside it are in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt), and `rasp licenses` prints them. This product includes software developed in part by support from the Defense Advanced Research Project Agency (DARPA).
