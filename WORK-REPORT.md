# Work report: release notes of 0.1.7

`RELEASE-NOTES-0.1.7.md` is finished. `CHECKED.md` holds files, commands and both outputs for each of its statements. No other file changed.

## How the finish line was reached

- Read: `git log v0.1.6..origin/train-67`, the pull requests that the squashed commits name, the draft on `landnotes-release-ready`, the table on `wip-upgrade-path`, and the notes of 0.1.5 and 0.1.6.
- Compared: the program of the release 0.1.6 with builds of `train-67` (c6fb413ef), `wip-land-68` (947a555a7), `wip-land-63` (dd8ae613e) and `wip-land-65` (b3f8c6db3).
- 51 statements, 99 cases. Each case ran in a new folder with an empty home folder, as a user that is not root, with 0.1.6 and with all four builds.
- The notes hold about 630 words, tables included.

## Choices

- The four branches do not merge without 17 conflicts, so there is no build of the whole release. Each statement was tried with the branch that brings it, and `CHECKED.md` names that branch. **Run the cases once more with the real release build before the tag.**
- `wip-land-65`, `wip-land-68` and `wip-land-63` moved during the work. The first got only a report, the second no change, the third small repairs (quoting and tests). `train-67-2` adds follow-up repairs to `train-67`. These later commits were read, not built.
- 0.1.5 and 0.1.6 have the generated list of pull requests. The task asks for groups, so only their heading and their last line are kept.
- What `wip-land-65` brings (less memory and fewer threads, late file events, closed folders) shows no difference in a case that a user would meet often, so no sentence of the notes depends on it alone.
- The builds have no link-time optimisation, to save time. For "Faster", 0.1.6 was built the same way from its tag.

## Before the release

1. Kotlin without Java comes only with `wip-land-63`. If it is not in the release, take Kotlin out of the first table, out of "Fewer programs to install" and out of "Faster", and set the time of `fmt --check` for Java to 0.49 s. The page `docs/ci#changes-after-016` still names Java as a needed program; with `wip-land-63` that is wrong.
2. `wip-land-65`, `wip-land-68` and `wip-land-63` start from an older main and lack repairs of `train-67`. A merge must keep the side of `train-67` for: links that lead out of the project, `core.fsmonitor`, a folder in `inputs`, deep nesting, Prettier configs that run code, names that do not exist, and `RASP_OFFLINE=0`. The cases `link-out`, `lint-link`, `fsmonitor`, `cache-dir-input`, `deep`, `prettier-runs`, `bad-options`, `empty-files`, `dc-workspace` and `offline-values` show each of them.
3. The last link of the notes works when the tag v0.1.7 exists.

## Faults

Found while trying statements. None is repaired here, because this branch holds only notes. The first four are the worst.

| Fault                                                                                                                                                        | 0.1.6                             | New builds                                                                       |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------- | -------------------------------------------------------------------------------- |
| `rasp lint --fix` breaks JavaScript: `f(...[], 1)` becomes `f(, 1)`, `[...x.slice(1)]` becomes `x.slice(1)`, `await 0` becomes `0`                           | the same                          | the same in all four; a repair is on `js-lint-far`                               |
| `rasp lint --fix` without a Dart SDK changes `this.name.toString()` to `name.toString()` in an enum with a constant `name`, which then calls itself for ever | did not lint Dart without the SDK | **new fault** in all four; a repair is on `dart-far`                             |
| `rasp fmt --check` under `ulimit -v 400000` refuses to start: "the limit on the address space leaves 3 MiB"                                                  | formats 20 files                  | refused in `train-67`, `wip-land-65` and `wip-land-68`; works with `wip-land-63` |
| `rasp lint --fix` without a dialect writes `UNION DISTINCT` for `UNION`, which SQLite cannot read                                                            | the same                          | the same                                                                         |
| The installer fails with a curl that does not know `--retry-connrefused`                                                                                     | works                             | fails with `train-67`, works with `wip-land-68`                                  |
| `rasp loc --types Nolang` ends with 0                                                                                                                        | the same                          | 0 with a warning; 2 with `wip-land-68`                                           |
| `rasp lint` calls a file with a NUL byte "not UTF-8 text"                                                                                                    | another text                      | wrong reason, right exit code                                                    |
| `dart = "off"` stands on no page of the documentation                                                                                                        | does not exist                    | only the message of rasp names it                                                |
| `RASP_CLANG_FORMAT`, `RASP_RUSTFMT`, `RASP_SWIFT_FORMAT` and `RASP_SWIFTLINT` are ignored without a word                                                     | the program ran                   | a warning is on `wip-upgrade-path`                                               |
| `rasp init --agents all` leaves the skill file of 0.1.6 as it was                                                                                            |                                   | a repair is on `wip-upgrade-path`                                                |

Left out of the notes because they are false or were not measured:

