# DCS: deadcode as fast as before, and a count for every command

Base: `origin/land-68` (99254c32d; its code is the code of wip-land-68 at 6c8c2a0dc). Main is ca7944cbe.

## The finish line

Reached. All counts are instructions under valgrind (`--tool=cachegrind --cache-sim=no`), one thread, an empty cache, `NODE_PATH` unset.

| Project | main | wip-land-68 | this branch | against main |
| --- | --- | --- | --- | --- |
| redux | 150.8 M | 210.8 M | 132.8 M | -11.9% |
| zustand | 153.7 M | 162.5 M | 104.8 M | -31.8% |
| citty | 81.5 M | 89.5 M | 61.3 M | -24.7% |
| withastro/astro | 9,450 M | 11,648 M | 5,530 M | -41.5% |
| storybookjs/storybook | 12,076 M | 15,058 M | 8,629 M | -28.5% |
| payloadcms/payload | 16,987 M | 21,898 M | 11,343 M | -33.2% |

- With `GITHUB_ACTIONS=true` the change is the same: redux -11.8%, zustand -31.8%, citty -24.7%; astro -41.5%, storybook -28.5%, payload -33.3%.
- Built as in the job "No command gets slower" (one unit, no LTO, aligned literals): redux -11.7%, zustand -32.9%, citty -25.5%, and the same within 0.1 points with `GITHUB_ACTIONS=true`.
- 20 more public projects, among them nuxt, vite, jest, react-router, TanStack/query, trpc, svelte and vue: between -76.6% (vite) and -0.2% (svelte).
- One project needs more than main: CorentinTh/it-tools, 414 M on main, 712 M on wip-land-68, 610 M here (+47.5%). It is not one of the projects of the finish line. wip-land-68 follows more files there than main and finds other results, and each of them asks for packages that are not installed. Each such name is looked for 14 times: with two resolvers, and with both again for the endings `native`, `ios`, `android`, `web`, `windows` and `macos`. I left that as it is: the answer depends on the `tsconfig.json` that owns each file, so an answer cannot be shared between files without a risk for the findings.

**Same findings.** `rasp deadcode` of wip-land-68 and of this branch gave the same bytes and the same exit code on 50 public projects in 7 ways each (plain, with `GITHUB_ACTIONS=true`, `--reporter json`, `--production`, `--strict --include-entry-exports`, `--include-entry-exports --exports`, and `--fix --allow-remove-files` with the diff it leaves): 350 of 350, each with an empty cache. Nothing is installed in those 50. zustand, citty and swr were compared once more with their packages installed: 21 of 21.

**Every command has its line.** `scripts/bench.py count` has ten new lines, which run on an application that bench.py writes itself (`app()`): twelve packages, Python tools, translations, schemas, workflows, tasks and a built site.

| Line | wip-land-68 | this branch | change |
| --- | --- | --- | --- |
| deadcode js | 566,982,475 | 110,284,244 | -80.5% |
| deadcode python | 112,205,191 | 112,204,999 | -0.0% |
| audit web | 16,042,753 | 16,041,681 | -0.0% |
| i18n check | 92,209,233 | 92,241,321 | +0.0% |
| schema check | 31,376,209 | 31,373,830 | -0.0% |
| run warm | 45,872,133 | 45,870,074 | -0.0% |
| plan | 45,719,312 | 45,722,861 | +0.0% |
| ci import | 54,165,597 | 54,187,536 | +0.0% |
| doctor | 49,629,498 | 49,628,765 | -0.0% |
| watch | 793,109,720 | 336,973,211 | -57.5% |

The whole count, run as in the job on four cores that do nothing else, takes 108 seconds instead of 58, so 50 more, and ends with exit code 0. The twenty lines that were there before stay between -1.3% and +0.2%, and the size of the binary does not grow. `lint warm` moves by 1.3% in either direction from run to run (one run gave -1.3%, the next +1.3%), with the same two values for both binaries. The first `lint cold` on a new machine downloads `lychee`; in that run the line was 1.3% lower for this branch, and in the next run, with `lychee` in place, it was +0.0%. The download is the likely reason, but I did not prove it. Both were so before this branch, and I left them.

