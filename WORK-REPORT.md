# Work report: the release itself (packages-battle-5)

Base: `one-settings-file-and-more-rules` at 5a9b02bf. Nothing was published and no workflow was started.

## Release workflows: steps that could fail silently or end green without their work

Each row is one commit with a test or a live check that failed on the old files.

| What was wrong                                                                                                                                                                                                 | What says so now                                                                                                                    | Proof                                                                                                                                                                                                         |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The PPA job ended green when the upload was taken. Launchpad built nothing afterwards for some packages and nobody was told.                                                                                   | `scripts/check-ppa.py` and the job "Launchpad builds every package" in `ppa.yml` wait for every build and for its publication.      | Live: revision 1 of 0.1.10 has "Failed to build" for amd64 and amd64v3 on 26.04, revision 2 for arm64 on 27.04. Both runs were green; the check ends with 1 for both. 8 tests in `scripts/test_check_ppa.py`. |
| crates.io, npm, Docker Hub, WinGet, Chocolatey, AUR, Snap, PPA, Open VSX, tap, bucket and pin were skipped with a green job when their secret was missing.                                                     | Each job ends with an error that names the secret. Docker Hub is asked for the image after the push.                                | `a_channel_without_its_secret_fails_its_job`, `an_image_on_docker_hub_passes_its_check`, `a_release_that_chocolatey_was_not_given_fails_its_job`                                                              |
| The VS Code extension was skipped whenever any other channel of the release failed. The AUR job has always failed, so neither store has 0.1.10; the Marketplace has 0.1.9 because the job was started by hand. | `vscode-publish.yml` asks whether the release is published, not whether the whole run was green.                                    | `tests/release_steps.rs`                                                                                                                                                                                      |
| A Snap upload counted as a release.                                                                                                                                                                            | `snap.yml` asks the store for the version it serves, for amd64 and arm64.                                                           | Live: finds 0.1.10 for both.                                                                                                                                                                                  |
| A failed download of the signed packages made `site.yml` sign and publish new ones in place of published files.                                                                                                | The step ends with an error.                                                                                                        | `tests/release_steps.rs`                                                                                                                                                                                      |
| The site kept the package repositories of the release before without a word.                                                                                                                                   | An error after a release, a warning otherwise, and `site-from-ci.sh` compares the version in the apt index with the latest release. | `tests/release_steps.rs`                                                                                                                                                                                      |
| `fetch-binaries.sh` unpacked every archive it found, also one that `SHA256SUMS` does not name.                                                                                                                 | It takes the five named archives only.                                                                                              | `tests/release_steps.rs`                                                                                                                                                                                      |
| Any answer with "409" in it counted as "Chocolatey has this version".                                                                                                                                          | Only the status 409.                                                                                                                | `tests/release_steps.rs`                                                                                                                                                                                      |
| The daily install check skipped an old Scoop bucket as "not published yet".                                                                                                                                    | It fails.                                                                                                                           | self-test of `install-check.py`                                                                                                                                                                               |
| The site was built without the doctor packs when they were gone.                                                                                                                                               | The build fails.                                                                                                                    | `site/tooling/doctor.test.mjs`                                                                                                                                                                                |
| The Ubuntu source archive differed from build to build, so a second upload of the same version was refused.                                                                                                    | Same bytes every time.                                                                                                              | 0.1.10 rebuilt unpacks to the sum of the file on Launchpad; `sources_that_are_built_again_later_are_the_same`                                                                                                 |
| `rasp-x86_64.rpm` and `.apk` of a release had no signature, although RELEASING.md called them signed. rpm 6 refuses such a file: `rpm -i` of 0.1.10 on Fedora 45 says "does not verify: no signature".         | The release signs them with the keys of the repositories and fails when a key is missing.                                           | The signed package installs on Fedora 45 after `rpm --import`; `the_packages_of_a_release_are_built_with_the_signing_keys`                                                                                    |

## Installers

| What was wrong                                                                                                                                           | Now                                                                                           |
| -------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------- |
| `install.sh` waited for ever on a server that stood still.                                                                                               | Ends with the reason after 61 to 73 seconds.                                                  |
| A page or an empty file in place of `SHA256SUMS` was called "checksum mismatch".                                                                         | Says that the list has no checksum and why that may be; a real mismatch shows both sums.      |
| Ctrl+C in dash left the download in the temporary folder.                                                                                                | HUP, INT and TERM clean up.                                                                   |
| A folder that cannot be written ended with the line of `mkdir` or `install` alone.                                                                       | Names the folder.                                                                             |
| `curl \| sh` ran the first part of a script that was cut: of 217 cuts between lines 48 ended with success and nothing installed, 117 had installed half. | Runs only when it arrived completely: none of 2,062 cuts ends with success or touches a file. |
| `install.ps1` waited for ever and gave up at the first 503.                                                                                              | 60 second limits and three tries.                                                             |
| `install.ps1` gave the same wrong reason for a broken `SHA256SUMS`.                                                                                      | As in `install.sh`.                                                                           |
| `install.ps1` put a rasp.exe that does not run in place of one that did.                                                                                 | Starts the new one first.                                                                     |

Proof: `tests/install_sh.rs` (9 tests, 11.4 s) and `tests/install_ps1.rs` (6 tests, 10.0 s, PowerShell 7.4) pass and failed on the old scripts; `scripts/test-install-sh.sh` passes for sh, bash, zsh and fish (31 + 33 + 33 + 31 checks). `install.sh` also installed 0.1.10 as a user that is not root behind a proxy that takes CONNECT only, and ended with the reason when the proxy was dead.

