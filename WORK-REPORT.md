# Rehearsal of the channels that no rehearsal had tried (CHN)

Branch `channels-rehearsal`: land-68 without its report (fa5f22dcb, which holds main at ca7944cbe and release-ready), and four commits. Nothing was published, no workflow started, no login used. While land-68 is not on main, the branch also shows its commits against main. The four commits touch only `.github/workflows/release.yml`, `packaging/scoop/rasp.json`, `RELEASING.md`, `README.md`, `site/src/data/install.ts` and the new `tests/release_channels.rs`.

**The files of 0.1.7 for all nine channels are right, except that Scoop could not see new versions.** Homebrew, Chocolatey, `cargo install`, `cargo binstall`, install.sh and install.ps1 were installed for real. The Snap was installed but could not be started here, and Scoop and WinGet themselves run only on Windows. Two faults were in the Chocolatey job of the release workflow.

## How it was done

- The version was set to 0.1.7 with `scripts/bump-version.sh` in a scratch clone. The program for Linux x86_64 was built from it. The four other programs are those of 0.1.6, packed again with `scripts/pack-archive.sh`, so nothing here says that 0.1.7 runs on macOS, Windows or arm64.
- `scripts/package.sh`, `scripts/build-snap.sh` and `scripts/publish-crates.sh` made the files, unchanged. Only `gh` was a stand-in that hands out local files.
- github.com, crates.io, index.crates.io, static.crates.io and push.chocolatey.org were a local HTTPS server with its own test certificate. The real `brew`, `cargo`, `cargo-binstall`, `choco`, `curl` and PowerShell spoke to it.
- The program was linked with thin LTO instead of fat LTO, because the fat link needed more than 10 GB beside the other builds and was ended by the system once. Sizes in this report are therefore not those of the release.

## Finish line

| Channel        | Checked by                                                                                                                                                                                                      | Result                                                             | 0.1.6 to 0.1.7                | Removal                                        |
| -------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------ | ----------------------------- | ---------------------------------------------- |
| Homebrew       | brew 7.0.22 in its own container: `style`, `readall` for every system, `audit --strict` with and without `--online`, `install`, `test`, `linkage`, `doctor`                                                     | all pass, a second install too                                     | `outdated` and `upgrade` work | nothing left                                   |
| Scoop          | the JSON schema of Scoop, before and after the fix; the pattern for the sum against the real `SHA256SUMS`                                                                                                       | pass; `checkver` was wrong, see fault 3                            | not possible on Linux         | not possible on Linux                          |
| WinGet         | the three schemas 1.12.0 for installer, locale and version; every option that `submit-winget.sh` gives to pukbot 0.3.37 against its `--help`                                                                    | pass                                                               | not possible on Linux         | not possible on Linux                          |
| Chocolatey     | choco 2.8.0: `pack`, `install`, `upgrade`, `uninstall`, `push` against a stand-in. `chocolateyinstall.ps1` in PowerShell 7.4.6 with the helpers of Chocolatey                                                   | pass; a wrong sum is refused                                       | works                         | works                                          |
| Snap           | the schema of snapcraft 9.3.0, `scripts/build-snap.sh` with the real snapcraft, install and removal with snapd 2.78                                                                                             | pass; one lint warning, `contact` is not set                       | installed over itself only    | nothing left but the snapshot that snapd keeps |
| crates.io      | `cargo package --workspace`; `cargo publish --dry-run --locked` for each of the 28 crates in the order of the script; `scripts/publish-crates.sh` against a stand-in that held only the crates published before | 28 of 28, exit 0                                                   | -                             | -                                              |
| cargo install  | cargo 1.101.0 from the stand-in, with and without `--locked`, as a debug build                                                                                                                                  | prints `rasp 0.1.7`; a second run changes nothing                  | -                             | `cargo uninstall` works                        |
| cargo binstall | cargo-binstall 1.31.0, on Linux x86_64 for real, four other targets as a dry run                                                                                                                                | finds the right file for all five archives                         | works                         | `cargo uninstall` works                        |
| install.sh     | sh and curl against the stand-in: 0.1.6, latest, again, a wrong sum, a missing version                                                                                                                          | works; a failure keeps the old rasp; PATH is written once          | works                         | -                                              |
| install.ps1    | PowerShell 7.4.6: fresh, 0.1.6, `v0.1.7`, a missing version                                                                                                                                                     | works; a failure ends with 1, keeps the old rasp, leaves no folder | works                         | -                                              |

