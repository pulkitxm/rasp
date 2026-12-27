SAFE TO MERGE together with the repairs on this branch. land-70 alone (a85c83a0a) is NOT SAFE: it reports packages as unused that only `tsconfig.examples.json` names, it rewrites lefthook commands that go on over several lines, it misses debug calls in JSX and broken tables in TOML that main reports, and its CI job "Spelling" fails.

# RV70: review of the batch land-70

Read: every changed line of origin/main ca7944cbe..origin/land-70 a85c83a0a. The code of land-70 is that of wip-land-70 at 7b2f3fa4d (70 commits, 111 files), which was read and tested first; only its report came on top. This branch is land-70 plus the commits below.

## Repairs, one commit each

| Repair                                                                                         | Fault                                                                                                                                                     | New in the batch                                              |
| ---------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------- |
| Run a cached step again when a file above it that it follows changes                           | `rasp run` answered `cached` after a `rasp.toml` above a project without `.git`, or a `.raspignore` that `inputs` did not name, had changed               | the promise is new, main has the fault too                    |
| Read a tsconfig for examples as a config                                                       | `tsconfig.examples.json` counted as a template, so its packages were reported as unused                                                                   | yes                                                           |
| Remove no unused file that a script in another encoding names or that an unread one could name | `deadcode --fix --allow-remove-files` deleted files that a script in Latin-1 or UTF-16, one over 1 MiB, or one without read permission starts             | the promise is new, main deletes them too                     |
| Keep a lefthook script whose command goes on over several lines                                | `hooks migrate` rewrote `eslint src` in the middle of a command that goes on after a backslash or inside quotes; main left scripts of several lines whole | yes                                                           |
| Find a private key in base64 of several lines                                                  | the output of `base64 key.pem` (76 columns) was not found                                                                                                 | the promise is new                                            |
| Report empty and quoted tables with doubled braces in TOML                                     | `a = {{ }}` and `a = {{ "b c" = 1 }}` passed as templates                                                                                                 | yes                                                           |
| Report a debug call after slashes in the text of a tag                                         | `<p>http://a {console.log(1)}</p>` in JSX was taken for a comment                                                                                         | yes                                                           |
| Say that the folder of a project cannot be read when a glob for env files starts with a name   | `env check` with `files = ["apps/*/.env"]` in a folder that may not be listed said "matches no file" and gave 0                                           | the wrong message is new; main gives 0 too, without a message |
| Start no program that a file name between quotes in a hook names                               | `run = "eslint \"{staged_files}\""` with a staged file `$(id).js` ran `id`; so did `'...{staged_files}...'` with `a;id;b.js`                              | main has it too                                               |
| Name the ignore files and the unread files in the pages about pipelines and dead code          | the pages for the repairs above                                                                                                                           |                                                               |
| Spell the words in two new tests as the spelling check of CI wants them                        | the CI job "Spelling" fails on land-70 because of two cut words in `tests/other_encoding.rs` and `tests/hooks_run_meaning.rs`; main passes it             | yes                                                           |

Each repair of the code has a test that failed with a build of land-70 and passes now, the spelling commit is proven by typos itself, and the commit for the pages has no test; the ones about permissions were tried as a user that is not root, because root passes them without checking anything.

## How the finish line was reached

- Every changed line was read, with Windows and macOS in mind.
- Each fault that the batch says it repaired, and each new promise, was attacked with programs built from main, from land-70 and from this branch. What broke is in the table above. What held: severities of Dart against `dart analyze`; files that are not UTF-8; errors of rustc and shellcheck that a rule turns off; `max-file-size` named by `--rule`; a submodule called `dist` (left out on purpose); a broken nested `.raspignore`; tokens from documentation; here-documents with a dash; odd files of husky, lefthook and pre-commit; hooks with strange file names, variables of the shell and 3000 files; 200000 nested brackets.
- All tests and checks passed, see below. What is missing is under "What could not be tried".

Decision: two faults that main has too (the cached step, and `$(id)` in a quoted placeholder of a hook) were repaired here and not only noted, because the batch works on the same functions and promises that they are right.

The branch was rebased once, from wip-land-70 to land-70, which changed no file except the report.

## The Dart proof

`enum Column { name('Name'), size('Size'); ... String get key => this.name.toString(); }` with `main() => print(Column.size.key)`, no Dart SDK, `unnecessary_this` on, run with Dart itself:

- before any fix the program prints `size`
- after `lint --fix` of main (ca7944cbe) it prints `Column.name`: main changes what the program does
- after `lint --fix` of this branch it prints `size`; `this.label` and `this.size` of plain fields are still shortened

Shadowing by top-level names, imports, locals, parameters, patterns, mixins and extensions was tried too: without the SDK rasp leaves all of them alone, with the SDK it does what `dart analyze` says.

## Checks

All in a container with Linux, 4 cores and the parity tools of CI, on the tree of this branch unless a line says otherwise.

