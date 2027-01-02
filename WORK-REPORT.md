# Own commands start nothing (OWN5)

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

**Tests.** `tests/own_commands.rs` (15 tests, 52 forms of commands through `rasp plan`) and `src/pipeline/own/tests.rs` (9 tests, 130 refused forms, `.exe` names of Windows). Every task exists as a command and as a step.

- Red before: with the reader of commands switched off, 9 of the 14 tests written by then fail. The others describe what was right before and must stay so.
- Red without the guards: with a reader that takes every command that holds a name of rasp, 8 of those 14 fail, among them each test of a guard (forms, xargs names, PATH, functions of bash, another rasp, code of the project, git and xargs, the workspace around dead code).
- Another version of rasp: rasp built once as 0.1.10 and once as 0.1.11, `rasp plan` over 16 tasks (8 commands, 8 steps): every key differs.

**Instructions** (`scripts/bench.py count`, both builds as in the job "No command gets slower"). `bench.py` has no "run cold", so a small script outside the repository gave it two more lines for this measurement: `run` with an empty cache, and `plan` of a project whose tasks are four commands of rasp alone. The benchmark itself is unchanged.

| Command                             | Before     | After      | Change |
| ----------------------------------- | ---------- | ---------- | ------ |
| plan                                | 37,321,626 | 37,327,134 | +0.0 % |
| run warm                            | 34,719,473 | 34,734,528 | +0.0 % |
| run cold                            | 72,138,880 | 72,204,757 | +0.1 % |
| plan of four commands of rasp alone | 66,306,871 | 66,980,783 | +1.0 % |

Every other command of the benchmark, with `--limit 3`, measured one small step before the last commit (the table above is from the last commit): between -0.0 % and +0.3 %, except `fmt rust` with +1.3 % (its count moves by one percent from run to run, says the script). `bench.py` ends with code 0. The binary is 30 KB bigger (+0.0 %).

**Checks.** On the last commit: `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and `cargo check --all-targets --target x86_64-pc-windows-msvc` pass.

`cargo test --workspace --no-fail-fast`: all 941 test programs and the doc tests ran (the first 72 with this command, the others of the same build three at a time, as one after another would have taken hours). The run was made with the state before two small edits, which do nothing on Linux: the rule for empty entries of the PATH on Windows, and the layout of one page of the docs. The tests of the area ran again after them. 939 programs pass. Four of these need Knip, ripgrep 16 and Ruff, and pass with the versions of `scripts/install-parity-tools.sh`. The two that fail have nothing to do with this change:

- `skills`, `every_skill_is_short_and_named_after_its_folder`: the `rasp-config` skill has 455 words and may have 449. The file is the same on the base.
- `html_and_json_rules`, `a_byte_mark_moves_no_finding_in_a_page`: compares two outputs with their times, such as `2 files, 6ms` and `2 files, 12ms`, so it fails whenever the two differ.

Tests that take a permission away ran once more as a user that is not root: `honest_files` and 21 other files, all pass.

## Still open

- `rasp` installed through npm is a link to the program after the install script of the package ran, and then this change works there. Where install scripts are blocked (or on Windows, if the link is not made), a small Node.js script stays on the PATH. It is not the rasp that computes the key, so everything counts as before. The step is the way out: `step = "deadcode"`, `step = "fmt"`. This was read in `npm/rasp/install.js`, not tried.
- `2>&1`, `cd`, `rasp ci` and `--config` count everything. Each could be read later; each needs its own proof.
- `rasp deadcode` looks into `node_modules` for the programs that packages bring. Installed files that git ignores are in no key, neither for a command nor for a step; only the lock files and the marks of the package manager are. This is as before.
- Dead code of a project that imports files outside its npm or Cargo workspace (`../../other/a.ts`) does not notice a change there. This is as before, too.
- A file READ-FIRST.md came onto `wip-own-commands-start-nothing-5` while this work ended (commit 943e02c3, not made here). Its point 6, the unfinished report, is done. Its question whether secrets can set the PATH: they come only from `env_file` and `needs_env`, and both make every program count. It also asks to move this work onto `wip-settings-with-all-reviews`. That was not done, because the order for this work names `settings-with-review` as its base. A trial merge with 778f0d05 has one conflict, the list of names taken from `discover` in `src/fmt/mod.rs`: keep both sides.
- `wip-own-commands-start-nothing-5` still exists: GitHub refused its deletion with 403. It holds nothing that is needed besides that file.
- Nothing was run on macOS or Windows. The code for Windows passes `cargo check` (C parts replaced by empty objects, as no Microsoft compiler is here).

## For the release notes

A `run` task made only of rasp's own commands, such as `rasp deadcode` or `git ls-files -z -- '*.ts' | xargs -0 rasp fmt --check`, now counts only the programs that these commands start. Before, it ran again after every update of Chrome, CMake or another program that any file of the project names. rasp reads such a command strictly, and anything it does not understand still counts every program. Dead code has a built-in step: `step = "deadcode"`. The keys of these tasks change once, so each of them runs one more time after the update.

READY f11cf7062658c1012067b52771ef8ffcba3c4104
