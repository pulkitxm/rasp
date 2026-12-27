# The docs say what rasp does

## Base

The branch stands on `origin/stack-69` (5ee8a9d10), the highest stack there is. It is train-67-2 (02b0571da) with land-69 in it and two more commits about `rasp watch`. A merge of land-69 by hand had 9 conflicts, which that branch had already solved.

`origin/wip-joined` holds the batches after it. A trial merge is described below.

## How the finish line was reached

Scripts of my own, none of them in the repository:

- One takes every block, command and option out of the built site, the README, the skills and the README of the VS Code extension: 796 blocks and 436 commands. 382 commands ran in a small project. The other 54 hold a placeholder, need a service or never end. Each of the 140 blocks of `rasp.toml` passes `rasp schema validate` and `rasp check`. 12 places are left, and each was read by hand: pieces of JSON or shell that are not whole on purpose, and lists of options that name only a part and say so.
- 104 scripts with 5,580 checks make a project for a statement, run the command and compare output, files and exit code. With the debug build all of them passed, two only in a second try: one script put rasp where another user could not reach it, and one made two edits that `rasp watch` saw apart. The release build differs in 9 checks, all from the scripts: they do not expect times in `µs`, or a big file finishes within the time limit that the script sets. The same 8 scripts that show the faults below fail with the release build of the base.
- One follows every link inside the site: 32,031 links and anchors. Only the address of the 404 page itself has no page.
- One opens every link that leaves the site or the repository, see "What could not be tried".
- One compares the 621 keys of `rasp.schema.json` with the pages, and one the `RASP_` variables in the code with those in the docs. Every key and every variable for users is described, and nothing is described that does not exist. There are no man pages, and no completions except those of ripgrep behind `rasp grep --generate`.

Limits, defaults and lists that no run shows were compared with the code.

## Faults of the program, repaired

Each has its own commit and a test that fails without the fix.

| Fault                                                                                                                                                         | Test                         |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------- |
| The help of `rasp files` named an ignore file that rasp does not read, and left out `.fdignore`                                                               | `files_cli`                  |
| The descriptions of the packages promised a type checker                                                                                                      | `docs_match`                 |
| `rasp i18n` read catalogs that `.raspignore` hides                                                                                                            | `i18n_kept_files`            |
| A step with `--changed` or `--staged` in its `args` failed under `--affected`                                                                                 | `pipelines`                  |
| `rasp ci import` kept the tasks of deleted jobs when every other job had its own task                                                                         | `ci_import`                  |
| `rasp lint --add-noqa --exit-zero` ended with 1 for a file that rasp must leave alone                                                                         | `left_files_fail`            |
| `rasp doctor packs show` left out the levels of single ruff codes. The rules in `rasp doctor update` come from the same list                                  | `doctor_url_packs`           |
| The error for an unknown schema type did not name `uri`, `time`, `ipv4`, `ipv6` and `hostname`                                                                | unit test in `schema/zod.rs` |
| `rasp deadcode --production` reported the tests as unused files                                                                                               | `flag_effects`               |
| Files of a workspace in `ignoreWorkspaces` were reported for the package above it. knip 6.56.2 leaves them out                                                | `flag_effects`               |
| `rasp deadcode --fix` did not read `[fix] include`, and did not stop for an invalid `rasp.toml`                                                               | `flag_effects`               |
| The help did not say which options of `rasp fmt` and `rasp lint` are only for ruff, and was wrong about `init --agents` and `ci import --from` without a list | `docs_match`                 |

## Texts repaired

About 90 sentences and samples in 45 files. They are in nine commits, one for each part of the docs. The larger ones:

- A nested `rasp.toml` in an excluded folder is read when rasp runs inside that folder.
- `.raspignore` is not read by every command. The pages now point to the list.
- The official tools for Terraform and Protocol Buffers: `[rules]` turns the built-in linters off, so the two `skip_plugins` tables were not needed.
- The samples of `rasp init`, `rasp hooks`, `rasp doctor`, `rasp cache stats` and `rasp watch` show what is printed today.
- `namespaceMembers` is accepted, as in knip, and never reported.
- Chocolatey has rasp, so it is no longer under "coming soon".
- `rasp ci` gives the times of fastapi that the benchmark data has.

## Choices

- A wrong option of `rasp lint` ends with 1 in a project with JavaScript but no Python. The guide said 2. The parity test wants the code of oxlint, so the guide changed and the program did not.
- `namespaceMembers` could also have been built. That is a feature, so the text changed.

## Left for others

- `rasp i18n` never compares a `.pot` template with its `.po` files, and `$schema` is not found in every place that the page names. Both are repaired in `wip-joined`, so they were not repaired twice. The texts are right once that batch lands.
- `.github/workflows/rasp.yml` pins version 0.1.6 of the action, which has no `trust-local`, `trusted-users` or `strict` and no cache of the tools. The text is true once the release moves the pin. This belongs to the release.
- `https://rasp.pulkit.page/docs/local-ci/`, `/docs/commands/lsp/` and `/benchmarks/wide/` answer 404 until the site of this release is online.
- With a Terraform file that does not parse, the JSON report of `rasp lint` says `"complete": true`, while the text says that the folder was not linted completely. The exit code is 1. No page promises more.
- `rasp hooks migrate` writes a lint-staged pattern with an extglob as a command. `wip-joined` has another version of that code.
- With a `RASP_LINT_JOBS` that is no number, rasp says `so 1 lint engines run at once`.
- A rule that a pack only turns on shows the level `on` in the catalogue of the site. A test of the site wants it so.

