# Own commands start nothing, repaired (PKR10, second row)

Base: `wip-settings-with-all-reviews` at 943f87ce, which `settings-with-all-reviews` carries too. The two commits of `own-commands-start-nothing-5` moved onto it, and two repairs follow.

## The base is red, in files that this branch does not touch

Found while checking, all there at 943f87ce. They belong to other areas, so nothing was changed here:

- **rasp does not compile for Windows.** `has_told_that_it_waits` in `src/skipped.rs:720` is used only by the daemon of Unix, and unused code is an error. `#[cfg(unix)]` above it is enough: with that line, and only for the check, all targets pass for Windows.
- **clippy has six findings**: `src/fmt/biome/kept.rs` lines 177, 189 and 241, `src/workspaces/far/manifests.rs` lines 172 and 176, `tests/pipeline_far.rs` line 2893.
- **`signals_heard` fails**: the test in `tests/config_migrate.rs` that sends `-INT` (line 1289) does not call `signals::are_heard()` first.

## The merge with the far folders, and what it showed

`src/fmt/mod.rs` keeps both names. In `src/pipeline/mod.rs` the key and the watching loop go through the steps behind a command (`steps_behind`) and read the far folders (`Beyond`), the files that a manifest names and the workspace of the task. Nothing of either side was left out.

Two faults remained after the merge. Each is one commit with a test that was red before:

1. **Commands of rasp were treated as any other command beside far folders.** `rasp spell`, `fmt` and `loc` in a folder with `"left": "file:../left"` ran again after every change in that folder, which their steps do not read. Beside a path that cannot be worked out (`includeBuild("$libs/shared")`) no command of rasp was ever cached, although every step is. Tests: `a_command_of_rasp_looks_into_far_folders_when_its_step_does`, `a_command_of_rasp_is_cached_beside_a_path_that_cannot_be_worked_out`. They compare seven commands with their steps and with another command, which still counts everything.
2. **A wrong "cached".** `rasp lint` and `rasp fmt --check` in a folder stayed cached when a `drizzle.config.*` outside that folder chose another SQL dialect for the files in it. What chooses a dialect counts by a part of the key of its own, and that part was written for steps only. Test: `a_command_of_rasp_runs_again_when_another_folder_chooses_another_sql_dialect`; before, only the two steps got another key.

Points of the reader: the merge is done, its cache tests ran on the merged result (below), and the report has no gap left (point 6). The question whether secrets can set the PATH: they come only from `env_file` and `needs_env`, and both make every program count. The other points are about the shell rules, which are not on this branch.

## What was wrong

The key of a `run` task counts every program that any input file names. A task whose command is only `rasp deadcode`, or `git ls-files -z -- '*.ts' | xargs -0 rasp fmt --check`, therefore counted the installed browsers as soon as one file named Playwright, and CMake as soon as one file started it. On a newer runner image both have another version, so the task ran again although it starts neither.

## What changed

1. `src/pipeline/own.rs` reads the command of a `run` task. When every part of it is understood and is one of rasp's own commands, the key counts what the built-in step of that command counts (variables, tools, settings at home and above, files around), plus the other programs on the line (`git`, `xargs`). The version of rasp is part of every key, as for the steps. Otherwise nothing changes.
2. `step = "deadcode"`: runs `rasp deadcode`, counts `git`, which is the only program it starts, and every file of the project. When the folder with rasp.toml is a part of a bigger npm or Cargo workspace, `rasp deadcode` reads that whole workspace, so its files count too. In the schema, the docs, `rasp tasks` and `rasp plan`.
3. The rule for all other commands is the same as before.

## What is read, and what is not

Read: `rasp`, `rasp check`, `lint`, `fmt`, `spell`, `loc`, `env check`, `schema validate`, `deadcode`, each with a short list of known options; `git ls-files` with `-z -c -o --cached --others --exclude-standard`; `xargs` with `-0 -r -n -P` behind it; `echo`, `set -e`, `set -eu`; joined by `&&`, `||`, `;`, `|` or a new line; plain words and quoted words.

Everything counts as before for: any variable, substitution, redirect (also `2>&1`), glob without quotes, brace, tilde, backslash, comment, `&`, subshell, function, alias, `cd`, `env`, `eval`, a path to rasp, a script, another program, an unknown option, an option that chooses files or a config (`--config`, `--staged`, `--changed`, `--affected`, `--online`, `--fix`), a path outside the project (also as a pattern of `git ls-files`, `:/` and `:(top)` included) or one that the files of the task do not hold, `rasp run`, `ci`, `deploy`, `audit`, `doctor`, `files`, `grep`, `i18n` and every other command.

It also counts everything when