| Check                                                                                                                           | Result                                                                                                                                                            |
| ------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Whole workspace as in CI, `CI=true GITHUB_ACTIONS=true`, on the first seven repairs                                             | 9147 run, 9146 passed, 1 failed because of this container (dnf, see below), 14 ignored                                                                            |
| Whole workspace as in CI without these variables, on all repairs                                                                | all 9149 passed, 14 ignored: 7156 in a first run that the limit of 60 minutes ended, the other 1993 in a second one                                               |
| `cargo test --workspace --no-fail-fast` with `CI=true GITHUB_ACTIONS=true`, on all repairs                                      | 9149 passed, 0 failed, 14 ignored, in two pieces: the container restarted after 561 of 731 test programs, and the other 170 and the one it cut off ran after that |
| `cargo nextest run --locked --no-default-features --bin rasp`                                                                   | 1124 passed                                                                                                                                                       |
| Doc tests; `fuzz_fmt` with 400 cases for each language                                                                          | pass; 21 of 21                                                                                                                                                    |
| 103 new tests 30 times beside the full run and a build (load 10 to 17 on 4 cores)                                               | all pass in every round                                                                                                                                           |
| The same 30 times on idle cores                                                                                                 | all pass in every round                                                                                                                                           |
| `cargo fmt --all --check`, both clippy commands of CI, `rasp fmt --check`, `rasp --deny-warnings`, typos 1.53.0                 | clean                                                                                                                                                             |
| `scripts/clippy-elsewhere.py` (Windows with MSVC, macOS, all targets)                                                           | clean                                                                                                                                                             |
| `scripts/licenses.py --check`, `scripts/test_licenses.py`, tests of `scripts/` and `eval/`, app token tests, `check-version.sh` | pass                                                                                                                                                              |
| Site build                                                                                                                      | 262 pages, with Node 22 where CI has 24                                                                                                                           |
| The smoke steps of CI in `tests/fixtures/action` with the built program                                                         | 3 passed, then 3 cached; the audit names the image without dimensions                                                                                             |

There are 110 new tests; six of them exist on Windows only, and one is ignored in CI (the comparison with the official Lighthouse), so 103 ran in the rounds.

`cargo clippy --all-targets -- -D warnings` was run in the two forms that CI uses. `cargo check --target x86_64-pc-windows-msvc` alone needs a C compiler for Windows; `clippy-elsewhere.py` brings a stand-in and checks the same code.

As a user that is not root: `honest_files` (26), `env_files` (4), `deadcode_held_back` (16), `daemon` (32), `hard_links` (30), `hostile_trees`, `per_file_config` (66), `other_encoding` (5), `audit_fix` (199), the other test programs of `tests/` that take a permission away except `dart_parity` and `rust_parity`, eight more `honest_*` programs, and `rasp-write` and `rasp-infra` (`replace`, `linked`, `buf_folders`): all pass once the user could read what the tests need, see below. `tests/hostile_project.rs` and `tests/honest_options.rs`, which the brief names, do not exist in this batch; they came to main with #1034.

## Speed

`scripts/bench.py count`, main ca7944cbe against the first seven repairs, with / without `GITHUB_ACTIONS=true`:

| Command             | Change         |
| ------------------- | -------------- |
| `check cold`        | +0.7% / +0.8%  |
| `check warm`        | +0.1% / +0.1%  |
| `fmt cold`          | -0.7% / -0.0%  |
| `lint cold`         | +1.1% / +0.3%  |
| `lint warm`         | +1.2% / -1.3%  |
| all others          | -0.2% to +0.1% |
| size of the program | +0.1%          |

The two values above 1% are noise: each was measured 10 more times, and both came out at -0.0%. The repairs of `env` and of the hooks came after this measurement; no measured command runs that code.

## Every test that failed, and why

- `the_installed_programs_name_the_same_options`: Python here is 3.11 and dnf wants 3.12. It passes with a dnf that starts with 3.12.
- Four unit tests ended by SIGTERM, 1989 not started: nextest's limit of 60 minutes, because the lint for other systems and the 30 rounds ran beside it. All of them passed in the second run.
- As a user that is not root, all from my setup: `daemon` (32, could not write to `target/tmp`), `hard_links` (1), `per_file_config` (1) and `other_encoding` (1) (could not read the certificates), `ci_import` (1, `a_build_folder_that_is_already_there_does_not_fail_the_job`: no `cargo` that this user could run). With that put right all of them pass, `ci_import` with 96 of 96.
- The new tests of this branch against a build of land-70: that is their purpose.
- First drafts of new tests had a wrong column, rule name or severity. They were corrected before their commits.

## Known and left as it is

- A private key in base64 that begins with an empty line is not found; main does not find it either.
- A debug call in JSX after an apostrophe in the text (`<p>it's {console.log(1)}</p>`) is not reported, by reading the same on main.
- Placeholders in a hook inside a here-document, and in scripts whose quotes cannot be told for certain, are filled in as before.
- Control characters in file names are printed as they are by several commands, as on main.
- `deadcode --fix` does not look into files over 10 MiB; `DIVERGENCES.md` says so.
- `only` and `exclude_tags` of lefthook are dropped with a note.

## Fit with other work

- main went on to 6d9502287 (#1034). It is not in this branch, as the brief asks. land-70 conflicts with it in nine files; the repairs add no tenth. Two of the nine hold repairs: `configs_of_a_step` in `src/pipeline/mod.rs` and `or_named` in `src/env/mod.rs`. Whoever joins them has to keep both.
- `wip-reviewed-70` at 7142bb833 holds these repairs already. Compared line by line, only two lines of `configs_of_a_step` differ, whose code moved to `src/pipeline/step.rs` there. That branch was not built or tested here.

## What could not be tried

- macOS and Windows at run time: every changed line was read with them in mind, and the code was linted for both.
- The job `cargo-deny` of CI. The batch and these repairs change no `Cargo.toml` and no `Cargo.lock`.
- The steps of CI that install a release through the action, and those that post to GitHub.

FIX READY cda7d701b38fa66bbdcb8d884789ff1806b42a10