Against main, `deadcode js` needs 80.1% fewer instructions and `watch`, which looks for dead code as well, 56.7% fewer. `ci import` needs 2.9% more, `audit web` 1.7% more and `doctor` 1.1% more than main; all of that comes from wip-land-68 and not from this branch.

How each line is measured: `schema check` is `rasp schema validate`, `ci import` is `rasp ci import --dry-run`, `run warm` finds all twelve tasks in the cache, `audit web` reads the folder `dist` without a browser. `watch` is stopped with SIGINT after it says that it checked the whole project; it fails when that never happens, and it is counted with the rasp that it starts.

The first form of the `watch` line had a fault of its own: `watch` lints the `run:` steps of the workflows with `shellcheck`, a program that rasp downloads when it is missing. The line then counted 141 M instructions of a foreign program, and a download on a machine without it. The application now turns the rule `actionlint/shellcheck` off, and a test checks that. With an empty home folder, none of the ten new lines downloads anything.

A second fault showed late: where `NODE_PATH` is set, `deadcode` looks for packages in that folder too, and `deadcode js` came to 231 M instead of 110 M for this branch, and 674 M instead of 553 M for main. A slower `deadcode` would then have been half as visible. The count now leaves `NODE_PATH` out, as it does with the variables of rasp. Test: `test_packages_of_the_machine_are_not_looked_for`, which fails without the fix.

`.github/workflows/ci.yml` did not have to change: its job already counts every line that bench.py knows, and its limit of 90 minutes stays.

## The causes, with numbers

Taken with callgrind before anything was changed.

- **Every glob was compiled again wherever it was used**: 49 of 210 M in redux, 2,100 of 5,800 M in TanStack/query. Of those, 693 M were the patterns of ignored workspaces, compiled once for each package folder.
- **The words of config files were judged again each time they appeared**, with about 20 names built for each: 44 M in redux.
- **The files of separate projects are read now**, such as the website of redux with its `.mdx` pages: 27 M for parsing them, 19 M of it for finding the code in the pages, much of that for writing blanks one character at a time.
- **The package of a file was found by comparing its path with every package folder**, and the new code asks for it on each resolved import: 494 M in query.
- **The patterns that switch plugins on** were built as regular expressions for each package again, about 700,000 instructions each.
- **The names of all packages were searched one after the other** in every file of a separate project: 151 M in query.
- **The front file of a package** was looked for again on every import of its bare name, and its `package.json` read and parsed each time; **a candidate file** had its folder resolved again for each of 14 endings. Together about 300 M in date-fns, which was 12% slower than main until then.

## Faults and fixes, one commit each

1. *Compile each glob and each pattern of dead code once.* A glob is kept for the whole run and compiled when the first path in its folder asks for it. Test: `a_glob_is_compiled_once_and_only_for_a_path_in_its_folder`.
2. *Find the workspace of a file by its folders* and *Remember the package that a folder belongs to.* Test: `a_file_belongs_to_the_deepest_package_around_it`.
3. *Blank the text around a script byte by byte.*
4. *Compare a path with the beginning of a glob before the glob is compiled.* `babel.config.{js,cjs}` is compiled only for a path that starts with `babel.config.`, and a plain name never. Test: `a_path_is_compared_with_the_beginning_of_a_glob_first`.
5. *Read the plain patterns that switch a plugin on without a regular expression.* Test: `an_enabler_reads_as_its_pattern`, which compares every such pattern of the plugin list with its regular expression.
6. *Look for tags only in a line that holds one.*
7. *Search the names of all packages at once.*
8. *Judge a word of a config once for each package.*
9. *Resolve the folder of a candidate file once for all its endings.* Test: `a_file_is_found_under_each_of_its_endings`.
10. *Look for the front file of a package once.*

None of the fixes changes a result, so a test of the output cannot fail without them. The tests of 1, 2 and 4 look at the new code itself: that a glob is compiled once and late, and that a package is found by the folders of a file. The tests of 5 and 9 guard the results. Fixes 3, 6, 7, 8 and 10 have no test of their own. What guards the speed of all of them is the new line `deadcode js` in the count, which fails when `deadcode` needs more than 3% more instructions than before.

