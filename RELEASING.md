# Releasing rasp

The release checklist, in the order it is done. `X.Y.Z` is the new version; every command runs from the repository root.

## 1. Bump the version

```sh
scripts/bump-version.sh X.Y.Z
```

This sets the version in `Cargo.toml` (`[package]` and `[workspace.package]`, which every crate under `crates/` inherits, plus the `=X.Y.Z` pin on every dependency between them), the entries for `rasp-cli` and those crates in `Cargo.lock`, `npm/rasp/package.json` (the package and its five `@pulkitxm/rasp-*` platform packages), `plugin/.claude-plugin/plugin.json` and the VS Code extension in `editors/vscode`, then runs `scripts/check-version.sh X.Y.Z`. CI runs the same check on every pull request ("Versions match"), and the Release workflow refuses a tag that does not match all of these files. Every crate is published with the release's version, so crates.io never holds an older build of a crate under the version a new `rasp-cli` asks for. While the version in `Cargo.toml` is not on crates.io yet, CI also runs `cargo package --workspace` ("Crates package for crates.io"), which builds each crate from its packaged sources against crates.io plus the crates packaged with it, the way `cargo publish` verifies them.

## 2. Open and merge the release PR

Stage the changed files, commit them as `Release X.Y.Z` and open a PR with the same title. Merge it once it is green (squash).

## 3. Wait for CI on the merge commit

Wait until the CI workflow passes on `main` for the squash commit before tagging. Do not merge anything else in the meantime: CI on `main` cancels the run in progress when a newer commit lands, so the release commit would never get a finished run.

## 4. Tag the merge commit

Create a lightweight tag (no message) on the full SHA of that commit through Pukbot:

```sh
pukbot tag create --repo pulkitxm/rasp --target <full-sha> vX.Y.Z --json
```

The tag starts the Release workflow (`.github/workflows/release.yml`).

## 5. What the Release workflow publishes

| Job                                      | Publishes                                                                                                                                                                                                                  |
| ---------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Tag matches every version                | Nothing; fails the release if `scripts/check-version.sh vX.Y.Z` fails                                                                                                                                                      |
| build                                    | Release binaries for macOS (arm64, x86_64), Linux musl (arm64, x86_64) and Windows (x86_64)                                                                                                                                |
| gate                                     | Nothing; checks the Linux build on the pinned repos in `eval/gate.toml` and stops the release on a new failure                                                                                                             |
| Publish GitHub release                   | The GitHub release with the five archives and `SHA256SUMS`                                                                                                                                                                 |
| Packages and manifests                   | `.deb` and signed `.rpm`, `.apk` and `.pkg.tar.zst` (with `.sig`) for both architectures, plus `rasp.rb`, `rasp.json`, `rasp-bin.PKGBUILD`, `rasp-chocolatey.zip` and `rasp-winget-manifests.zip`, attached to the release |
| Homebrew, Scoop and the pin pull request | Commits `rasp.rb` to pulkitxm/homebrew-tap and `rasp.json` to pulkitxm/scoop-bucket, and opens the pull request that moves CI to the new release (see 6 and 7)                                                             |
| crates.io                                | Every crate under `crates/`, in dependency order, then `rasp-cli`; a version already on crates.io is skipped                                                                                                               |
| npm                                      | `@pulkitxm/rasp` and the five platform packages                                                                                                                                                                            |
| PyPI                                     | `rasp-cli` wheels for the five platforms                                                                                                                                                                                   |
| Container image                          | `ghcr.io/pulkitxm/rasp:X.Y.Z` and `:latest`, and the same on Docker Hub when `DOCKERHUB_TOKEN` is set                                                                                                                      |
| WinGet                                   | Opens a PR on microsoft/winget-pkgs, or moves the open one to the new version                                                                                                                                              |
| Chocolatey                               | Pushes the package for moderation                                                                                                                                                                                          |
| Snap (amd64, arm64)                      | Uploads to the Snap Store's stable channel, then asks the store for the version                                                                                                                                            |
| AUR                                      | Pushes `rasp-bin`                                                                                                                                                                                                          |
| Launchpad PPA                            | Uploads signed source packages to `ppa:pulkitxm/rasp`, then starts the Launchpad check workflow                                                                                                                            |

The gate runs every read-only command and `rasp fmt` twice on about 40 small public repositories, then compares the findings of `rasp check`, `rasp lint` and `rasp spell` with the last release. A panic, timeout, leftover process, tool failure, output that changes between runs, file that a second `rasp fmt` changes or finding the last release had fails it. If the change is intended or already has an issue, add a `[[known]]` entry with the issue or pull request number to `eval/gate.toml` on `main` (without `repo` it covers every repo, with `count` it covers a lost finding only up to that many, and with `folders` every finding lost in folders of these names), then move the tag to that commit: nothing is published before the gate passes. The Stability gate workflow (`.github/workflows/gate.yml`) runs the same check on `main` every week and can be started by hand, so run it before tagging:

```sh
gh workflow run gate.yml -R pulkitxm/rasp
```

