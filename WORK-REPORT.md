# Work report: the release itself, repaired (PKR10)

Base: `wip-settings-with-all-reviews` at 943f87ce, which `settings-with-all-reviews` carries too. The 20 commits of `packages-battle-5` moved onto it without a conflict, and four repairs for the points P1 to P4 of an independent reader follow. Nothing was published and no workflow was started.

**The branch `packages-repaired` holds the same commits as `packages-repaired-10`.** The order names both.

## The base is red, in files that this branch does not touch

Found while checking, all there at 943f87ce. They belong to other areas, so nothing was changed here:

- **rasp does not compile for Windows.** `has_told_that_it_waits` in `src/skipped.rs:720` is used only by the daemon of Unix, and unused code is an error. `#[cfg(unix)]` above it is enough: with that line, and only for the check, all targets pass for Windows.
- **clippy has six findings**: `src/fmt/biome/kept.rs` lines 177, 189 and 241, `src/workspaces/far/manifests.rs` lines 172 and 176, `tests/pipeline_far.rs` line 2893.
- **`signals_heard` fails**: the test in `tests/config_migrate.rs` that sends `-INT` (line 1289) does not call `signals::are_heard()` first.
- **`html_and_json_rules` fails**: `a_comment_and_a_reference_in_the_style_of_a_drawing_are_those_of_xml` (line 783) wants the finding in column 13 (`a.html:2:13`), and the program of the base alone says column 14, the place of the unit in `2pixels`.

## The four points of the reader

Each was proven first and is one commit.

| Point                                            | Proven                                                                                                                                                                             | Now                                                                                                                                                                                                                                                                                                            | Test that fails without it                                                                                                                                                                       |
| ------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| P1: Launchpad delays other channels              | `release.yml` calls `ppa.yml`, whose last job waited up to 170 minutes; `site.yml` and `vscode-publish.yml` start when Release completes.                                          | The upload starts the workflow "Launchpad check" (`ppa-check.yml`) with the number of its run and ends. The check takes the source packages of that run and ends red as before. If it cannot be started, the upload job is red. Only the job that starts it has `actions: write`.                              | `a_release_ends_without_waiting_for_launchpad`, `an_upload_to_launchpad_starts_the_check_of_its_builds`, `a_called_workflow_asks_for_no_more_than_its_caller_grants` in `tests/release_steps.rs` |
| P2: a missing doctor index blocks its own repair | `doctor.mjs` ended with 1 on a 404 and had no way around it.                                                                                                                       | `site.yml` has the input `allow_missing_doctor_index` for a run that is started by hand, off by default. Every other answer than 404, and an index with a pack that the build lacks, still fail. `site-from-ci.sh` takes such a run, as it asks for the newest run of the commit on main, whatever started it. | `allows a missing index for one run, and nothing else` in `site/tooling/doctor.test.mjs`, `the_site_is_built_without_a_published_doctor_index_only_when_asked`                                   |
| P3: built counted as published                   | The old script ended with 0 for a package that is built and still pending in the archive. It also read only the first page of each answer and missed a failed build on the second. | `check-ppa.py` also asks for the published packages and waits for amd64 and arm64 in the right series. Of a variant such as amd64v3 only the build has to succeed. Every page is read.                                                                                                                         | four of the six new tests in `scripts/test_check_ppa.py` fail on the old script, the other two guard the new one                                                                                 |
| P4: an older rasp on PATH                        | With an older rasp first on PATH both installers said "Installed" and nothing else, and the old one still started.                                                                 | Both name the rasp that PATH finds when it is another program, with its version, and say how to remove it: with the command of Homebrew, npm, cargo, Chocolatey, Scoop or WinGet when its files show where it came from. The install still succeeds.                                                           | four new tests in `tests/install_sh.rs` and seven in `tests/install_ps1.rs`, two new checks in `scripts/test-install-sh.sh`                                                                      |

Other long waits in `release.yml`: the Snap job sleeps 9.5 minutes at most, which is not comparable. The crates.io job can take two hours when a release has many crates that crates.io has never seen, but it publishes and does not wait for a check; 0.2.0 has one such crate.

## Release workflows: steps that could fail silently or end green without their work

Each row is one commit with a test or a live check that failed on the old files.