## Checks

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: clean.
- `python3 scripts/clippy-elsewhere.py x86_64-pc-windows-msvc`: clean.
- All tests of the workspace, once, with `cargo nextest run` in place of `cargo test`: 9,177 tests, 9,080 passed, 97 failed, 13 skipped as ignored. All 97 were for want of a tool in the container, see below. I ran their test files again with the tools of the action `parity-tools`, and everything passed. The doc tests, which nextest leaves out, passed with `cargo test --workspace --doc`.
- The tests of deadcode, with knip 6.56.2 and vulture 2.16: 191 of 191.
- `python3 -m unittest discover -s eval`: all 256 pass on the final state. One failed before, see below. `scripts/test_test_parts.py` and `scripts/test_clippy_elsewhere.py` pass.
- 30 runs of each new test while the full test run kept the cores busy: 30 of 30, for the five new tests in Rust, for `test_speed_limit.py` and for `test_bench.py`.
- As a user that is not root: `tests/honest_files.rs` 26 of 26, and the 105 other test files at the top of `tests/` that change permissions. Of 103 the whole file ran and passed in the end. `sql_dialects` and `sql_safety` did not end within the 300 seconds I gave each file; of these two only the test that changes permissions ran, and it passed. The files `writers`, `replace` and `linked` of rasp-write, `buf_folders` of rasp-infra, and the unit tests of rasp-cli under `agents`, `audit`, `cache`, `child`, `hooks` and `tools` passed too.

## Every test that failed, and why

- `matches_knip_*` (27 tests), `matches_vulture`, 61 of `oxlint_parity`, 3 of `ruff_parity` and 4 of `grep_parity`: knip, vulture, oxlint, ruff and ripgrep were not installed. Passed with the pinned versions.
- `oxlint_parity help` and `help_short`, once more in the second run: my copy of oxlint had another file name, and the help prints it. Passed under the right name.
- `fmt_js_unformatted only_a_blank_line_after_a_node_stays_a_blank_line`: the container has prettier 3.10.2, the action pins 3.10.3, and the two print this file differently. Fails each time with the first, passes each time with the second.
- `test_bench.py test_only_fmt_rust_counts_the_programs_that_rasp_starts`: my fault. I had changed the arguments of `instructions()`. The old argument is back. The test now expects that `watch` counts the programs that it starts, next to `fmt rust`, and is named `test_only_fmt_rust_and_watch_count_the_programs_that_rasp_starts`.
- In the runs as another user, tests of 13 files failed at first because of how I had set that user up: no certificates of the proxy, no cargo, no right to write in cargo's temporary and target folders, and the toolchain in the closed home folder of root. The files are `ci`, `ci_import`, `clang_tidy_commands`, `daemon`, `edited_meanwhile_projects`, `file_changed_while_running`, `honest_lint_real`, `lint_rust_workspaces`, `lsp`, `missing_tools`, `pipelines`, `rust_killed_fix` and `rust_unchecked`. All pass with that set right.

## Not tried, and choices

- macOS and Windows themselves. The code was linted for Windows with `scripts/clippy-elsewhere.py`; plain `cargo check --target x86_64-pc-windows-msvc` needs the C compiler of Microsoft, which the container does not have.
- `wip-speed-parity` compares commands with the programs they replace; it changes neither `src/deadcode` nor `bench.py`, so nothing here repeats it.
- The caches of globs and patterns live as long as the process. In a long `rasp watch` or in the editor they grow only with new patterns in configs, never with files.
- More could be saved, but was not needed: config files are parsed up to six times, and each package walks its own folder for configs and for styles.
- Main moved to 6d9502287 (#1034) while I finished. All numbers and checks here are against main at ca7944cbe and on top of land-68 at 99254c32d; nothing was built or tested on the new main. Merging land-68 alone into the new main already gives 18 conflicts. My commits add one, in the imports of `src/deadcode/js/config.rs`: keep the line `use super::super::glob::{compile, expression};`. The two conflicts in `src/deadcode/js/mod.rs`, about the field `names`, are between land-68 and main. After that merge, the count and the comparison of findings should run once more.
- `wip-deadcode-speed` could not be deleted: the server refused the push that deletes it (HTTP 403), twice. It holds an older state of the same work and nothing that is missing here, so it can be deleted.

FIX READY 8bf4feebdd9823590158c297c15c71ac7773d0c9