The wide sweep (`.github/workflows/wide.yml`) runs it on every repository in `eval/repos.toml` after downloading their Go modules, crates, toolchains and RuboCop plugins; its known failures are in `eval/wide.toml`, where an entry has a `reason` that says why, and the `issue` that tracks it when there is one. The `tools`, `files` and `message` of an entry limit it to failures of these tools, about these files (`*` stands for any part of a path) or with that text, so that another failure in the same repository still shows. After a release, remove the entries whose findings the new release does not have either: the report lists them.

A job whose secret is not set fails and names it, and the other channels go on: set it and use "Re-run failed jobs". When the workflow is done, check that the release has all its assets and that `releases/latest` is the new tag.

When a job fails, use "Re-run failed jobs". Each job skips what is published already, and the archives of a published release are never replaced, because npm, PyPI, WinGet, Chocolatey and Homebrew name their checksums. The first five crates that crates.io has never seen go up at once and each further one waits about 10 minutes, so the crates.io job of a release with 15 new crates takes about two hours. Do not re-run the image job of an older tag: it moves `:latest` back.

Launchpad builds the packages after the upload. The Launchpad check workflow (`.github/workflows/ppa-check.yml`) waits in a run of its own until every package is built and published for amd64 and arm64, so a slow Launchpad holds back neither the site nor the VS Code extension. The Release workflow can be green while that run still waits or fails, so look at both. To check an upload again, give it the number of the run that uploaded:

```sh
gh workflow run ppa-check.yml -R pulkitxm/rasp -f run=<run>
```

## 6. Merge the pin pull request

After the packages are attached, the Release workflow calls the Release follow-up workflow (`.github/workflows/release-follow-up.yml`). It runs `scripts/pin-release.sh vX.Y.Z`, which points CI and the reusable workflow at the new release (the `version:` and `test "$INSTALLED"` lines in `.github/workflows/ci.yml` and the `uses: pulkitxm/rasp@` line in `.github/workflows/rasp.yml`), and opens a pull request from `pin-vX.Y.Z`. Review and squash merge it. The tag itself keeps the previous pin; callers pass `version`.

## 7. Homebrew tap and Scoop bucket

The same workflow checks both manifests against the release's `SHA256SUMS` and commits them:

- `rasp.rb` becomes `Formula/rasp.rb` in pulkitxm/homebrew-tap, committed as `Update the Rasp formula to X.Y.Z`.
- `rasp.json` becomes `bucket/rasp.json` in pulkitxm/scoop-bucket, committed as `rasp: update to X.Y.Z`.

Steps 6 and 7 write with the rasp-cli GitHub App, which must be installed on pulkitxm/rasp (contents, workflows and pull requests: write), pulkitxm/homebrew-tap and pulkitxm/scoop-bucket (contents: write), with its client ID in the `RASP_APP_CLIENT_ID` variable and its key in the `RASP_APP_PRIVATE_KEY` secret. The workflow stops when the tag is not the latest release. Where the app cannot write, the job changes nothing and fails, and the other channels go on: install the app and run the workflow again, which leaves alone what is already current and the branch of a pin pull request that is already open, or make the change by hand.

```sh
gh workflow run release-follow-up.yml -R pulkitxm/rasp -f tag=vX.Y.Z
```

The GitHub release and its files are published as rasp-cli[bot] when the app can write to pulkitxm/rasp, and as github-actions[bot] when it cannot. Both other repositories also have an `update.yml` workflow on a schedule, but GitHub runs it only every few hours.

## 8. Deploy the site

rasp.pulkit.page is a Cloudflare Worker. From a clean checkout of `main`, whenever `main` has changed:

```sh
rasp deploy
```

It waits for the Site workflow of that commit, takes the site that CI tested, deploys it with the Worker in `site/worker` and checks the live page. `rasp deploy --rollback` goes back. It needs `gh` and a login of wrangler.

The site carries the signed apt, rpm, apk and pacman repositories, built from the latest release. Only a `site.yml` run that started after the Release workflow finished picks up the new version, and `rasp deploy` takes the newest run of the commit. `site.yml`'s own GitHub Pages deploy does not change what the domain serves.

Each Site run compares its doctor packs with the published `/doctor/v1/index.json` and fails when that file is gone. When a bad deployment lost it and `rasp deploy --rollback` does not bring it back, allow the missing file for one run on `main`, then deploy:

```sh
gh workflow run site.yml -R pulkitxm/rasp --ref main -f allow_missing_doctor_index=true
rasp deploy
```

That run still fails on any answer other than 404 and on an index whose packs the new site does not keep.

Check that the repositories serve the new version:

```sh
curl -s https://rasp.pulkit.page/apt/dists/stable/main/binary-amd64/Packages | grep '^Version'
```

## 9. Verify every channel

```sh
scripts/verify-install.sh X.Y.Z
```

It checks the release assets against `SHA256SUMS`, the packages' binaries, the manifests, `install.sh` and `install.ps1`, the Homebrew tap, the Scoop bucket, WinGet, Chocolatey, the AUR, the Snap Store, GHCR, Docker Hub, npm, PyPI, crates.io, the action and the Nix flake.