| What was wrong                                                                                                                                                                                                 | What says so now                                                                                                                    | Proof                                                                                                                                                                                                          |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The PPA job ended green when the upload was taken. Launchpad built nothing afterwards for some packages and nobody was told.                                                                                   | `scripts/check-ppa.py` and the workflow "Launchpad check" wait for every build and for its publication (P1 and P3 above).           | Live: revision 1 of 0.1.10 has "Failed to build" for amd64 and amd64v3 on 26.04, revision 2 for arm64 on 27.04. Both runs were green; the check ends with 1 for both. 14 tests in `scripts/test_check_ppa.py`. |
| crates.io, npm, Docker Hub, WinGet, Chocolatey, AUR, Snap, PPA, Open VSX, tap, bucket and pin were skipped with a green job when their secret was missing.                                                     | Each job ends with an error that names the secret. Docker Hub is asked for the image after the push.                                | `a_channel_without_its_secret_fails_its_job`, `an_image_on_docker_hub_passes_its_check`, `a_release_that_chocolatey_was_not_given_fails_its_job`                                                               |
| The VS Code extension was skipped whenever any other channel of the release failed. The AUR job has always failed, so neither store has 0.1.10; the Marketplace has 0.1.9 because the job was started by hand. | `vscode-publish.yml` asks whether the release is published, not whether the whole run was green.                                    | `tests/release_steps.rs`                                                                                                                                                                                       |
| A Snap upload counted as a release.                                                                                                                                                                            | `snap.yml` asks the store for the version it serves, for amd64 and arm64.                                                           | Live: finds 0.1.10 for both.                                                                                                                                                                                   |
| A failed download of the signed packages made `site.yml` sign and publish new ones in place of published files.                                                                                                | The step ends with an error.                                                                                                        | `tests/release_steps.rs`                                                                                                                                                                                       |
| The site kept the package repositories of the release before without a word.                                                                                                                                   | An error after a release, a warning otherwise, and `site-from-ci.sh` compares the version in the apt index with the latest release. | `tests/release_steps.rs`                                                                                                                                                                                       |
| `fetch-binaries.sh` unpacked every archive it found, also one that `SHA256SUMS` does not name.                                                                                                                 | It takes the five named archives only.                                                                                              | `tests/release_steps.rs`                                                                                                                                                                                       |
| Any answer with "409" in it counted as "Chocolatey has this version".                                                                                                                                          | Only the status 409.                                                                                                                | `tests/release_steps.rs`                                                                                                                                                                                       |
| The daily install check skipped an old Scoop bucket as "not published yet".                                                                                                                                    | It fails.                                                                                                                           | self-test of `install-check.py`                                                                                                                                                                                |
| The site was built without the doctor packs when they were gone.                                                                                                                                               | The build fails.                                                                                                                    | `site/tooling/doctor.test.mjs`                                                                                                                                                                                 |
| The Ubuntu source archive differed from build to build, so a second upload of the same version was refused.                                                                                                    | Same bytes every time.                                                                                                              | 0.1.10 rebuilt unpacks to the sum of the file on Launchpad; `sources_that_are_built_again_later_are_the_same`                                                                                                  |
| `rasp-x86_64.rpm` and `.apk` of a release had no signature, although RELEASING.md called them signed. rpm 6 refuses such a file: `rpm -i` of 0.1.10 on Fedora 45 says "does not verify: no signature".         | The release signs them with the keys of the repositories and fails when a key is missing.                                           | The signed package installs on Fedora 45 after `rpm --import`; `the_packages_of_a_release_are_built_with_the_signing_keys`                                                                                     |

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

All on the last commit, on Linux:

- The whole test suite of rasp-cli: 9,759 tests in 820 programs, 9,757 passed, 33 skipped (they need a switch or another system), **2 failed**. Both fail the same way on the base without these commits (see the next list).
- The tests of the crates below `crates/` are not touched by these commits. On the base 3,001 of 3,001 passed, and the crates are identical here.
- `tests/install_sh.rs` 13, `tests/install_ps1.rs` 13 (PowerShell 7.4), `tests/release_steps.rs` 31, `tests/release_channels.rs` 4 and `tests/honest_files.rs` 34: all passed as root, and once more as a user that is not root.
- `scripts/test-install-sh.sh`: 85 passed, 0 failed. `scripts/test_check_ppa.py`: 14 of 14. `site/tooling/doctor.test.mjs`: 18 of 18. actionlint: nothing found.
- The eleven new installer tests fail with the installers of the base.
- `cargo fmt --all --check`, `rasp fmt --check` and `rasp --deny-warnings`: nothing found.
- No command of rasp changed: the commits touch scripts, workflows, tests and documents only, so no instruction was counted.

