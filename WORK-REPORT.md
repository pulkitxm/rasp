# RCF1: review of the config commits, `rasp config migrate`, `rasp.toml` and the docs

Started from `settings-with-review`. The 28 commits are named by the hashes of the task; on `wip-review-one-settings-file` they have other hashes, and they were matched by title.

**This can go out with the commits of this branch, once the job "No command gets slower" has confirmed `ci import`. Without the commits it cannot, because `rasp config migrate` deletes settings that were not moved and turns lint rules off for files that Biome checks.**

## The 28 commits

"Fails without it" says what the test of the commit does when the repair is taken out.

| Commit | What it does | Fails without it | Result |
| --- | --- | --- | --- |
| d177daaa5 | Globs with a wildcard reach a project below | Yes | Right for `*`. Wrong for `**` before the project (`**/web/made/**`, `packages/**/web/made/**`) and for a workspace with two wildcards. Repaired. |
| 4d6bf6356 | Python globs of a named file start in its folder | Yes | Right. The neighbour `[deadcode]` still began in the project folder. Repaired. |
| bf3aadf06 | `[lint.actions]` in a folder without a repository | Yes | Right. |
| 991877591 | A package denies its warnings from every folder | Yes | Incomplete: still exit 0 when only external tools have files, with `--quiet`, and in the lint step of a pipeline. Repaired. Two small gaps are open, see below. |
| 6c1332569 | Lists of a file type add up in nested files | Yes | Right. |
| ebde0cab0 | `-c ruff.toml` goes to the linter that reads it | Yes | Right. `-c=team.toml` and `-cteam.toml` were missed. Repaired. |
| d7dcbd585 | A file type glob that can never match is named | Yes | Wrong: it also refused `**/*.md`, which matches, and the move left it out. Repaired. |
| d5bfa116b | A mistake in a named rasp file is one of rasp | Yes | Right. |
| db03bfbd6 | knip.json is read beside a named file without `[deadcode]` | Yes | Right. |
| 79c3cc18f | A config path that is not UTF-8 after the equals sign | Yes: the unit test does not build without it | Right for files of rasp. A ruff file below such a path is given to both linters. Open, rare. |
| ab3d42f34 | The page says what `extends` does not bring along | No test: it only changes a page | True. It left out `deny_warnings`, which is on the page now. |
| 56614dc8c | The includes of Biome move with what they leave out | Yes | Incomplete: two lists were added up instead of joined, overrides ignored `files.includes`, and `*.js` meant every folder. Repaired. |
| ce7b5ef63 | biome.json stays when its linter is off and more is left | Yes | Right. |
| b2ad788ba | biome.json stays when an override cannot be moved | Yes | Right. |
| 3f61891ce | ESLint options that hold null are named | Yes | Right. |
| fa435c7c1 | Options that the linter refuses are left out | Yes | Right. |
| e5088caea | A second run finishes what the first began | Yes | Right for Biome. For Python a second run changed the line width and took over a config that was never read. Repaired. |
| 23ee7584a | Configs in folders further down are named | Yes | Incomplete: knip.ts, .depcheckrc, keys of package.json and the typos tables were missed. Repaired. |
| d1b093ad7 | A link comes back as a link | Yes | Right. |
| b094d53e4 | Windows line ends stay in rasp.toml | Yes | Right, also with mixed line ends. |
| b4dc6eaf4 | A config whose `extends` cannot be found stays | Yes | Right. |
| bdeb9d2b6 | The page says which rules `strict` leaves off | Yes | Wrong for two rules: `json-syntax` and `json-duplicate-keys` are on in `strict`. Repaired on five pages. It also made the skill file `rasp-config` longer than `tests/skills.rs` allows, so that test was red. Repaired. |
| 1a780a1eb | The rules that take options are counted | Yes | Right. |
| 6de726a66 | Every tool whose config rasp can take over is named | Yes | Right, but the README still named four. Repaired. |
| 2538083ab | The pages about languages name the tables of rasp.toml | Yes | Right. The Tailwind setting was missing. Repaired. |
| fa4d129d2 | The page says where rules from Biome do not look | No test: it only changes a page | Right. |
| 94eaf7c67 | The parity script reads escaped quotes | Yes, in `eval/test_bench.py` | Right. |
| 007f9d94a | The test of the speed check tells nine runs from three | It changes only a test, which fails for a median of 1 to 4 runs | Right for three. With a median of five it still passes. |

## What was found beyond the commits

Every row was proved with a program built from `settings-with-review` and a small made-up project, and is repaired in a commit of its own with a test that fails before it. "0.1.10" says whether the released version has the fault.