- "GitHub workflows and Dockerfiles need no download": the shell code in them needs ShellCheck. The notes say so.
- "opencode and Qwen agents are new": 0.1.6 has them.
- "87% and 76% fewer instructions": nobody measured it for this release.
- "Works with few open files and threads" and "the installer works with an old curl": see the table.
- "The background process makes `rasp check` faster": 39 ms against 37 ms without it for 24,000 files, so there is no speed claim.
- `trust-local` and `--record`: not tried.

## Numbers

Linux x86_64, 4 cores, the middle of several runs, no cached results. 0.1.6 and `train-67` (Kotlin: `wip-land-63`) were built with the same settings.

| Command                         | 0.1.6   | New                                 | In the notes              |
| ------------------------------- | ------- | ----------------------------------- | ------------------------- |
| `fmt --check`, 200 Kotlin files | 4692 ms | 48 ms                               | yes                       |
| `lint`, 200 Kotlin files        | 4448 ms | 40 ms                               | yes                       |
| `fmt --check`, 200 Java files   | 809 ms  | 30 ms, 493 ms with `train-67` alone | yes                       |
| `lint`, 200 Java files          | 2544 ms | 86 ms                               | yes                       |
| `fmt --check`, 200 shell files  | 160 ms  | 42 ms                               | yes                       |
| `lint`, 200 shell files         | 4343 ms | 1386 ms                             | yes                       |
| `fmt --check`, 200 C files      | 272 ms  | 76 ms                               | no                        |
| `check` of rasp itself          | 16 ms   | 17 ms                               | "about as long as before" |
| `spell`                         | 43 ms   | 44 ms                               | the same                  |
| `deadcode`                      | 39 ms   | 40 ms                               | the same                  |
| `loc`                           | 124 ms  | 118 ms                              | the same                  |
| `grep`                          | 24 ms   | 18 ms                               | no                        |

No code changed, so there is no number of instructions before and after, and `scripts/bench.py count` was not run.

## Checks

All on this branch, which stands on `origin/main` at ca7944cbe. It did not move until the end.

| Check                                                                                                  | Result                                                                          |
| ------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------- |
| `cargo fmt --all --check`                                                                              | passes                                                                          |
| `cargo clippy --all-targets -- -D warnings`                                                            | passes                                                                          |
| `cargo check --all-targets --target x86_64-pc-windows-msvc`                                            | passes, with the stand-in for the C compiler from `scripts/clippy-elsewhere.py` |
| All 720 test programs of `cargo test --workspace --no-run`, four at a time                             | 9046 passed, 0 failed, 13 ignored by the project itself                         |
| `cargo test --workspace --doc`                                                                         | passes                                                                          |
| The 18 test files that take a permission away, `honest_files` among them, as a user that is not root   | pass, but for one test (below)                                                  |
| `rasp check --deny-warnings` and `rasp fmt --check` on the repository, `rasp spell` on the three files | pass                                                                            |
| The 16 links of the notes on the built sites of `train-67`, `wip-land-68` and `wip-land-63`            | page and heading are there                                                      |

The tests that compare rasp with other tools ran with the versions that CI installs: knip, vulture, Prettier, ripgrep, ruff, oxlint, shfmt, ShellCheck, hadolint, typos, actionlint, sqruff, ktlint, Dart, Terraform, clang-format, google-java-format, buf, clang-tidy, Checkstyle, PMD, tflint, mago, RuboCop and lychee.

## Every test that ever failed

| Test                                                                                       | Why                                                                                                     | Now                           |
| ------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------- | ----------------------------- |
| `audit_pages` (one test hung) and `audit_fix` (2 tests)                                    | my script started them with SIGINT ignored, and they send SIGINT                                        | pass with the signal set back |
| 28 tests `matches_knip_on_...` in 12 files `deadcode_*`                                    | knip was not installed                                                                                  | pass with knip 6.56.2         |
| `dart_parity`, `ruby_missing_plugin`                                                       | longer than the 600 seconds of my script on a busy machine                                              | pass with more time           |
| Not as root: `daemon` (32), `rust_killed_fix` (6), `rust_unchecked` (65)                   | the second user could not write to `target/tmp` and had no Rust                                         | pass after both were given    |
| Not as root: `rust_unchecked::a_finding_in_included_documentation_is_shown_with_its_crate` | the second user had no certificates for the download of lychee                                          | passes with them              |
| Not as root: `rust_unchecked::rustup_installs_no_toolchain_unless_asked`                   | it starts the cargo it was built with, which is in the home folder of root. It takes no permission away | passes as root only           |

## What could not be tried

- macOS, Windows and arm64, and with them `install.ps1`.
- The GitHub Action on GitHub. Its default was read in `action.yml`, and the variable it sets, `RASP_STRICT`, was tried.
- tflint with its plugin: the network refused the download of the plugin. 0.1.6 did download and start tflint.
- Comparison tests with fd, tokei, rustfmt nightly, Go, SwiftLint, swift-format, dnf and pip: these tools were not installed, and the tests pass without comparing.
- One build that holds the whole release.
- Deleting `wip-release-notes`: the environment refused it with 403. The branch holds only older states of these three files and can go.

FIX READY bf88ebb2175c38680529c120d460c419acf4eefc