Faults of the base that these tests showed. They are not repaired here, because they lie in the area of others:

1. The base does not compile for Windows: `has_told_that_it_waits` in `src/skipped.rs` line 720 is used on Unix only and needs `#[cfg(unix)]`. With that one line `cargo check --all-targets --target x86_64-pc-windows-msvc` passes here.
2. Clippy finds six things in files that these commits do not touch: `src/fmt/biome/kept.rs` 177, 189 and 241, `src/workspaces/far/manifests.rs` 172 and 176, `tests/pipeline_far.rs` 2893. The files of these commits are clean.
3. `signals_heard::every_test_program_that_sends_a_signal_can_do_so_in_the_background` fails: `tests/config_migrate.rs` has to call `signals::are_heard()`.
4. `html_and_json_rules::a_comment_and_a_reference_in_the_style_of_a_drawing_are_those_of_xml` fails: it expects the finding at 2:13 and gets it at 2:14.

## Open, and only the owner can do it

- Open VSX refused 0.1.9 with "You must log in with Eclipse and sign the publisher agreement". Until that is signed the job for the extension is red after every release; the Marketplace gets the extension all the same.
- The AUR refuses the key of the release ("Permission denied (publickey)"). The public half has to be added to the account on aur.archlinux.org, or the AUR job stays red.
- Launchpad shows no log for the builds of 0.1.10 that failed (amd64v3 and amd64 on 26.04, arm64 on 27.04). "Retry" on the page of the build is the way out when the new job reports such a build for 0.2.0.
- The job "Packages and manifests" of `release.yml` now needs `APK_RSA_KEY` beside `PACKAGES_GPG_KEY`. `site.yml` already reads both in a job without an environment, so they are secrets of the repository and reach this job too. The list of secrets could not be read from here.

## Open

- **P3 was never run against Launchpad itself**: api.launchpad.net cannot be reached from here, so the question for the published packages is written from the documentation of its API as remembered. Before the release, run `python3 scripts/check-ppa.py <folder with the source packages of 0.1.10>` once. A wrong question ends red after 150 minutes ("Launchpad did not answer"), never green.
- `ppa-check.yml` has to be on `main` before the tag is pushed, because it is started from there. Otherwise the job "Start the check of the builds on Launchpad" fails.
- The Release run can now be green while the Launchpad check still waits or fails. RELEASING.md says to look at both.
- install.ps1 still puts its folder at the end of the user PATH. It warns and changes no order. Only the first other rasp is named; a second one shows up at the next install.

- `install.sh` was not run on macOS, and `install.ps1` not on Windows and not with Windows PowerShell 5.1. Its tests run in PowerShell 7.4 on Linux here and in CI on Windows.
- `install.ps1` writes the user PATH back with `%NAME%` parts expanded, and it shows the plain Windows error when rasp.exe is running while it is replaced.
- `gh release upload --clobber` deletes `SHA256SUMS` for a moment while the packages job replaces it. An install in that second ends with "could not download SHA256SUMS". When the upload fails there, run the whole Release workflow again, not only the failed job.
- The six signed packages that `site.yml` attaches are not in `SHA256SUMS`; the signature is their check.
- The image for arm64 is built but never started in CI.
- The daily install check still counts WinGet, Chocolatey, AUR, Snap, PPA and conda-forge as "not published yet" when they stay behind. The release itself now fails for those that it pushes to.

## The release notes must say

- `install.sh` and `install.ps1` end with the reason when a download stands still or is broken, and keep the rasp that was there.
- `install.sh` runs only when all of it has arrived.
- Both installers name another rasp that comes first on PATH and say how to remove it.
- `install.ps1` starts the new rasp.exe before it replaces the old one.
- The `.rpm` and `.apk` files of a release are signed, so `rpm -i` on Fedora 45 takes them after `sudo rpm --import https://rasp.pulkit.page/rpm/rasp.asc`.

READY 7cb3e493549e12bd6bfeb241dc3995dd0ebe7e39