| Finding | What happened | 0.1.10 |
| --- | --- | --- |
| A section below a deleted one of setup.cfg | `[mypy]  # types` below `[flake8]`: `--remove-sources` deleted the mypy settings too and said nothing | **yes** |
| Line width in a second run | With `[tool.black]` and `max-line-length = 160`, a second `config migrate --remove-sources` set the width of the formatter to 160 and `rasp fmt` changed the code | **yes** |
| A second Flake8 or isort config | One in setup.cfg, one in tox.ini: a second run took over the one that Flake8 never read | **yes** |
| `exclude = '^/docs/'` of Black | Became `docs` in every folder, so `src/docs` was no longer formatted or linted | **yes** |
| `files.includes` and `linter.includes` of Biome | Added up instead of joined: rules reached files that Biome does not lint | no, new |
| An override of Biome | Reached files that `files.includes` leaves out | no, new |
| `*.js` in `includes` | Means the top folder in Biome, became every folder: a rule off there was off everywhere, and lint was green | no, new |
| `overrides[].json` of Biome | Its indent also reached JavaScript, CSS and YAML files | no, new |
| `web/biome.json` extends the one at the top | The one at the top was deleted | no, new |
| `organizeImports.enabled = false` of Biome 1 | Import sorting was turned on as an error | no, new |
| `jsxRuntime` and unknown parser keys | Left out without a word, file deleted | no, new |
| `labels: big-linux` in actionlint.yaml | Called imported, nothing written, file deleted | no, new |
| `deny_warnings` of a package | Exit 0 with only external tools, with `--quiet`, and in a pipeline | no, new |
| `**` and two wildcards in `[deadcode]` | Did not reach a project below, so left-out files were reported | no, new |
| `[deadcode]` of a named file | Globs began in the project folder, not in the folder of the file | no, new |
| `**/*.md` as a file type glob | Refused, although it matches | no, new |
| knip.ts, .depcheckrc, keys of a nested package.json, typos tables, prettier.config.js | Not named as unread; "Found no Prettier config" | no, new |
| `knip` in package.json | Could never be removed, because the lines below it moved | no, new |
| `prettier` in package.json beside .prettierignore | The ignore file was neither moved nor named, and a second run refused it | no, new |
| `-c=team.toml`, `-cteam.toml` | Went to the linters, which refused the file | no, new |
| An ESLint rule replaced by its TypeScript twin | Left out without a word | not tried |
| `exclude` under `[files]` with many packages | Time grew with files times packages: 2,000 packages 4.4 s, now 0.4 s | **yes** (80 s with 8,000) |
| A level alone in an ESLint override | `"no-console": "warn"` for `scripts/**` lost the `allow` of the rule, so `console.warn` was reported there; ESLint 8.57.1 reports nothing | **yes** |
| `.eslintrc.json` that a folder below still needs, and `eslintIgnore` | Deleted, or not named | **yes** |
| `exclude` of Flake8 | Became `extend-exclude`, so `rasp fmt` skipped those folders too | **yes** |
| `_pb2\.py$` or `/(app/gen)/` of Black | Became `_pb2.py`, which matches nothing, or the top folder alone: generated files were formatted | **yes** |
| `ignore` and `include` of Biome 1 | Held at the top only. Biome 1.9.4 matches them at every depth | no, new |
| Ctrl-C during the proof | The old file was gone and the move not proven. Now everything is put back | no, new |
| ESLint overrides in a second run | Added twice, so .oxlintrc.json stayed | **yes** |
| `./*.js` and `!keep.ts` in the `[fmt]` of a package | The first reached every folder below, the second did nothing | no, new |
| The pages | See the last commit | no, new |

The rows from "A level alone" on were pointed out by an independent reader, in a note on the wip branch that is deleted now, and each was proved here before it was repaired.

**For 0.1.11:** the rows with "yes" are in 0.1.10. The section of setup.cfg loses settings; the width, `^/docs/`, and the excludes of Flake8 and Black change or skip code; the ESLint rows change findings. The exclude of Black is the repair of `wip-right-answers-in-0-1-11`, taken over unchanged, plus `**/` before a path with several folders. Their commits touch `src/migrate/ini.rs`, `src/migrate/mod.rs`, `src/migrate/python.rs` and `src/migrate/eslint.rs`.

## What was measured

