# HST: rasp in a project that the user does not trust

Branch `hostile-project`, on `train-ci-parts`, base commit `c1f7ce4673daa4e6a937c5eea334bd3651c401fd`, with `train-ci-parts` up to `477336505` merged, and then `main` at `2a970346e` (#982), which has the same content.

## Read this first: one change that users can notice

`rasp fmt`, started by hand, now stops with exit code 2 where it used to run code of the project:

- a Prettier config that is computed (`prettier.config.cjs`, `.mjs`, `.ts` and shared configs that are not a plain object). A plain object is read as before, without Node.
- a RuboCop setup that loads files of the project (`require: ./lib/cop.rb`, ERB in `.rubocop.yml`, a plugin with a path, options in `.rubocop` that load more). Rasp's own Ruby formatter still formats what it can follow, only the installed RuboCop is not started. Plugins that are installed gems (`plugins: rubocop-performance`) work as before.

The message names the way out: turn the config into a plain object, or, if you trust the project, let a task in `rasp.toml` start `rasp fmt` and use `rasp run`. `rasp run`, `rasp ci`, git hooks of rasp and the language server still evaluate these configs, so a project that formats through `rasp run fmt` sees no change. The page of `rasp fmt` says all this. If you want the old behaviour back, revert the two commits "Run no code of the project to read a Prettier config in rasp fmt" and "Start no RuboCop in rasp fmt that would load code of the project"; the others do not depend on them, except the small one about `rasp init`.

On jekyll/jekyll this is visible: its `.rubocop.yml` has `require: ./rubocop/jekyll`, so `rasp fmt` by hand formats none of the 144 Ruby files and says why.

## Which command runs code of the project

Found with `strace` on a project that holds 60 programs named like tools (in the root, `bin`, `node_modules/.bin`, `vendor/bin`, `.venv/bin`), configs that leave a mark when they are evaluated, and `.git/config` with `fsmonitor`, `clean`/`process` filters and external diff.

| Command | Before | Now | Does the page say it |
|---|---|---|---|
| `check`, `files`, `grep`, `loc`, `spell` | none; with `--changed` or `--staged` (check, spell) the `fsmonitor` and filters of `.git/config` | none | not needed |
| `fmt` | computed Prettier config through Node, `require:` and ERB of `.rubocop.yml` through the installed RuboCop, `.git/config` with `--changed` or `--staged` | none | yes, new |
| `init --agents`, `init` for a settings file | computed Prettier config, without a word | none | not needed |
| `plan`, `doctor --base` | programs of `.git/config` | none | not needed |
| `lint`, `watch` (it lints) | on purpose: RuboCop config and cops, `cargo clippy` (build scripts, `.cargo/config.toml`, `rust-toolchain.toml`), `go vet`, `oxlint.config.ts` | the same | **no**, see "For others" |
| `lsp`, the lint tools of `mcp` | as `lint`; `lsp` also evaluates the Prettier and RuboCop config to format | the same | **no**, see "For others" |
| `mcp` fmt, `watch` fmt | as `fmt` | none (they start `rasp fmt`) | |
| `run`, `ci`, `hooks run` | on purpose: the commands of `rasp.toml`; a `fmt` step evaluates configs | the same | yes, that is what they are for |
| `config migrate` | on purpose: `npx @oxlint/migrate` evaluates `eslint.config.*`; computed Prettier config | the same | ESLint yes, Prettier no |
| `audit web --fix --build "..."` | on purpose: the command that the user gives | the same | yes |
| `i18n translate` | on purpose: the agent command of `rasp.toml` | the same | yes |
| `hooks install` | runs nothing itself, writes to `core.hooksPath` and says so | the same | the output says it |
| `deadcode`, `licenses`, `tasks`, `rules`, `workspaces`, `env check`, `schema validate`, `i18n check`, `i18n extract`, `doctor` | none | none | not needed |

Rasp never started a program out of the project folder in place of a tool, not in the root and not in `node_modules/.bin`, `vendor/bin`, `bin` or `.venv/bin`.

## Faults and fixes, one commit each

| What the project does | Before | Now | Test in `tests/hostile_project.rs` |
|---|---|---|---|
| `fsmonitor`, `clean`, `process`, external diff in `.git/config` | started by `--changed`, `--staged`, `plan`, `run`, `doctor --base` | switched off for git calls of rasp | `the_git_settings_of_a_project_start_no_program`, `a_git_setting_that_cannot_be_turned_off_is_named` |
| computed Prettier config | `rasp fmt` ran it | exit 2 and a message | `fmt_runs_no_script_that_computes_the_options_of_prettier` |
| code in the RuboCop setup | `rasp fmt` ran it | exit 2 and a message | `fmt_starts_no_rubocop_that_would_run_code_of_the_project` |
| a link that leads outside, to a file, a folder or to nothing | `fmt`, `check --fix`, `spell --fix`, `lint --fix`, `init`, `new`, `config migrate`, `i18n split` and others changed or created files outside | nothing is written, the message names the link and its target | `a_link_that_leads_out_of_the_project_gets_no_change`, `a_link_to_nothing_creates_no_file_outside_of_the_project` |
| `output` or `baseline` of `[audit.web]`, `catalog` of `[i18n.extract]` with `../` or an absolute path | reports and keys were written there | exit 2; the options on the command line still take any path | `a_path_of_the_config_writes_nothing_outside_of_the_project` |
| `.gitignore`, `.ignore`, `.raspignore` as a link to `/dev/zero` or a pipe | out of memory or a hang in `check`, `spell`, `files`, `grep`, `loc` | not read | `an_ignore_file_that_never_ends_is_not_read` |
| terminal control characters in names and texts | sent to the terminal: window title, cleared screen, hidden lines | shown as `\x1b` | `names_and_texts_of_a_project_send_nothing_to_the_terminal` |
| `::error::` and similar in a name or text, inside GitHub Actions | the runner obeyed it | shown as text | `a_name_gives_no_command_to_a_workflow` |
| `.oxfmtrc.json`, `.prettierrc.json5`, `biome.json` or Markdown quotes nested 60,000 deep | the whole run died with a stack overflow | "nested more than 1000 levels deep" for that file | `a_file_of_endless_nesting_ends_no_run` |
| JavaScript nested deep in `rasp lint`: 1,000 functions were enough, 4,300 brackets | the whole run died with a stack overflow | the threads of lint get the 64 MiB stack that `fmt` has, and a file nested more than 20,000 deep is left out with a message, the rest is linted | the same test, `a_long_chain_of_a_generated_script_is_linted` |
| aliases in `.rubocop.yml` that grow without end | out of memory in `fmt` and `lint` | an error that names the line | `aliases_that_grow_without_end_are_an_error` in `crates/rasp-ruby` |
| computed Prettier config | `rasp init --agents` ran it | not run | `init_runs_no_script_that_computes_the_options_of_prettier` |

The JSON5 limit also covers the readers of `schema validate`, `deadcode` and `config migrate`.

`tests/rust_fmt.rs`: the target of the link in `a_changed_config_behind_a_link...` now lies in the project, because a link that leads outside is no longer followed for a write. Its assertions are the same. The tests of `rasp fmt` with a RuboCop setup that needs code run as inside a task (`RASP_RUNNING`).

## Public projects, before and after

Compared with `fmt --check`, `check`, `spell`, `files`, `grep function`, `loc` and `lint`: the program of the base commit against the new one, the output without its times. The old program had the build of the base commit, the new one was a debug build of this branch.

| Project | Commit | Result |
|---|---|---|
| expressjs/express | `43fca52d28a422c8be48fd489cbd4f2d6152bab6` | all seven the same |
| sindresorhus/got | `4167819633e1f340d1279e35a9996676dcbbc35f` | all seven the same |
| prettier/prettier-vscode | `b3d5ea136fadf5a4cac835df074dc12fcb398b0c` | all seven the same |
| rubocop/rubocop-rails | `8ceca48b54c69d5fb1505e69f065aa22b3a3069b` | all seven the same, RuboCop still starts, as its plugins are gems |
| jekyll/jekyll | `97c3bdc822df9d5bea4c269b29a28de5a5e29d70` | six the same; `fmt --check` leaves 144 Ruby files, because `.rubocop.yml` requires `./rubocop/jekyll` (see above) |

The clones are deleted.

## Tried and found in order

- Tool archives are checked against a SHA-256 in rasp, and entries with `..` are not unpacked.
- `rasp run` does not restore `outputs` that lie outside of the project.
- `[i18n] paths` with `../` finds nothing outside.
- The tool names in the project folder (see above), `.oxlintrc.json` with `jsPlugins`.

## Known differences and limits

- `rasp fmt` with `.gitignore` as a link to `/dev/zero` still runs out of memory: that file is read by the walker of ruff (crate `ignore`), as in ruff itself. `files`, `grep` and `loc` now leave such a file out, also `.fdignore` and `.rgignore`; fd and rg do not.
- Still slow, not a crash: ShellCheck on 200,000 nested `$(`, clang-format's port on 200,000 nested `(` (more than 100 s in a debug build), sqruff on deep SQL (14 s). The run ends when the user stops it.
- `fmt --diff` prints names and lines raw, because a patch must be exact. `files` and `grep` print raw bytes when they do not write to a terminal, like fd and rg.
- With filters switched off, git may list an LFS file as changed when only its time changed.
- A `printWidth: Infinity` in a JavaScript config counts as computed.
- In a folder without `.git`, the project is the current folder or the folder that was named.
- A user who has all of the home folder under git and links a project folder from there to somewhere else gets the message about the link.

## For others

- The pages of `lint`, `watch`, `lsp` and `mcp` do not say that linting runs code of the project: `rasp lint` in a project with `require: ./evil.rb` in `.rubocop.yml` or with a `build.rs` runs it. ESLint, RuboCop and Cargo do the same, but one sentence on these pages would help. The page of `config migrate` names ESLint, not a computed Prettier config.
- `rasp lsp` evaluates a computed Prettier config when it formats. Editors ask for trust in a folder, rasp does not.
- `[i18n.translate] glossary-file = "../../secret"` is read and sent to the agent that the user starts.
- `asdf` and `mise` shims on `PATH` choose a tool by `.tool-versions` of the project; not tried.

## Checks

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `cargo check --no-default-features`: clean.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`: clean. The C parts of `psm` and `stacker` were replaced by empty objects here, as there is no Windows SDK; nothing was linked or run.
- All 710 test programs of `cargo test --workspace`, three at a time, and the doc tests: all pass on the final code.
- The official tools of `.github/actions/parity-tools` were in place for Prettier, RuboCop, knip, vulture, ripgrep, ruff, oxlint, typos, actionlint, hadolint, ShellCheck, shfmt, fd and Go. Tests that need others (tokei, Swift, Dart, Terraform, sqruff, clang-format, PMD, dnf) may leave out the comparison.
- As a user that is not root: `honest_files`, `hostile_trees`, `fmt_unchecked`, `left_files_fail`, `unchecked_files`, `scoped_files`, `cache_clean_together`, `ci_linters`, `ci_unchecked`, `daemon`, `java_closed_files`, `mcp_unread`, `buf_folders` and `hostile_project`: all pass.
- Each new test ran 32 times, 8 at once on 4 cores beside the whole suite: no failure.
- With the program of the base commit, 12 of the 13 tests in `tests/hostile_project.rs` fail. The 13th, `a_long_chain_of_a_generated_script_is_linted`, passes there too: it guards against a limit on nesting that is too low, which a first form of my fix had.
- `scripts/bench.py count` against the base commit: within 3%, but `python lint warm` needs 2.9% more, because each printed finding is searched for control characters. That is close to the limit when six branches are combined. `lint warm` also showed 2.9%, once 1.7%; on a project of my own and with one thread it needs less than before, so that is the order of threads. All others are at 1.6% or less.

## Notes for the merge

- The threads that check files now have 64 MiB stacks (address space, not memory) in place of 2 MiB, unless `RUST_MIN_STACK` is set or the address space is limited (`crates/rasp-write/src/workers.rs`).
- `Pass a name of a task on without a needless borrow` repairs a clippy finding of an earlier commit of this branch, `Look for control characters eight bytes at a time` and the commit before it make an earlier one cheaper, `Lint with a larger stack` and `Read a list in brackets` correct earlier ones. In a squash they vanish.
- Merging `train-ci-parts` had two small conflicts, in the lists of names in `crates/rasp-oxc-linter/src/lib.rs` and `src/service/mod.rs`.

## What could not be tried

- macOS and Windows. `tests/hostile_project.rs` is for Unix only, so the link guard is not tested on Windows.
- Swift and Dart projects, shims of asdf and mise, a git repository with `core.worktree` that points elsewhere, and Lighthouse runs of `rasp audit web` (only `--static-only`).
- Editors with `rasp lsp`: only its code was read and the server was started.

FIX READY 2fa5f84b8b165931b2d701c6509f0fe534a6e300