## The trial release

The version was raised to 0.2.0 with `scripts/bump-version.sh` in a copy. The scripts that pack, sign and build the repositories ran there as in the release, those that publish ran against a local npm registry and a local git repository. Nothing of it left this container. Not run: `submit-winget.sh`, `publish-crates.sh` (only the crates were packed) and the Chocolatey push. Packages for arm64 were unpacked and hold the arm64 binary; they were not installed, because this machine is x86_64.

Each from the files of this trial and with an upgrade from the released 0.1.10:

- The archive of `x86_64-unknown-linux-musl` (fat LTO as in the release) passes all 12 checks of `release-smoke.sh`. The one of `aarch64-unknown-linux-musl` was built with zigbuild as in the release and formats, checks and lints a file under emulation.
- apt, dnf, zypper and apk from the signed repositories (key of this trial) and from the package files, pacman from the file: install 0.1.10, upgrade, format, check and lint as a user that is not root, verify the files, remove, nothing left. Ubuntu 22.04, 24.04, 26.04, 26.10 and 27.04, Debian 12, stable and testing, Fedora 45, Rocky Linux 9, openSUSE Leap 15.6 and Tumbleweed, Alpine, Arch: all 14 pass.
- `scripts/test-repos.sh`, the script of the site, passes on its eight images.
- The source packages for the Ubuntu archive build, install and run on Ubuntu 22.04, 24.04, 26.04, 26.10 and 27.04 (`scripts/test-ppa-package.sh`).
- The same repositories behind a proxy, with a host name that only the proxy knows: apt, dnf, apk and pacman install.
- npm as root, without root (own prefix) and behind a proxy, bun without root, against a local registry; pip as root, with `--user`, behind a proxy and on Alpine, from the built wheels.
- The Homebrew formula in `homebrew/brew`: install, upgrade, `brew test`, uninstall; `brew style` and `brew audit --strict` find nothing.
- `scripts/publish-aur.sh` against a local git repository: its `.SRCINFO` is the one `makepkg --printsrcinfo` writes, and the package builds, installs and is removed.
- The container image: licenses inside, formats as root, checks as another user with a read-only file system and no network.
- The snap is packed by snapcraft 8 without a lint warning except the missing field `donation`. It was not run: there is no snapd in this container.
- crates.io: 0.2.0 has one crate that crates.io has never seen, `rasp-biome-rules`. The token of the job made new crates in 0.1.6 to 0.1.8, so it may. Every crate is under the limit of 10 MB, the largest has 5.0 MB.

## Tests

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and `actionlint` find nothing, and `rasp --deny-warnings` and `rasp fmt --check` pass on the repository with the binary of this trial. `cargo check --all-targets --target x86_64-pc-windows-msvc` passes with a stand-in for the C compiler, because the Windows SDK is not here.
- The 940 test programs of the workspace, run three to five at a time: 12,464 tests passed in the first run. 17 programs failed. 16 of them compare with other tools that were missing here or had another version (knip, Prettier, ripgrep, oxlint, ruff); with the versions that CI installs they pass. The last, `signals_heard`, was right about a new test of `install.sh` and passes since that was fixed. The doc tests pass, without the crates that CI leaves out too.
- As a user that is not root: the 38 test programs that take a permission away, `honest_files` among them, and the five of this branch. All pass.
- No file under `src` or `crates` changed, so no command needs more instructions than before.

## Open, and only the owner can do it

- Open VSX refused 0.1.9 with "You must log in with Eclipse and sign the publisher agreement". Until that is signed the job for the extension is red after every release; the Marketplace gets the extension all the same.
- The AUR refuses the key of the release ("Permission denied (publickey)"). The public half has to be added to the account on aur.archlinux.org, or the AUR job stays red.
- Launchpad shows no log for the builds of 0.1.10 that failed (amd64v3 and amd64 on 26.04, arm64 on 27.04). "Retry" on the page of the build is the way out when the new job reports such a build for 0.2.0.
- The job "Packages and manifests" of `release.yml` now needs `APK_RSA_KEY` beside `PACKAGES_GPG_KEY`. `site.yml` already reads both in a job without an environment, so they are secrets of the repository and reach this job too. The list of secrets could not be read from here.

## Open

- `install.sh` was not run on macOS, and `install.ps1` not on Windows and not with Windows PowerShell 5.1. Its tests run in PowerShell 7.4 on Linux here and in CI on Windows.
- `install.ps1` writes the user PATH back with `%NAME%` parts expanded, and it shows the plain Windows error when rasp.exe is running while it is replaced.
- `gh release upload --clobber` deletes `SHA256SUMS` for a moment while the packages job replaces it. An install in that second ends with "could not download SHA256SUMS". When the upload fails there, run the whole Release workflow again, not only the failed job.
- The six signed packages that `site.yml` attaches are not in `SHA256SUMS`; the signature is their check.
- The image for arm64 is built but never started in CI.
- The daily install check still counts WinGet, Chocolatey, AUR, Snap, PPA and conda-forge as "not published yet" when they stay behind. The release itself now fails for those that it pushes to.

## The release notes must say

- `install.sh` and `install.ps1` end with the reason when a download stands still or is broken, and keep the rasp that was there.
- `install.sh` runs only when all of it has arrived.
- `install.ps1` starts the new rasp.exe before it replaces the old one.
- The `.rpm` and `.apk` files of a release are signed, so `rpm -i` on Fedora 45 takes them after `sudo rpm --import https://rasp.pulkit.page/rpm/rasp.asc`.

READY 9ec84203c41f849bcbafdf10c4fe139c33c0c2ce
