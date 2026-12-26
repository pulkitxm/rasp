# Rehearsal of rasp 0.1.7 (REL)

Branch `release-ready`: the base c1f7ce4673daa4e6a937c5eea334bd3651c401fd (#982), `options-honest` merged in, and 14 fixes. No workflow was started, no tag or release made, no token used. The registries, GitHub and the site were stand-ins on this machine.

**0.1.7 can be released after the steps at the end.** Three things need the owner before the tag: the crates.io token must be allowed to create nine new crates, the site has to be deployed by hand afterwards, and the AUR job fails until its key is accepted.

The packages were built from `release-ready` with the version set to 0.1.7 in a scratch copy (commit 7ae1e7739; the later commit changes only the rpm description). The binary for Linux x86_64 is new. Where a package needs the four other binaries, the published ones of 0.1.6 took their place, so nothing here says that 0.1.7 runs on macOS, Windows or arm64. The CI of #982 builds and tests those.

## What was tried

"Used" means: `--version`, `fmt --check`, `fmt`, `lint`, `check` with and without findings, `check --fix`, `watch` with a file saved meanwhile, the completions of `rasp grep --generate` for bash, zsh, fish and PowerShell, the man page, and the daemon. Then the package was removed, and the whole disk and all processes were searched for rasp.

### Packages

| Package                                                | System                                                                          | 0.1.6 to 0.1.7            | Used                                         | Removed                                                      |
| ------------------------------------------------------ | ------------------------------------------------------------------------------- | ------------------------- | -------------------------------------------- | ------------------------------------------------------------ |
| deb                                                    | Debian 13, Ubuntu 22.04                                                         | works                     | works                                        | nothing left                                                 |
| rpm                                                    | Fedora, Rocky 9, openSUSE Leap 15.6                                             | works                     | works                                        | the empty folder `/usr/share/licenses/rasp` stayed; repaired |
| apk                                                    | Alpine                                                                          | works                     | works                                        | nothing left                                                 |
| pacman                                                 | Arch                                                                            | works                     | works                                        | nothing left                                                 |
| apt repository, signed with a test key                 | Debian, Ubuntu 22.04 and 24.04                                                  | works on Debian           | installs                                     | works                                                        |
| rpm repository, signed                                 | Fedora, Rocky 9, openSUSE                                                       | works on Fedora           | installs                                     | works                                                        |
| apk repository, signed                                 | Alpine                                                                          | works                     | installs                                     | works                                                        |
| pacman package with its signature                      | Arch                                                                            | -                         | installs                                     | -                                                            |
| PPA source packages                                    | Ubuntu 22.04, 24.04, 26.04, 26.10, 27.04                                        | -                         | built with debhelper, installed, `--version` | -                                                            |
| npm, global and as a dependency, from a local registry | Node 24 on Debian                                                               | works, also back to 0.1.6 | works                                        | nothing left                                                 |
| wheel with pip, uv tool, uvx                           | Python 3 on Debian                                                              | works                     | works                                        | nothing left                                                 |
| container image                                        | distroless                                                                      | -                         | works, also as another user and with `watch` | -                                                            |
| archive                                                | Debian                                                                          | works                     | works, `release-smoke.sh` 10 of 10           | -                                                            |
| crates                                                 | `cargo package --workspace`, each of the 28 crates built from its package       | -                         | works                                        | -                                                            |
| Homebrew formula, AUR recipe                           | the install steps run with Ruby and bash; `.SRCINFO` equals what makepkg prints | -                         | licenses inside                              | -                                                            |

The daemon ends by itself within 15 seconds after its program was removed or replaced. What stays after a removal is the cache of the user in `~/.cache/rasp`, as with every package manager. `rasp cache clean` and deleting that folder remove it.

Not possible here: Homebrew, Scoop, WinGet, Chocolatey and Snap themselves, and everything on macOS, Windows and arm64. Their files were rendered and looked at, and the WinGet script was run against a local git server.

### From 0.1.6 and back

A project was set up with the published 0.1.6: `rasp init`, git hooks, the settings for three agents, tasks and a pipeline, caches, and a `rasp.toml` that uses them. The binary was then replaced by 0.1.7, by 0.1.6 again and by 0.1.7 again, and all commands ran each time.

- `rasp.toml`, the git hooks and the agent settings work without a change. The agent hooks give the same answers in both versions, for all three agents. A second `rasp init --agents` rewrites two of the 18 files.
- Results are kept per version. Neither version reads or damages the cache of the other. Tasks run once again after the switch and are cached from then on.
- 0.1.6 has no daemon. A daemon of 0.1.7 that is still running when 0.1.6 or another build of 0.1.7 takes its place is not asked any more and ends by itself. `check` gives fresh results at once.
- Of 1,432 configs that 0.1.6 accepts, made from every key and kind of value in its schema, 0.1.7 refuses six. All six set something to nothing (an empty `files` in `[[overrides]]`, `[[fmt.overrides]]`, `[[schema.mappings]]` or `[[schema.rules]]`, `batch-size = 0`, `runs = 0`). The message names the key, and the notes list them. A seventh, `files = []` in `[[custom]]`, meant "every file" in 0.1.6 and is accepted again.
- The way back needs one thing: tables and keys that are new in 0.1.7 have to go out of `rasp.toml`, because 0.1.6 refuses what it does not know.

### install.sh

Served by a stand-in for github.com with the real files of 0.1.6 and the new 0.1.7.

| Case                                                  | Debian                 | Alpine     | Fedora     | Arch       | CentOS 7 (glibc 2.17, curl 7.29) |
| ----------------------------------------------------- | ---------------------- | ---------- | ---------- | ---------- | -------------------------------- |
| fresh, again, 0.1.6 to 0.1.7, back and forth          | works                  | works      | works      | works      | failed before, works now         |
| home not writable, or missing                         | says so, 1             | says so, 1 | says so, 1 | says so, 1 | says so, 1                       |
| `HOME` not set                                        | the shell says so      | the same   | the same   | the same   | the same                         |
| `RASP_INSTALL_DIR` without a usable home              | works                  | works      | works      | works      | works                            |
| no curl (also when only wget is there), no tar, no xz | names the program now  | the same   | the same   | the same   | the same                         |
| too little room on the disk                           | keeps the old rasp now | the same   | the same   | the same   | the same                         |

On Debian also a download that is corrupt, cut short, missing (404), cut once and refused once with 500: the installed rasp stays, nothing is left behind, and the last two succeed after a new try. `scripts/test-install-sh.sh`: 83 of 83 with sh, bash, zsh and fish.

wget is never used: without curl the script says "install curl first".

### install.ps1

PowerShell 7.4 on Linux: fresh, again, `0.1.6` and `v0.1.6`, `RASP_NO_MODIFY_PATH`, a version that does not exist, an x86 processor, a folder that cannot be made, and a download that is corrupt, cut or missing. All right: a failure keeps the old `rasp.exe`, leaves no temporary folder and ends with 1. One answer of 500 is not tried again, the message says so. The PATH of the user and a `rasp.exe` that is running can only be tried on Windows.

## Faults and fixes

Each is one commit with a test that fails without it (`tests/install_sh.rs`, `tests/release_steps.rs`, `tests/honest_options.rs`).

| Fault                                                                                                                                            | How it showed                               | Fix                                                                                              |
| ------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| install.sh failed on CentOS 7 and every curl before 7.52, which do not know `--retry-connrefused`                                                | exit 2 from curl                            | asks curl first                                                                                  |
| install.sh without curl, tar or xz ended in an unclear message                                                                                   | "curl: not found" after "Downloading"       | names the missing program                                                                        |
| install.sh wrote over the installed rasp; a full disk left a broken one                                                                          | half a file                                 | writes beside it, runs it, then renames                                                          |
| The release job took a draft for a finished release: a refused upload whose draft could not be deleted ended with "passed" and nothing published | the real gh 2.89 against a local GitHub API | reads whether it is a draft and what it holds, and finishes it                                   |
| Packages built again in a second run did not match `SHA256SUMS`                                                                                  | sums differ                                 | writes the sums anew                                                                             |
| A second run of site.yml stopped at the signed packages that were there                                                                          | "already exists"                            | replaces them                                                                                    |
| The PyPI job was green when PyPI refused the upload                                                                                              | `continue-on-error`                         | fails                                                                                            |
| The summary named images as pushed before they were                                                                                              | read and run                                | after the push                                                                                   |
| published.yml was green when the apt, rpm and apk repositories were gone                                                                         | a "probe" that only warns                   | fails                                                                                            |
| verify-install.sh ended with 0 when crates.io, npm, PyPI, GHCR or Docker Hub lacked the version                                                  | "not published yet"                         | fails                                                                                            |
| The WinGet job could not be run again after a failure half way                                                                                   | "branch exists", "nothing to commit"        | goes on where it stopped                                                                         |
| `files = []` in `[[custom]]` was refused, 0.1.6 took it for every file                                                                           | exit 2 after the upgrade                    | accepted; a row of an existing test asked for the refusal and now asks for that of an empty glob |
| The rpm left the empty folder of its licenses                                                                                                    | `rpm -e`                                    | the package owns it                                                                              |
| Nothing told how to go on after a failed job                                                                                                     | RELEASING.md                                | a paragraph                                                                                      |

Tried and right without a change: `publish-crates.sh` stopped half way and run again (28 crates, none twice, it waits for the limit on new crates), `publish-npm.sh` stopped after the first package and run again, `publish-aur.sh` twice, `release-follow-up.yml`, `bump-version.sh`, `check-version.sh`, all signing scripts.

### Left as it is

- When the login to Docker Hub fails, the image does not reach GHCR either. The job is red and can be run again.
- The install check can fail for Homebrew in the first minutes, because raw.githubusercontent.com keeps files for 5 minutes.
- Running the image job of an older tag again moves `:latest` back. RELEASING.md says so now.
- `pacman -Qkk rasp` can say that the time of three files differs, because nfpm rounds it in one place and cuts it in the other. Contents and rights are right.
- On Linux x86_64 the archive grows from 20.6 to 30.0 MB and the program from 79 to 110 MB. It stays far below the limits of PyPI (100 MB) and crates.io (10 MB for one crate, the largest has 3.5 MB).

## Checks

On Linux x86_64 with 4 cores, on the pushed commit.

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, actionlint on all workflows: clean.
- `cargo check --all-targets --target x86_64-pc-windows-msvc` with the stand-in for the C compiler from `scripts/clippy-elsewhere.py`: passes.
- `cargo test --workspace --no-fail-fast`: 8,858 passed, 97 failed, 13 ignored. All 97 are in 16 test programs that compare with knip, vulture, Prettier, ripgrep, fd, oxlint and ruff, which this machine lacked or had in another version. With the versions of CI installed, these 16 programs pass: 153 of 153.
- As a user that is not root: `tests/honest_files.rs` and 30 more test programs that take a permission away, and the three with new tests. All pass but `rustup_installs_no_toolchain_unless_asked` in `tests/rust_unchecked.rs`, which starts the cargo below /root. It passes as root.
- The test programs with new tests, 30 times each, 10 at once on 4 cores: 90 of 90. `tests/install_ps1.rs` (from `options-honest`), 90 times inside the PowerShell container: 89 passed. In one run PowerShell itself ended with "Stack overflow." while ten ran at once. It did not happen again in 60 runs.
- `scripts/bench.py count --limit 3` against a build of the base, set up as in CI: no command needs more than 0.2% more instructions, the program grows by 0.1%.
- `rasp check --deny-warnings` and `rasp fmt --check` on the repository: pass.
- The branch merges without a conflict with main at 027838e27 and with `train-ci-parts` at 4773365a8.

### Not checked

- macOS, Windows and arm64, and the package managers that run only there.
- Whether the secrets of the repository are there and valid. This session may not read them.
- The state of the Homebrew tap and the Scoop bucket: GitHub refused this session access to them.
- The deploy to Cloudflare.

## Notes of the release

rasp 0.1.7 changes files more carefully, says when it did not check something, and brings a local CI, a watch mode and a language server. Your `rasp.toml`, hooks, agent files and cache from 0.1.6 go on working; read "What you may have to change" before you update a CI job.

### New

- **Local CI.** `rasp ci` runs the CI of your project on your machine. `rasp ci import` reads the checks from GitHub Actions, GitLab, make, just, Task or npm scripts, and `rasp hooks install --local-ci` runs them before every push. The GitHub Action can skip a pipeline that already passed on your machine (`trust-local`, off by default).
- **Watch.** `rasp watch` checks after every save what changed and what depends on it. `--fix` applies the safe fixes, `--fmt` formats.
- **Editors.** `rasp lsp` is a language server: findings, formatting and fixes as you type.
- **Faster repeated checks.** On macOS and Linux a background process keeps the last answer of `rasp check` for projects where a check takes 60 ms or longer. It ends after 30 minutes without a run, and never runs in CI. `rasp daemon stop` ends it, `[daemon] enabled = false` or `RASP_NO_DAEMON=1` turns it off.
- **Strict runs.** `--strict` for `check`, `lint`, `fmt` and `spell` exits with 2 when a file that should have been checked was not. `strict = true` in `rasp.toml` and `RASP_STRICT=1` do the same.
- **More languages without a toolchain.** C, C++, Rust, Swift, Ruby, Dart, Terraform and Protocol Buffers are formatted by rasp itself. The rules of hadolint, actionlint, tflint, buf, RuboCop and SwiftLint are built in, so linting these files downloads nothing.
- **SQL without a config.** rasp takes the dialect that the project and the file show, and says which one it took. `[sql] dialect` sets it.
- `rasp fmt --ignore-unknown` leaves out named files that have no formatter, `rasp fmt --range-start` and `--range-end` format a part of a file, `rasp schema validate --staged` checks what is staged, `rasp audit web --fix` fixes what it can in the source, and `rasp licenses` prints the licenses of everything in rasp.
- `[fix] include` names kinds of files, such as migrations, that `--fix` and `fmt` leave alone otherwise.
- `rasp fmt` on a formatted project needs 87% fewer instructions than in 0.1.6, `rasp lint` on one file 76% fewer.

### What you may have to change

**CI jobs can fail where 0.1.6 passed without a word.**

| What rasp meets                                                               |         0.1.6 |        0.1.7 |
| ----------------------------------------------------------------------------- | ------------: | -----------: |
| `fmt`: a database migration that is not formatted                             | formats it, 0 | leaves it, 1 |
| `fmt`: a file from a checksum list such as `SHA256SUMS` that is not formatted | formats it, 0 | leaves it, 1 |
| `fmt`: Python that would no longer parse                                      |  writes it, 0 | leaves it, 2 |
| `fmt --check`: SQL that no dialect can read, or a file that is not UTF-8      |             0 |            2 |
| `fmt`: a named file without a formatter, unless `--ignore-unknown` is given   |             0 |            2 |
| `lint`: SQL that no dialect can read, or JavaScript that is not UTF-8         |             1 |            2 |
| `lint`: a program that the project needs, such as Java or Go, is missing      |             0 |            2 |
| `spell --fix`: a wrong word in a name or a string is left                     | renames it, 0 | leaves it, 1 |
| `check`: conflict markers in a file that is not UTF-8                         |             0 |            1 |
| `check`, `lint`, `spell`: a folder that cannot be read                        |             0 |            2 |

- The GitHub Action is strict now: a file that was not checked fails the job. `strict: false` turns that off.
- To format migrations anyway, set `include = ["migrations"]` under `[fix]`.
- To do without a tool that is not installed, turn it off: `ktlint = "off"` under `[rules]`, `off = ["ktlint"]` under `[fmt]`.
- Folders named `third_party` or `3rdparty`, in any spelling, are left out by every command, also by the search for secrets. `vendored = true` under `[files]` brings them back.
- `rasp.toml` refuses more values that never had an effect: an empty `files` list in `[[overrides]]`, `[[fmt.overrides]]`, `[[schema.mappings]]` and `[[schema.rules]]`, `batch-size = 0`, `runs = 0`, and names of rules and engines that rasp does not know. The message names the key; take it out.
- Options are refused the same way: unknown names in `rasp deadcode --include` and `-W`, an unknown language in `rasp loc --types`, a range together with more than one file.
- `rasp fmt --check --output-format json` prints an object with `diagnostics` and `skipped`, no longer a bare list.
- Variables such as `RASP_OFFLINE` and `RASP_NO_CACHE` are off when they are empty, `0`, `false`, `no` or `off`.
- If you go back to 0.1.6, take the tables and keys that are new in 0.1.7 out of `rasp.toml`, since 0.1.6 refuses them.

### Faults repaired

- `rasp fmt` rewrote database migrations and files listed in a checksum file, and wrote minified JavaScript and CSS out over thousands of lines.
- `rasp fmt` could write Python that no longer parses, also in Markdown. It keeps your file now and names it.
- `rasp check --fix` removed blanks at the end of lines inside strings.
- `rasp spell --fix` renamed variables. It corrects comments and prose only.
- SQL is compared before and after every fix, so that a fix never changes what a statement means.
- Files were called clean although their linter or formatter was not installed, could not start or could not read them.
- `rasp fmt` and `rasp lint` lost files when the system allowed too few threads, open files or too little memory.
- A file with more than one hard link stays one file when rasp writes it, and an interrupted run no longer loses an edit.
- Blanks in GraphQL text, Markdown math without an end, text between Hugo tags and in MyST directives, comments in unions and at-rules, and C macros are kept as written.
- `rasp-ignore custom/my_rule` silenced every rule on the line when the id has an underscore, and `rasp check --rule custom/<id>` checked nothing.
- `rasp fmt` with a byte range of a Python file formatted the whole file.
- install.sh works with the curl of old systems such as CentOS 7, says which program is missing, and keeps the installed rasp when the new one cannot be put in its place, for example on a full disk.
- install.ps1 takes a version with and without the `v` and reads `RASP_NO_MODIFY_PATH`.

## Steps of the release

Every command runs from the root of a clean clone. `SHA` is the full commit ID that is released.

### Before the day

1. **Merge** pull request #982 and `release-ready` into main (`release-ready` contains `options-honest`).
   Check: `git log origin/main --oneline -3` shows them, and `git merge-base --is-ancestor <last line of this file> origin/main` ends with 0 (after a squash merge compare the trees of the files instead).
2. **The crates.io token.** Nine crates have never been on crates.io: rasp-cfamily, rasp-ci, rasp-dart, rasp-infra, rasp-ruby, rasp-ruby-parser, rasp-rustfmt, rasp-svelte-fmt and rasp-swift. Trusted publishing cannot create a crate, so the secret `CARGO_REGISTRY_TOKEN` has to be there, valid, and allowed to publish new crates.
   Check: on crates.io, Account Settings, API Tokens: the token has the scopes `publish-new` and `publish-update`, no list of crates that leaves these out, and no expiry before the release. A narrow token is the one thing that would leave half a release on crates.io: a version cannot be taken back.
3. **The other secrets.** `gh secret list -R pulkitxm/rasp` has to show `CARGO_REGISTRY_TOKEN`, `NPM_TOKEN` (when npm has no trusted publisher), `CHOCOLATEY_API_KEY`, `WINGET_TOKEN`, `PACKAGES_GPG_KEY`, `APK_RSA_KEY`, `DOCKERHUB_TOKEN`, `RASP_APP_PRIVATE_KEY`. AUR, Snap and the PPA are waiting for the owner (RELEASING.md, section 10). The AUR job of 0.1.6 failed for that reason and will fail again; the rest does not depend on it.
4. **The gate.** `gh workflow run gate.yml -R pulkitxm/rasp`
   Check: `gh run list -w gate.yml -R pulkitxm/rasp -L 1` says `success`. A finding that 0.1.6 had and this version has not fails it; when that is intended, add a `[[known]]` entry to `eval/gate.toml`.

### The release

5. **Version.** `scripts/bump-version.sh 0.1.7` on a new branch.
   Check: `scripts/check-version.sh v0.1.7` ends with 0, and `cargo run -- --version` prints `rasp 0.1.7`.
6. **Pull request** `Release 0.1.7`, squash merge when it is green. Merge nothing else until step 8.
   Check: CI passes on main for the merge commit: `gh run list -R pulkitxm/rasp -b main -w CI -L 1`.
7. **Tag** exactly that commit: `pukbot tag create --repo pulkitxm/rasp --target SHA v0.1.7 --json`
   Check: `git ls-remote origin refs/tags/v0.1.7` prints SHA. The Release workflow starts.
8. **Wait for the Release workflow**, about 1 hour for builds and gate, and about 1 more hour for crates.io, because every new crate after the fifth waits 10 minutes.
   Check: `gh run view <id> -R pulkitxm/rasp` shows every job but AUR as passed. Read the job summaries too: a channel without a secret says "skipped" there.
   When a job fails: "Re-run failed jobs", never "Re-run all jobs". Each job skips what is out already.
   When the builds or the gate fail, nothing is out: fix main, delete the tag and start again at step 6.
9. **The GitHub release.**
   Check: `gh release view v0.1.7 -R pulkitxm/rasp --json isDraft,assets --jq '.isDraft, (.assets|length)'` prints `false`, and `gh release download v0.1.7 -R pulkitxm/rasp -D dl && (cd dl && sha256sum -c SHA256SUMS)` says OK for every file. `gh release view -R pulkitxm/rasp --json tagName` says v0.1.7 is the latest one.
10. **The notes.** Put the text of "Notes of the release" from this file in front of the list that GitHub made: `gh release edit v0.1.7 -R pulkitxm/rasp --notes-file notes.md`
    Check: open the release page.
11. **crates.io.** Check: `for c in rasp-cli rasp-cfamily rasp-ci rasp-dart rasp-infra rasp-ruby rasp-ruby-parser rasp-rustfmt rasp-svelte-fmt rasp-swift; do curl -s -A check -o /dev/null -w "$c %{http_code}\n" https://crates.io/api/v1/crates/$c/0.1.7; done` prints 200 ten times. Then make rasp a trusted publisher for the nine new crates.
12. **npm, PyPI, images.** Check: `npm view @pulkitxm/rasp version`, `curl -s https://pypi.org/pypi/rasp-cli/json | jq -r .info.version` and `docker run --rm ghcr.io/pulkitxm/rasp:latest --version` all say 0.1.7.
13. **Homebrew and Scoop.** The follow-up job commits to both repositories.
    Check: `brew update && brew info pulkitxm/tap/rasp`, and `version` in rasp.json of pulkitxm/scoop-bucket.
14. **Pin pull request** `pin-v0.1.7`: review and squash merge it.
    Check: `.github/workflows/rasp.yml` on main uses `pulkitxm/rasp@v0.1.7`.
15. **The site with the package repositories.** Take a run of site.yml on main that started after the Release workflow ended, such as the one of step 14, download its artifact `github-pages` and deploy it to the Worker `rasp-site` with `wrangler deploy`.
    Check: `curl -s https://rasp.pulkit.page/apt/dists/stable/main/binary-amd64/Packages | grep ^Version` says `0.1.7-1`. Then `docker run --rm debian:stable-slim`, `fedora` and `alpine` with the commands of the installation page print 0.1.7. Until this step apt, dnf and apk users get 0.1.6, and the pages describe 0.1.6.
16. **Everything at once.** `scripts/verify-install.sh 0.1.7`, and the run of install-check.yml that the release started.
    Check: both pass. Homebrew can fail in the first 5 minutes, because GitHub caches the file; run it again: `gh workflow run install-check.yml -R pulkitxm/rasp -f version=v0.1.7`.
17. **WinGet and Chocolatey** wait for people. Check after a few days: the pull request on microsoft/winget-pkgs is merged, and chocolatey.org shows 0.1.7 as approved. Chocolatey refuses 0.1.7 while an older version waits; run that job again later.
18. **Clean up in the repository.** The tables "Changes after 0.1.6" of the pages can name 0.1.7, and entries of `eval/wide.toml` and `eval/gate.toml` about findings that 0.1.6 had can go.

### If 0.1.7 has to be taken back

`gh release edit v0.1.6 --latest` makes the install scripts, the action and the site use 0.1.6 again. npm: `npm dist-tag add @pulkitxm/rasp@0.1.6 latest` (and the five platform packages). PyPI and crates.io: yank. Images: push `:latest` from the 0.1.6 tag. Then deploy the site once more. Going back on a machine works without a word (see "From 0.1.6 and back").

FIX READY bdbc93d45ea80050ead293f5d08079b1fe2c7cef
