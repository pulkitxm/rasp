# Own commands start nothing (OWN5)

State: work in progress, numbers of the tests and of bench.py still missing.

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