- `rasp` on the PATH is not the rasp that computes the key (same file or same contents). Another rasp may start other things.
- the task sets `shell = "pwsh"`, `setup`, `env_file`, `needs_env`, or a variable in `env` other than `CI`, `NO_COLOR`, `FORCE_COLOR`, `CLICOLOR`, `CLICOLOR_FORCE`, `TERM`.
- a folder on the PATH is relative or empty, so `rasp` may be another file in the folder of the task.
- bash reads a file first (`BASH_ENV` with `shell = "bash"`), or a function named rasp, git, xargs, echo or set comes from outside (`BASH_FUNC_...`).
- xargs may hand over a file name that starts with a dash, which rasp would take as an option.
- `rasp lint` or `rasp fmt` loads code of the project: `js_plugins`, `jsPlugins` or `extends` of oxlint, `oxlint.config.*`, a Prettier or oxfmt config that rasp cannot read without Node.js, RuboCop (both), and for lint Cargo (build scripts, macros), Go (cgo), Dart, Terraform and Buf (plugins).

The last point is a choice: the built-in step `lint` counts only `cargo` and `rustc` for Rust although a build script can start CMake. A `run` command had counted CMake when a file names it, so dropping it there could give a wrong "cached". The built-in step is unchanged.

## May rasp follow only the script that `bun run check:types` calls?

No, not safely. The script is only the start of what runs. With made-up examples:

- `"check:types": "tsc -p . && node scripts/extra.mjs"`, and `scripts/extra.mjs` imports `./lib/film.mjs`, which launches Chrome. Following the script finds `node`, not Chrome; finding it needs every import, also computed ones such as `import(name)`.
- `"precheck:types": "cmake -B build"`. npm and bun run `pre` and `post` scripts by their name; the called script does not mention them.
- `"check:types": "run-p check:*"`. The called program chooses other scripts by a pattern, so all of them count.
- `"check:types": "turbo run types"`. The scripts of every package count, with the settings of turbo.json.
- `"check:types": "vitest --typecheck"`. `vitest.config.ts` names a browser provider, and the script does not.
- `.npmrc` with `script-shell=./tools/shell.sh`, or `bunfig.toml` with `[run] shell` or a preload, puts a file of the project before the script.
- `"check:types": "$TOOL --noEmit"` takes the program from a variable.

A safe version would be the reader of this change for the called script: follow it only when the script, its `pre` and `post` scripts and the settings above are plain, and when all that is left are rasp's own commands. Any other program reads files of its own, and then only the names in all files are on the safe side. Until then `inputs` is the way to leave files out.

## Proof

**The cause**, with the release build of the base (de3b7e76) and a made-up project of one TypeScript file, three `run` tasks (`rasp deadcode`, `git ls-files | xargs rasp fmt --check`, `rasp spell`) and one `fmt` step. The PATH holds made-up programs `google-chrome` and `cmake` that say another version on the second machine.

| Project                                                | Second run, same machine | Run with another Chrome and CMake                                                                        |
| ------------------------------------------------------ | ------------------------ | -------------------------------------------------------------------------------------------------------- |
| no file names a program                                | 5 of 5 cached            | 5 of 5 cached                                                                                            |
| `film.mjs` imports Playwright, `build.py` starts cmake | 5 of 5 cached            | 1 of 5 cached: the three `run` tasks and the group that waits for them ran again, the `fmt` step did not |
| the same with this change                              | 5 of 5 cached            | 5 of 5 cached                                                                                            |

**Child processes** (`strace -f -e trace=execve,execveat`, no daemon, an empty cache), in one project with TypeScript, shell, Markdown and schemas, and in one with every language that rasp reads:

| Command                                                      | Starts                                                                                                                                                                                           |
| ------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `rasp check`, `spell`, `loc`, `env check`, `schema validate` | nothing                                                                                                                                                                                          |
| `rasp deadcode`                                              | `git rev-parse --show-toplevel`, nothing else                                                                                                                                                    |
| `rasp fmt --check`                                           | nothing in the first; `node` for a Prettier config that needs it, and rasp itself for SQL, in the second                                                                                         |
| `rasp lint`                                                  | the pinned tools that rasp brings (ShellCheck, lychee, mago, clang-tidy), `java`; with Rust and Go files also `cargo`, `clippy-driver`, `go`, `vet`, `git`, which is why everything counts there |

The test `a_command_of_rasp_starts_no_program_but_the_ones_that_count` keeps this true: it puts a trap in place of each other program.

**Tests.** `tests/own_commands.rs` (18 tests, 52 forms of commands through `rasp plan`) and `src/pipeline/own/tests.rs` (9 tests, 130 refused forms, `.exe` names of Windows). Every task exists as a command and as a step.