The Release workflow's last job starts the Install check workflow (`.github/workflows/install-check.yml`) for the new tag once the GitHub release, packages, crates.io, npm, PyPI and the images are published. On a fresh runner per channel and OS it installs that version through the install scripts, npm and npx, pipx and uv, `cargo install` and `cargo binstall`, the Homebrew tap, the Scoop bucket, Docker Hub, GHCR, the release archives (checked against `SHA256SUMS`) and the action, then checks `rasp --version` and the exit codes of `rasp check`, `rasp fmt --check` and `rasp lint` on a three-file repository. WinGet, Chocolatey, the AUR, the Snap Store, the PPA and conda-forge skip as "not published yet" until they serve the version. Its Summary job writes one table of channel, OS, version, install time, size and status. It also runs weekly on the latest release; on a pull request that changes it, only its Workflow check runs (actionlint and the driver's self-test, installing nothing). To check a release again, such as after the tap is updated:

```sh
gh workflow run install-check.yml -R pulkitxm/rasp -f version=vX.Y.Z
```

The Published installs workflow (`published.yml`) checks the remaining routes daily: the apt, rpm, apk and pacman repositories, `install.sh` on Debian and Alpine, bun, pnpm, yarn, deno, uvx, mise, eget, ubi, aqua, proto, pixi and Nix.

## 10. Channels that need the owner

| Channel                       | State and what to do                                                                                                                                                                                                                                                                                                    |
| ----------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| AUR                           | AUR refuses `AUR_SSH_PRIVATE_KEY`. Add its public key to the AUR account (My Account, SSH Public Key), then re-run the release's AUR job; the first push creates `rasp-bin`                                                                                                                                             |
| Snap                          | The upload runs in its own workflow. To upload a release again, run `gh workflow run snap.yml -R pulkitxm/rasp -f tag=vX.Y.Z`                                                                                                                                                                                           |
| VS Code Marketplace, Open VSX | `vscode-publish.yml` runs after each release that is published, also when one of its channels failed. The Marketplace trusts this workflow, so it needs no secret. Open VSX needs `OVSX_TOKEN`. To publish a release again, run `gh workflow run vscode-publish.yml -R pulkitxm/rasp --ref vX.Y.Z`                      |
| Zed                           | Raise the version in `editors/zed/extension.toml` and `editors/zed/Cargo.toml`, then open a pull request at zed-industries/extensions that moves the submodule to the new commit                                                                                                                                        |
| Launchpad PPA                 | Launchpad builds the packages after the upload, and now and then a build fails for no reason of ours. The job "Launchpad builds every package" fails then and links the build: retry it there and re-run the job. To upload a release again, run `gh workflow run ppa.yml -R pulkitxm/rasp -f tag=vX.Y.Z -f revision=2` |
| Chocolatey                    | A version waits for human moderation, and a newer push is refused while an older one is still in moderation. The job fails then. Once it is approved, re-run it                                                                                                                                                         |
| WinGet                        | Every version waits for review by the winget-pkgs maintainers on the open PR                                                                                                                                                                                                                                            |

## The rasp-cli GitHub App

The workflows write to GitHub as `rasp-cli[bot]`. CI and the GitHub identity workflow use `.github/actions/app-token`, which also says why the app cannot be used; the Release, Release follow-up and Site workflows use `actions/create-github-app-token`. Each job mints a token for only the repositories and permissions it needs, from the `RASP_APP_CLIENT_ID` variable and the `RASP_APP_PRIVATE_KEY` secret.

In the app's own settings give it these repository permissions: actions, checks, contents, issues, pull requests and workflows, all read and write. Then [install rasp-cli](https://github.com/apps/rasp-cli/installations/new) on pulkitxm/rasp, pulkitxm/homebrew-tap and pulkitxm/scoop-bucket. A permission added later also has to be accepted on the installation.

When the app is missing, suspended or lacks a permission, most jobs do not fail: each writes with its `GITHUB_TOKEN` as `github-actions[bot]`, or leaves out what that token cannot do, and a warning annotation and the job summary say why. Only the jobs for the tap, the bucket and the pin pull request fail, because nothing else can write there. To see which identity writes right now, run the GitHub identity workflow, which posts a comment on a test issue, reads back its author and deletes it, then runs the action and reads back who created its check run. It asks only for checks and issues write on this repository, so it does not show whether the tap, the bucket or the other permissions are in place:

```sh
gh workflow run identity.yml -R pulkitxm/rasp
```

These are not written by the app:

| Write                                            | Token          | Why                                            |
| ------------------------------------------------ | -------------- | ---------------------------------------------- |
| The WinGet pull request on microsoft/winget-pkgs | `WINGET_TOKEN` | The app cannot be installed on that repository |
| The images on GHCR                               | `GITHUB_TOKEN` | GHCR accepts no app installation token         |
| Build provenance and the GitHub Pages deployment | `GITHUB_TOKEN` | Both are bound to the run's own identity       |