- **Repairs taken out:** a copy without the program parts of the 28 commits, with their tests: 25 tests in 9 files failed, at least one for each commit that has a test, and one more in `eval/test_bench.py`.
- **265 public projects** from npm and PyPI with 786 files that hold settings, run with the repaired program. Lint and formatting are the same whether the old files are kept or removed, in every project. Formatting is the same before and after the move in all projects with Biome, ESLint, Prettier, oxlint, knip or typos. In 41 of 70 Python projects it changes, because the settings of Black and isort are read only after the move. Lint differs in 81 projects for the same reason; only a few of these were read by hand. A dry run changed nothing and every rasp.toml could be read. Between the program before my repairs and after them, only the repaired cases differ: one `knip` key now goes, and a second run changes nothing in ipython.
- **Biome 2.6.12** on five made-up configs: `rasp lint` names the same files as Biome in all five, before my repairs in one.
- **The site** builds, 346 pages.
- **501 projects again**, the same archives, before and after the last eight repairs: 437 give the same move. The others differ as intended: `eslintIgnore` is named in 8, 14 configs of ESLint that a folder below reads stay, and globs of Flake8, Black and Biome 1 are written differently. In the 35 Python projects among them `rasp lint` finds the same in all, and `rasp fmt` reaches more files in 8.
- **Ctrl-C** at 60 moments of a move with four configs: no setting was lost and nothing was left behind. 49 runs were stopped and 11 had already finished.
- **The whole suite**: every file in `tests/` and the crates' tests ran once with this branch before the last eight repairs, partly with a debug build and partly with a release build. What failed has a reason outside of the branch: programs that are not installed here (Vulture, ripgrep, and the version of oxlint, ruff and prettier that `oxlint_parity`, `ruff_parity` and `fmt_js_unformatted` compare with); `html_and_json_rules` compares a time in milliseconds; `edited_meanwhile`, `edited_meanwhile_projects` and `fuzz_crashes` need a debug build and pass with one. Of these, `grep_parity`, `ruff_parity`, `fmt_js_unformatted` and `html_and_json_rules` fail in the same way with the program before my commits, and so does the help test of `oxlint_parity`. After the last eight repairs the test files of this area, `rust_killed_fix` and the 38 unit tests of `migrate`, `config` and `write` ran again and pass; the rest of the suite did not run again.
- **As a user that is not root:** `honest_files` 30 passed, `unchecked_files` 39, `left_files_fail` 53. `hostile_trees` did not finish within 100 seconds as that user; as root it passes. `ci_import`, `clang_tidy_sources`, `hard_links`, `rust_killed_fix`, `rust_unchecked` and `scoped_files` failed there because that user had no cargo, shellcheck, lychee or clang-tidy. `audit_fix`, `daemon`, `deploy` and `dart_parity` were not run as that user.
- **Formatting and clippy** pass, also clippy for `x86_64-pc-windows-msvc` with `scripts/clippy-elsewhere.py`. `cargo check` for Windows cannot run here, because a dependency needs the assembler of Microsoft.
- **Instructions** (`scripts/bench.py count`, limit 3%): all commands are within the limit except **`ci import` with 3.4%**. It does the same work: the numbers of allocations are equal, and a small function that is called 98,604 times was inlined in the program before and is not now. Both programs were built with 16 code units and without LTO, unlike the job in CI, so **that job has to decide**. This measurement also found a mistake of my own, `lint` with 85% more instructions, which is repaired in the commit about `deny_warnings`.
- Not checked: that every commit compiles on its own.

## Choices

- Two lists of `includes` that cannot be joined with certainty are named and biome.json stays, rather than guessing.
- When two configs of Flake8 or isort exist, the one in use stays too until the other is deleted by hand. Otherwise a second run would read the wrong one.
- The globs of `[deadcode]` in a named file begin in its folder, as the page about the configuration says for every table.

## Still open

- Files that Biome leaves out still get the default rules of rasp as warnings after the move, with Biome 1 and 2 alike. They fail no run.
- `exclude` of Black still becomes `extend-exclude`, which also stops linting there, as on `wip-right-answers-in-0-1-11`. `format.exclude` would be exact; both branches should change together.
- With `max-line-length` of Flake8 and no `[tool.black]`, the width of the formatter follows Flake8. It is named in the output and was left as it is, because existing tests ask for it.
- Ctrl-C on Windows takes the same way back. That code was checked with clippy and never run.
- `deny_warnings` of a package does not count with `-f stylish`, `default`, `checkstyle` or `agent`, where oxlint writes its report itself.
- `deny_warnings = false` in a package below a top folder with `true` is not followed when you run from the top: the run fails. That is the safe side.
- `--config=<path that is not UTF-8>/ruff.toml` goes to both linters.
- A mistake in a named `team.toml` is told as one of `rasp.toml` in the line about left-out files.
- Braces with a `/` in them, such as `{a/b,c}/**`, do not reach a project below.
- INI values with `;` or `#` behind them, `[a-c]` lines and several `target-version` of Black are named or read roughly, not exactly.
- A shared Prettier config that is not installed stops the whole move with exit 2. Nothing is lost.
- Not compared: `eslint.config.*` through `@oxlint/migrate`. An installed Biome was compared on five made-up configs only, not on the public projects.
- No run on Windows or macOS. The code for Windows was checked with clippy.
- A generated C file of 9 MB (`loop.c` of uvloop) keeps `rasp fmt --check` busy for more than 50 seconds, in 0.1.10 too. It is outside of this area.

## For the release notes

- `rasp config migrate` keeps the options of an ESLint rule when an override sets only its level, and keeps `.eslintrc.json` while a folder below still reads it.
- Folders that only Flake8 leaves out are still formatted, and an exclude of Black such as `_pb2\.py$` matches the same files as before.
- Ctrl-C during `rasp config migrate` puts the old files back.
- `./*.js` and `!keep.ts` in the `[fmt]` table of a package mean what they say.
- `rasp config migrate --remove-sources` no longer deletes the section below `[flake8]` or `[isort]` in setup.cfg when a comment follows its name.
- A second run of `rasp config migrate` no longer changes the line width, and no longer takes over a Flake8 or isort config that was never in use.
- `exclude = '^/docs/'` of Black leaves out the top folder alone.
- `rasp lint` is much faster in repositories with thousands of `rasp.toml` files and an `exclude` under `[files]`.
- `-c=file` and `-cfile` work like `--config file`.

READY 507949657ee470f53bbfe08289a2a642bdcba7f2