## Merging with wip-joined

A trial merge has conflicts in ten files. Keep both sides:

- `src/deadcode/js/mod.rs`: take the search for workspaces and `rasp_write::is_there` from `wip-joined`, and use `is_ignored` from here for the names. `dev_only` stands next to `optional` in `Ws`.
- `tests/files_cli.rs`: both sides add a test for the help. The change of the help itself is the same.
- `languages.astro`, `configuration.astro` and `guides/fmt.ts`: Java and Kotlin are built in there, so take its sentences. From here come "and tries no other Java", the column `4:14` in the Go sample, mago without `--fix` under `timeout`, and the smaller numbers of files.
- `guides/files.ts`, `loc.ts`, `hooks.ts`, `init.ts` and `mcp.ts`: take its sentence and add the part from here: the last line in a terminal, the line with the time in the samples, and that `explain` and `rules` work with a broken `rasp.toml`.

The docs were not tried against a build of `wip-joined`.

## Numbers

|                                                         | Before      | After                                         |
| ------------------------------------------------------- | ----------- | --------------------------------------------- |
| Statements that a script or the code showed to be wrong | about 100   | 0 known, except those under "Left for others" |
| Faults of the program                                   | 12          | 0 known                                       |
| Broken links inside the site                            | 0           | 0                                             |
| Size of the release build in bytes                      | 163,994,320 | 164,011,616                                   |

Instructions, `scripts/bench.py count`, built as in the job "No command gets slower", base train-69 (ed69aeb0a):

| Command            | Change |
| ------------------ | ------ |
| `python lint cold` | +0.1%  |
| `files`            | -0.5%  |
| `lint one`         | -0.1%  |
| the other 17       | 0.0%   |

A first version set the help texts while rasp starts and cost `lint one` 2.6%. The texts now stand where the options are declared.

## Checks

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings` pass on the last commit.
- `cargo check --all-targets --target x86_64-pc-windows-msvc` passes, with a stand-in for the C compiler of Microsoft, which this machine does not have.
- `cargo test --workspace --no-fail-fast` ran once, on 8095b7629 with the changes: 9,310 passed, 6 failed, 13 ignored. After that only the place of the help texts, one line in a unit test and a rebase onto a commit that changes tests of `rasp watch` followed. The unit tests, the tests of `rasp-ruff` and 21 test files of the area, `watch` among them, ran again after the move of the help texts and the rebase, and the unit tests of the schemas after the change of that line.
- Each new or changed test passed 30 of 30 times while the whole suite ran on the same four cores.
- `honest_files` and 21 more test files that take permissions away or belong to them passed as a user that is not root.
- The site builds, 262 pages. `rasp audit web --static-only` finds nothing on 263 pages. Lighthouse on 6 of the changed pages, each for phone and desktop, gives 99 or 100 everywhere and no budget fails. `rasp check --deny-warnings` and `rasp fmt --check` pass on the repository.

## Tests that failed

| Test                                                                                                 | Why                                                                                                                                                                                                              |
| ---------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `grep_parity`: `colors`, `errors_and_special_modes`, `filtering_and_walking`, `output_shapes`        | The machine has ripgrep 14.1. With ripgrep 16.0.0 and PCRE2 all 9 pass. A build of ripgrep without PCRE2 failed 2 of them                                                                                        |
| `oxlint_parity`: `help`, `help_short`                                                                | The oxlint of npm prints `Usage:` without the name of the program. CI uses the binary of the release, which was not fetched here. The help of rasp is the same before and after this branch. Failed in both runs |
| `clang_tidy_sources` 16, `hard_links` 5, `rust_killed_fix` 6 and `daemon` 32, only as the other user | That user could not read the certificates, had no Rust and could not write to `target/tmp`. With those all pass                                                                                                  |
| Site: one test of the audit tool in `site/tooling`                                                   | It starts WebKit, which is not installed here. The other 185 pass                                                                                                                                                |

## What could not be tried

- macOS and Windows. What the docs say about them was compared with the code only.
- Pages on github.com outside this repository answer 403 here, about 170 links. `musl.libc.org`, a GitLab server and Codeberg refused this machine too. The 106 links into this repository were checked through its API, and the other links answer.
- Homebrew, Scoop, winget, Chocolatey, snap and a running Docker. The page of the package on Chocolatey was read.
- Workflows on GitHub and GitLab, `--post github`, and previews on hosted services. Their samples pass `rasp lint` and use only inputs that `action.yml` has.
- The Dart SDK, tflint, buf, terraform and an installed RuboCop. Only what rasp does without them was run.
- Editors. Their config blocks were parsed and the server was driven by a client of my own.
- Lighthouse on all pages. 6 were measured.
- The parity tests for tools that were not installed here compare nothing or use what rasp downloads.
- The branch `wip-docs-match` could not be deleted: the server answers 403 to the delete. It holds nothing that this branch does not have, and may go.

FIX READY decd2ce957b853f9bae6d1de68be020c27e42660
