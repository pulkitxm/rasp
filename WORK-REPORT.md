# join-tools-for-0-2-0 (WK10)

Nine finished works and the later repairs of the base are joined in one branch for 0.2.0. Base: origin/settings-with-all-reviews (8274f3c7). STATE

## The branches

| Branch | Taken up to | In? | Why, and what was left out |
| --- | --- | --- | --- |
| wip-check-the-new-base (WK3) | e8eb1773 | in | repairs of the base, named there as tested; b296aef0 only renames what this branch had renamed for clippy |
| wip-read-the-new-base | a0b0f276 | in | the same; both readings of src/workspaces/far are joined |
| wip-open-points-of-the-review-8 | 6f1cae2d | in | all open points that are finished there |
| wip-open-points-of-the-review-8-next | 86375f8d | in | waited for windows-and-signals-2, which is here |
| steadier-tools-2 | e417bb62 | in | without 8a2c5a7a: it only raises the time limits of two tests |
| wip-faster-and-smaller | 9e399c76 | in | without e66e5c21 (programs for Linux without unwind tables): the musl programs are not proven |
| say-why-on-top-8 and its -next | f934202d, b0abab34 | in | no digest of a secret is kept that can be guessed |
| cached-behind-a-setup-task | bb784c5f | in | moved from 0.1.10 by content; the docs name what it leaves out on purpose |
| own-commands-start-nothing-5 | f11cf706 | in | |
| windows-and-signals-2 | d4fb2fbc | in | needs the macOS and the Windows job of CI |
| strict-and-clean-2 | 0a6a4ef7 | in | reader points 1 to 6 and 8 are repaired; 7 is open, see below |
| yaml-and-markdown-rules-2 | 2a75adfa | in | reader points 1, 2, 3, 5 and 7 are repaired; 6 is so on purpose |

Trial workflows, notes and files such as READ-FIRST.md of these branches are left out.

## What was decided where two branches met

- `rasp plan` keeps what it learned about programs, as steadier-tools-2 wanted; the test of its digests follows that.
- The setting of a SQL dialect counts for a step of rasp too, not only for a command: own-commands-start-nothing-5 and the base each had one half.
- A page with template tags has one sentence, that of strict-and-clean-2; the docs show it.
- Suggestions of the Biome rules stop at the size limit of a file, so above it the order of two suggestions can differ from one part alone.

## Found by the tests and the readers of the joined state, and repaired

| What | Found by |
| --- | --- |
| The early key of a setup task missed the version files, `CI` and `JAVA_HOME` | reader |
| The files that git ignores were not counted for `run = "rasp lint"` | reader |
| A command of rasp behind a setup task was not reused on a fresh machine | reader |
| `git ls-files` counted the whole commit | reader |
| No reason named a changed script or the state of git | reader |
| A task in an ignored folder took the files that another reading had found | reader |
| A Cloudflare key was found only when its name had one way of writing | reader |
| Suggestions could hold many times the size limit in memory | reader |
| A Python file whose fix could not be written was named twice and did not count as checked | crash_proof |
| The last line of `rasp fmt` named a reason twice | docs_examples |
| The reason of a rerun named a file that a changed task had just written, before the task | docs_examples |
| The tests for every pair of options did not know that `--staged` refuses what it cannot judge | cli |

## Tests and measurements

TESTS

## Still open

- windows-and-signals-2: the tests for macOS and Windows have to run in CI. Here only clippy for both ran.
- steadier-tools-2: starts side by side on macOS were not tried.
- The cost of a lock for each listing of a folder on Windows is not measured.
- strict-and-clean-2, reader point 7: the day after which a token counts as expired is fixed at the start of 2027.
- say-why: names of inputs are kept as SHA-256 in the folder of names, and a CI machine with a fresh home has no key, so it cannot name a reason.
- own-commands: the start script of npm, `2>&1`, `cd`, `rasp ci` and `--config` still count as a command that may start anything.
- open points: a hook with `stash_unstaged = false` and `fmt --check --staged` read the text on disk; an ignored file that appears later is not counted.
- cached-behind-a-setup-task: `~/.cargo/config.toml`, the settings of Gradle in the home folder and, for built-in steps, `JAVA_HOME` are not in the early key.
- In a repository with reftable a changed commit is named "a branch or tag in git".

## For the release notes

- `rasp lint` uses the levels of Biome with `preset = "strict"`, and a preset in a package counts for lint. `biome-ignore` comments silence these rules.
- `secrets` reads tracked files also when git ignores them.
- New rules for CSS, HTML and JSON: `css-syntax`, `html-syntax`, `json-syntax`. A `.jsonc` file or a tsconfig that does not parse is an error now. A page with template tags is named and not checked.
- YAML that does not parse and keys that stand twice are errors by default. Off with `"yaml/syntax" = "off"` and `"yaml/duplicate-keys" = "off"` under `[rules]`, or `exclude` under `[lint.yaml]`. 27 more rules for YAML and 53 for Markdown can be turned on with `[lint.yaml]` and `[lint.markdown]`. `rasp config migrate` reads the configs of yamllint and markdownlint.
- `rasp check`, `lint` and `spell` with `--staged` end with 2 when a staged file has another text on disk, and every command does so when a merge is not finished.
- Ctrl-Z, `fg`, Ctrl-C and a closed terminal reach everything that a run started.
- More counts for the cache of a task, so every task runs once more after the update. `git ls-files` alone no longer counts the commit.
- A task that runs again says why, in the report, in `rasp plan` and as `why` in JSON. The first run after the update cannot say it. rasp keeps a random key for it in `~/.local/state/rasp/last-runs.key`.
- A task behind a setup task is reused on a fresh machine. The docs name what is not reused on purpose.
- A command of rasp in `run` counts only the programs that it starts. `step = "deadcode"` is new.
- The steps of `rasp run --config FILE` read that file too, and the configs in folders below it count as always.
- `rasp audit web --fix` turns PNG into WebP and more; off in `[audit.web.static.rules]`.
- The last line of `rasp fmt` says why files were skipped. `[fmt.swift]` takes a tab width up to 255. `strict` and tables under `[fmt]` format what biome.json leaves out.
- `rasp config migrate` writes `exclude` of Black into `[tool.ruff.format]` and keeps `noConstantCondition`.
- On Windows a file that rasp replaces is never missing for a moment, and a file that another program has open is replaced too.