Some limits of these runs:

- choco on Linux skips PowerShell scripts and shims, so the package was installed by choco and its script was run on its own. For that, the helpers of Chocolatey were changed in my copy: paths of Windows and the programs `checksum.exe` and `7z.exe` had stand-ins.
- `cargo binstall` for Windows on arm64 finds nothing, because the release has no such archive. It then goes on with `cargo install`, its normal way.
- Homebrew 7 trusts a formula that is named in full, `pulkitxm/tap/rasp`, as the README does. It refuses the short name `rasp` from a tap that is not trusted.

### Notices

`THIRD-PARTY-LICENSES.txt` and `LICENSE` are in the formula's install, the Chocolatey package, the snap, the archives and the crate `rasp-cli`, and every one of the 28 crates has a `LICENSE`. The Scoop, WinGet, binstall, install.sh and install.ps1 routes use the archives, which hold both; install.sh, install.ps1 and binstall put only the program in place. `rasp licenses` prints the same text from the program itself. `scripts/licenses.py --check` ends with 0 on the branch and on the copy with 0.1.7, so the list is complete.

## The workflows, step by step

| Case                                                             | What happens                                                                                     |
| ---------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| crates.io answers 503 half way                                   | the job fails. The next run skips what is there and goes on. 28 crates, none twice, none missing |
| crates.io limits new crates (429)                                | the script waits as long as the answer says and goes on                                          |
| crates.io has all 28                                             | every crate "is on crates.io", exit 0                                                            |
| crates.io is down after everything was published                 | exit 1, nothing is published twice                                                               |
| Chocolatey has the version (409)                                 | "already exists", the job passes                                                                 |
| Chocolatey refuses the key or a version in moderation (403)      | **was green**, fails now, fault 2                                                                |
| Chocolatey is down (500, 503), or refuses the package (400, 401) | the job fails                                                                                    |
| the program does not run on Windows                              | **was pushed**, not any more, fault 1                                                            |
| the secret of Chocolatey or Snap is missing                      | the job says that it skips, and passes                                                           |

The other jobs (release, npm, PyPI, images, AUR, WinGet, Homebrew, signed repositories) were done half way and run again by release-ready. Their tests, `release_steps` and `release_follow_up`, pass here.

## Faults and fixes

Each is one commit. The first three have a test in `tests/release_channels.rs` that fails without the fix.

|     | Fault                                                                                                                                                      | How it showed                                                                                                                               | Fix                                                                        |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| 1   | The Chocolatey job pushed a package whose program does not run. PowerShell does not stop when a program fails                                              | the step run with a `rasp.exe` that ends with 1: pushed, exit 0                                                                             | stops before the push                                                      |
| 2   | The Chocolatey job was green when the push was refused with 403. A wrong key looked like a success, and the version was left out without anybody seeing it | real `choco push` against 403: exit 0                                                                                                       | fails and says what to do. `RELEASING.md` says so too                      |
| 3   | Scoop never found a new version. `"checkver": "github"` reads the repository from `homepage`, which is the site                                            | `homepage` is `https://rasp.pulkit.page`; the wiki of Scoop says that this form needs a GitHub homepage. Scoop's own `checkver` was not run | names the repository                                                       |
| 4   | The README and the site said "coming soon" for Chocolatey, but 0.1.2, 0.1.5 and 0.1.6 are approved there                                                   | the registry                                                                                                                                | says `choco install rasp`. No test, because it is about a registry outside |

| Numbers                                                  | Before    | After         |
| -------------------------------------------------------- | --------- | ------------- |
| Outcome of the Chocolatey step with a program that fails | pushed, 0 | not pushed, 1 |
| Outcome with 403                                         | 0         | 1             |
| Outcomes with 201, 409, 503                              | 0, 0, 1   | 0, 0, 1       |
| Tests in `tests/release_channels.rs` that pass           | 0 of 3    | 3 of 3        |

## Choices

