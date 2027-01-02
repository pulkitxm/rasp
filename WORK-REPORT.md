# From 0.1.10 to 0.2.0 (UPG5)

Not finished: the session was asked to end. Another session continues from here. Base: `one-settings-file-and-more-rules` at `5a9b02bf`.

The draft of the release notes is `RELEASE-NOTES-0.2.0.md`. The sections "Still open" and "Half done" below say what is missing before this work can be called ready.

## What was compared

The released program 0.1.10 and a program built from the base, both as a user that is not root, each with its own home folder.

- 208 public projects: 1 with a `rasp.toml` (rasp itself), 124 with settings of other tools, 84 with neither. That is 209 clones; `nvm-sh/nvm` was left out, because ShellCheck needs more than 3.6 GB for `nvm.sh`.
- 55 copies of them with a committed `rasp.toml` that 0.1.10 accepts, from 7 templates: comments, fmt, lint, off, strict, strictest, tasks. The copy of googletest was left out.
- Commands that only read: `rasp`, `check`, `fmt --check`, `lint`, `deadcode`, `spell`, `audit web --static-only`, `run`, `ci`, `hooks list`, `tasks`, `plan`.
- Commands that write, with the changed files compared: `fmt`, `check --fix`, `lint --fix`, `spell --fix`, `hooks migrate`, `config migrate`.
- 951 samples of `rasp.toml` from the docs and tests of 0.1.10, with 16 commands each.

The programs of clippy, `go vet` and `dart analyze` were not installed for that user, in neither run.

| Command                                         | Same in both, of 263 |
| ----------------------------------------------- | -------------------: |
| audit, deadcode, hooks list, tasks, spell --fix |                  263 |
| spell                                           |                  261 |
| hooks migrate                                   |                  260 |
| plan                                            |                  259 |
| check --fix                                     |                  254 |
| check                                           |                  252 |
| fmt, fmt --check                                |                  222 |
| lint                                            |                  211 |
| lint --fix                                      |                  210 |
| run                                             |                  195 |
| ci                                              |                  193 |
| config migrate                                  |                   28 |

These numbers are from before the repairs below. `config migrate` differs nearly everywhere because its last line names more tools now.

## Differences that are wanted, and in the release notes

- Scripts without an extension are read by their first line. This is most of the difference in `fmt`, `lint`, `run` and `ci`. `encode/starlette` goes from passing to failing in `rasp lint`, and rasp itself in `rasp fmt --check` (`npm/rasp/bin/rasp`). `lynis` and `mssql-docker` go from exit code 1 to 2, because of `&>` under `#!/bin/sh`.
- `json-duplicate-keys` is an error by default. `jasontaylordev/CleanArchitecture` fails now, with a true finding (`"version"` twice in `.devcontainer/devcontainer.json`).
- `no-comments` reads many more languages, and no HTML comments in code examples of Markdown.
- Swift: 2,011 findings of SwiftLint fewer, where `rasp fmt` writes just that, and 676 findings of swift-format more, where a `.swift-format` exists.
- `rasp fmt` names what it leaves out.
- `lynis`: the first `rasp lint` takes about 90 seconds instead of 0.3, because ShellCheck itself needs 84 seconds for `include/binaries`. The second run took 0.05 seconds.

No key of the settings is gone or has another meaning: the comparison of both schemas shows 0 removed, 0 changed and 462 new keys. All valid samples behave the same.

## Repaired here, each with a test

- **A wrong setting names its file and line**, also one further up and one in a table that only one command reads. No line is named when more than one place fits. `src/config/place.rs`, `tests/config_wrong_values.rs`.
- **The skill files of 0.1.9 and 0.1.10 are brought up to date** by `rasp init --agents`. Four of the six had changed and were taken for files of the user, so they would have stayed old for good. `src/agents/parts.rs`, `tests/agents.rs`.
- **Notes in JSON may repeat**: `_comment`, `__comment` and `$comment` with text, and `comment` in a file whose name starts with a dot. `airbnb/javascript` had 47 wrong errors from that and passes again.
- **Comments that another program reads** are no findings of `no-comments`: `rtl:ignore`, `#MISE`, `#USAGE`, `<!--#if -->`, `//#if` in JavaScript and TypeScript only, `// ignore:rule` in Dart only.
- **Comments in a `<style>` of an XML file** are found again. 0.1.10 found them, the base lost them (`square/picasso`, `styles.xml`).