- Red before: with the reader of commands switched off, 9 of the 14 tests written by then fail. The others describe what was right before and must stay so.
- Red without the guards: with a reader that takes every command that holds a name of rasp, 8 of those 14 fail, among them each test of a guard (forms, xargs names, PATH, functions of bash, another rasp, code of the project, git and xargs, the workspace around dead code).
- Another version of rasp: rasp built once as 0.1.10 and once as 0.1.11, `rasp plan` over 16 tasks (8 commands, 8 steps): every key differs.

**Instructions** (`scripts/bench.py count --limit 3`, both builds as in the job "No command gets slower", base 943f87ce against the last commit). All 31 commands are between -0.5 % and +0.1 %, and `bench.py` ends with code 0:

| Command      | Before      | After       | Change |
| ------------ | ----------- | ----------- | ------ |
| plan         | 38,425,245  | 38,423,769  | -0.0 % |
| run warm     | 35,844,961  | 35,866,962  | +0.1 % |
| watch        | 281,957,974 | 280,632,451 | -0.5 % |
| binary bytes | 199,894,744 | 199,925,456 | +0.0 % |

The benchmark holds no command of rasp alone. Such a command now costs what its step costs, measured with `rasp plan` in a made-up project of 200 TypeScript files, where nothing was known yet:

| Task                 | Before     | After      | Its step     |
| -------------------- | ---------- | ---------- | ------------ |
| `rasp spell`         | 75,890,221 | 9,454,919  | 9,058,178    |
| `rasp fmt --check`   | 76,117,299 | 51,847,717 | 51,043,367   |
| `rasp deadcode`      | 75,894,885 | 11,169,979 | 10,805,113   |
| `rasp lint`          | 75,888,048 | 88,294,607 | 87,425,342   |
| all four in one plan | 79,434,868 | 94,036,529 | not measured |

So `rasp lint` as a command needs 16 % more to plan than before and the other three need 32 to 88 % less. The price for `lint` is the one of the built-in step: it looks at every tool that a linter may start.

**Checks** on the last commit:

- The tests of the crates, without the vendored ones that CI leaves out too (`rasp-oxc-*`, `rasp-oxlint`): 3,001 tests, all pass. The tests of `rasp-cli`: 9,751 tests, 9,749 pass. The cache tests are among them: `own_commands` (18), `pipeline_far` (17), `pipeline_far_folders` (10), `pipeline_around` (13), `pipeline_inputs` (44) and `cache_honest`. The doc tests pass. The 12 vendored crates were not run.
- The two that fail come from the base, in files that this branch does not touch: `signals_heard` (see the top) and `a_comment_and_a_reference_in_the_style_of_a_drawing_are_those_of_xml` in `tests/html_and_json_rules.rs`. That one wants the finding in column 13 (`a.html:2:13`), and the program of the base alone says column 14, the place of the unit in `2pixels`.
- As a user that is not root: `honest_files` (34) and the 33 other programs that take a permission away, and the four cache programs of this area. All 38 pass.
- `cargo fmt --all --check`, `rasp fmt --check` and `rasp --deny-warnings` find nothing in the repository. clippy finds nothing in the files of this branch, and `cargo check --all-targets --target x86_64-pc-windows-msvc` passes once the line for `src/skipped.rs` is there (C parts replaced by empty objects, as no Microsoft compiler is here).

## Still open

- `rasp` installed through npm is a link to the program after the install script of the package ran, and then this change works there. Where install scripts are blocked (or on Windows, if the link is not made), a small Node.js script stays on the PATH. It is not the rasp that computes the key, so everything counts as before. The step is the way out: `step = "deadcode"`, `step = "fmt"`. This was read in `npm/rasp/install.js`, not tried.
- `2>&1`, `cd`, `rasp ci` and `--config` count everything. Each could be read later; each needs its own proof.
- `rasp deadcode` looks into `node_modules` for the programs that packages bring. Installed files that git ignores are in no key, neither for a command nor for a step; only the lock files and the marks of the package manager are. This is as before.
- Dead code of a project that imports files outside its npm or Cargo workspace (`../../other/a.ts`) does not notice a change there. This is as before, too.
- Nothing was run on macOS or Windows. The code for Windows passes `cargo check` (C parts replaced by empty objects, as no Microsoft compiler is here).

## For the release notes

A `run` task made only of rasp's own commands, such as `rasp deadcode` or `git ls-files -z -- '*.ts' | xargs -0 rasp fmt --check`, now counts only the programs that these commands start. Before, it ran again after every update of Chrome, CMake or another program that any file of the project names. rasp reads such a command strictly, and anything it does not understand still counts every program. Such a command also runs again when its step would: after a change in a folder that a manifest names only for `check`, `deadcode`, `lint` and `schema validate`, and after another file chose another SQL dialect. Dead code has a built-in step: `step = "deadcode"`. The keys of these tasks change once, so each of them runs one more time after the update.

READY 19c3e7597a1e004cd7517ad493f4a665b2c5e759