- The branch starts from land-68, not from main, because the brief asks to build on release-ready and that work is in land-68. When land-68 is on main, only the four commits are left.
- Every 403 of Chocolatey fails the job, also the one for "an earlier version is still in moderation". The two cannot be told apart safely, and a red job that can be run again is better than a version that is missing unseen.
- The Chocolatey step does not compare the version that the program prints. A program of the wrong version would still be pushed. It takes a wrong archive in the release, which the sums and `release-smoke.sh` catch before.

## For the owner

- The snap has no `network` plug, so under strict confinement rasp may not be able to download its managed tools. No command could show it here, so it was left. Try it before the name `rasp` is registered. `SNAPCRAFT_STORE_CREDENTIALS` is not set, so 0.1.7 skips Snap.
- 0.1.7 is refused by Chocolatey as long as an earlier version waits in moderation. None waits now.

## Checks

On Linux x86_64 with 4 cores, on the commit before this report. main was still at ca7944cbe at the end, so there was nothing to merge.

| Check                                                                                                                                                                                     | Result                                                                                                      |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| The whole workspace with `cargo nextest run --workspace` and the profile of CI, the vendored crates too, with the official tools installed by the steps of `.github/actions/parity-tools` | 9174 of 9175 pass, 13 are marked `#[ignore]`. The one that failed passes with the repaired `dnf`, see below |
| Doc tests of the workspace without the vendored crates                                                                                                                                    | pass                                                                                                        |
| `tests/release_channels.rs`, 30 times, 5 at once beside the whole suite (load 14)                                                                                                         | 30 of 30                                                                                                    |
| `tests/release_channels.rs` with the old `release.yml` and `rasp.json`                                                                                                                    | 3 of 3 fail                                                                                                 |
| As a user that is not root: `honest_files` and 37 more test programs that take a permission away or belong to this area, the unit tests of rasp (1303) and of `rasp-write` (47)           | pass                                                                                                        |
| `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, the two clippy commands of CI                                                                                     | clean                                                                                                       |
| `cargo check --all-targets --target x86_64-pc-windows-msvc`, with the stand-in for the C compiler from `scripts/clippy-elsewhere.py`                                                      | exit 0                                                                                                      |
| `rasp check --deny-warnings` and `rasp fmt --check` on the changed files, actionlint on every workflow, typos, `licenses.py --check`, `check-version.sh`                                  | pass                                                                                                        |
| `release-smoke.sh` with the program of 0.1.7                                                                                                                                              | 10 of 10                                                                                                    |

`scripts/bench.py count` was not run: the four commits change no source, no dependency and no build file of the program, so every command needs the same instructions as before.

`cargo test --workspace --no-fail-fast` was replaced by nextest, as in CI. It runs the same tests, each in its own process.

### Every test that failed, and why

| Test                                                                                                                                                                     | Why                                                                                                                                                                    |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `docker::rules::options::tests::the_installed_programs_name_the_same_options` in `rasp-ci`                                                                               | the container puts its own Python before that of the system, and `dnf` does not start with it. With a script that starts `dnf` with the Python of the system it passes |
| all of `daemon`, only as the other user                                                                                                                                  | the folder `target/tmp` belonged to root. 32 of 32 pass once it is open                                                                                                |
| `hard_links::every_later_run_names_a_kept_copy_of_an_old_text` and `rust_unchecked::a_finding_in_included_documentation_is_shown_with_its_crate`, only as the other user | lychee could not read the certificates of the container below `/root`. Both pass with a readable copy                                                                  |
| `rust_unchecked::rustup_installs_no_toolchain_unless_asked`, only as the other user                                                                                      | it starts the cargo below `/root`. It passes with that toolchain in reach                                                                                              |

No test failed by chance.

The two tests about Chocolatey need PowerShell and pass without checking anything where it is missing, like those of `tests/install_ps1.rs`. The machines of GitHub have it, and the 30 runs above had it. The other user did not.

## What could not be tried

- Scoop, `winget validate` and Chocolatey's shims, which run only on Windows, and everything on macOS, Windows and arm64.
- Starting rasp from the snap. This container has neither AppArmor nor the rights that snapd's launcher needs.
- `brew livecheck`, which asks the API of GitHub and met its limit.
- The Homebrew tap and the Scoop bucket as they are now. This session may read only this repository.
- The secrets of the repository, and the fat LTO of the release.

FIX READY 9b99504490aa74113fe2300513cfb9cad49e8ddd