`READ-FIRST.md`: points 7 and 8 were proven and are repaired in the commit "Name a line of a wrong setting only when it is certain, and keep the new exceptions narrow". The file stays, because its other wishes are not done: the move to the new base, and the updates from 0.1.9 and from 0.1.11.

## Cache, background process, hooks

With the program exchanged at the same path, once for a build that also calls itself 0.1.10 and once for one that calls itself 0.2.0:

- `check`, `fmt --check`, `lint`, `spell` and `deadcode` print the same as a run without any cache, cold and warm. `rasp run` takes nothing from the cache of 0.1.10 when the version differs.
- A running background process of 0.1.10 is not asked by the new program. `rasp daemon stop` ended both.
- Hooks that 0.1.10 installed start the new program, stop a bad commit and let a good one pass, also before a push. `hooks install` and `init --local-ci --agents` can be run again.

Seen on one project (lefthook) and one small made-up one.

## `rasp config migrate`

For the 56 projects of the corpus (copies included) where it moved something, the findings of `check`, `fmt --check`, `lint`, `spell` and `deadcode` were compared before and after `--remove-sources`, apart from its own proof. Differences that matter:

- **Flake8's `exclude` also leaves files out of `rasp fmt`.** Seen in `duckdb/dbt-duckdb`; `psf/black` and `nvbn/thefuck` also find less in `rasp fmt` afterwards, which fits but was not looked at one by one. 0.1.10 does the same. Not repaired here, because the move belongs to `migrate-battle-5`.
- `rasp deadcode` can name a Prettier plugin as unused once `.prettierrc` is gone (`sveltejs/svelte-devtools`, `neohtop`). That is true, since rasp does not use it.
- When `eslint.config.js` cannot be loaded, the command stops with exit code 2 and moves nothing else. 0.1.10 does the same.

## Half done

- **Instructions.** No count was made: the builds for `scripts/bench.py count` had not finished. So it is not shown that no command needs more than 3 percent more than the base. The release notes have no section about speed. They do not say that `react-admin` needs 8 percent more with both comment rules on, because this was not measured here.
- **Time.** 0.1.10 was the released build and the other one a build without link-time optimisation, so the times say nothing in general. Slower by more than 20 seconds, and not explained: `google/leveldb` lint (14 to 73 seconds) and `btop` lint (29 to 51). Other work ran beside it. `pgFormatter` `fmt --check` was the same when it ran alone (45 and 44 seconds).

## Still open

- `cargo test --workspace --no-fail-fast`, the check for Windows, and the tests that take a permission away as a user that is not root: none of them was run.
- `docs_examples` last ran before the last two changes of `src/config/place.rs` and `src/rules.rs`.
- The editor server of 0.1.10 whose program is replaced while it runs was not tried. Recorded results of `rasp ci --record` were only seen to work, not compared.
- The comparison of all projects was not run again after the repairs, only the 11 projects where `rasp check` had differed.
- `rasp lint` can print the findings of two files in another order from run to run. 0.1.10 did so in 1 of 8 runs.
- The commits are not yet put in order. Three of them repair or complete an earlier one of this branch.

## For the release notes

- All of `RELEASE-NOTES-0.2.0.md`. Its numbers, more than 160 of 208 projects the same in `rasp run` and 3 that fail now, are from before the repairs, with `airbnb/javascript` counted as passing again.
- "A paused rasp no longer calls healthy tools timed out" is not in the notes, because the base does not have that repair. It is in `wip-steadier-tools-2` (`4971a0a0`, `fa091e01`). Add the sentence when that is merged.
- "Flake8's `exclude` also leaves files out of `rasp fmt`" belongs in the notes as a known fault if `migrate-battle-5` does not repair it in time.

## Proven by

- `cargo clippy --all-targets -- -D warnings` is clean.
- `config_wrong_values` 8 of 8 and `agents` 65 of 65. `comments_of_other_languages` 11 of 11 and `native_rules` 24 of 24, before the last change of `src/config/place.rs`.
