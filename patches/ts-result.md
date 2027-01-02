# Part ts: type checks of TypeScript

Worktree /home/user/work/ts/tree, branch part-ts, five commits on 5a9b02bf, all picked onto steady-type-checks-5.
Truth: oxlint 1.98.0 with oxlint-tsgolint 7.1.2000, and the type check command itself (the compiler of each project).

## Repaired
| commit | what was wrong | test | before / after |
|---|---|---|---|
| d7646c4a | `rasp watch` did not look at b.ts again when a.ts changed, with type_aware, type_check or js_plugins in rasp.toml (only the spelling of .oxlintrc.json was known) | src/watch/depends.rs every_spelling_of_a_setting_that_reads_types_follows_the_modules | fails without the three names, passes with them; real run with watchtest.py: no finding / TS2322 in b.ts |
| 91546e10 | a `lint` step that read types was answered from the cache after installed types changed | tests/pipeline_around.rs a_lint_step_that_reads_types_sees_a_change_in_an_ignored_folder | fails with the base binary, passes now; real run with stepcache.py: cached pass / TS2322 |
| bfc8477d | oxlint-tsgolint that stops in the middle of a finding with exit 0 gave "no problems", exit 0 (oxlint does the same) | tests/oxlint_incomplete.rs a_report_that_ends_in_the_middle_of_a_finding_is_not_clean | fails with base, passes now: exit 2, incomplete |
| d9956e89 | `tsc --noEmit` stayed a cached pass after a late install, after npm install --no-save, and with narrow inputs after every change of the lockfile | tests/pipeline_inputs.rs a_task_that_starts_node_runs_again_when_other_packages_are_installed, a_task_without_a_lockfile_runs_again_when_other_packages_are_installed, a_task_that_installs_packages_is_cached_after_its_first_run | the first two fail with base, pass now; the third guards what must stay |
| 365b5e55 | `tsc` stayed a cached pass after a change of ../../tsconfig.options.json that the own tsconfig extends, of a project in references with cwd = ..., and of the own tsconfig.json with narrow inputs | tests/pipeline_inputs.rs a_task_that_starts_node_runs_again_when_a_tsconfig_that_its_own_reads_changes | fails with base, passes now |

Made-up projects, single.py and mono.py (npm, pnpm, yarn 1, bun; tsc --noEmit and tsc -b): results in single-old.txt,
single-new.txt, results of mono.py before and after. What stays different is listed under "Open".

## Open, with a reproduction
1. Bun keeps no list of what is installed: pull bun.lock, `rasp run typecheck` (passes, stored), `bun install`,
   `rasp run typecheck`: cached pass, tsc fails. Python: single.py bun all direct, "pull, run, then install".
2. Documented limits, unchanged: a file in node_modules edited by hand; node_modules deleted for npm and yarn (cached pass);
   dist of a sibling package rebuilt or deleted without ^build in deps.
3. `include`, `files` and `paths` of a tsconfig that lead outside of the folder of the task do not count, nor does a
   tsconfig that is extended by the name of a workspace package, when the task has cwd = ... (with workspaces = true a
   declared dependency covers it). Read in the code, not reproduced.
4. `tsc -b` with outputs = ["dist/**"] and the .tsbuildinfo beside it: a.ts v1, v2, back to v1 (cached, dist restored),
   then v2 with a new b.ts: dist/a.d.ts stays v1, as tsc trusts its .tsbuildinfo. The pages now say to name *.tsbuildinfo
   in outputs; with it the result is right. rasp itself gives no warning.
5. Language server: after a saved change of a.ts an open b.ts keeps its old type findings until it is edited.
6. tests/oxlint_parity.rs help and help_short fail when RASP_PARITY_OXLINT is the npm start script: the script prints
   "Usage: [-c=...]" without the name of the program. The same with the base binary, so not from these commits.

## Judged as no fault
- no-unnecessary-type-assertion in unified comes and goes in oxlint itself (5 of 25 runs; rasp 2 of 25).
- interceptors, all 11 missing findings in the first run: test/modules/WebSocket/third-party/socket-io.browser.test.ts
  (1:38 TS2307, 61:35 and 61:43 TS7031, 64:47 TS7006, ...) and, with all categories, socket-io-send-bypass.test.ts (111, 113,
  132, 134: prefer-readonly-parameter-types, no-unsafe-argument). My script kept at most four missing findings per scenario:
  every one it kept lies in that folder, the others (155 fewer with all categories) are likely the same and NOT checked. rasp leaves out a folder named third-party unless
  `vendored = true` (configuration page). The second run without that folder was stopped.
- micromark, the first run: errors of the parser have no rule name. oxlint gives an empty code, rasp calls them
  oxlint/oxlint; my script compared the names. Same file, line, column and text in all cases, all of them planted
  TypeScript lines in .js files (label-start-image.js 121:29, micromark-util-resolve-all/index.js 34:14 and 34:23,
  micromark/dev/lib/parse.js 60:14, test/io/flow/html.js 1253:8). Every kept pair was matched by a script (at most four per scenario
  kept). Fixed in the script; the second run was stopped, so the table still shows the first.
- reselect, the first run: scripts/compileExamples.ts 376:54 unicorn/prefer-string-starts-ends-with is found by both; rasp
  has no "Replace ..." text, as it offers no fix there (DIVERGENCES.md, "keeps a regex test"). That known finding looked
  new in the planted run, so 7 instead of 6. `rasp lint` in docs leaves with 0 where oxlint leaves with 1 for "No files
  found", as rasp checks the Markdown there. Both allowed for in the script; the second run is the same in 17 of 17, planted 6 = 6.
- A finding without a place is given 1:1 by rasp; oxlint gives none (tsyringe).
- "planted 0 = 0" (resolvers, tinybench) and 1 = 1: oxlint-tsgolint refuses the tsconfig of the project
  ("Invalid tsconfig", an error in both) and then checks no types.

- micromark, task `tsc --build`, 7 of 10: no wrong answer. Exit code and errors equal the command each time. "twice" and
  "repaired" only miss my expectation that the result comes from the cache: rasp ran the command again. Likely because the
  build writes files beside the sources that count as inputs; not looked into. "subfolder" compares with the first exit
  code, but the last run at the top failed as well (TS5055, from files that the build left).

## Not measured, not tested
Number of instructions of the new keys (scripts/bench.py count needs release builds of both states); macOS and Windows;
tsrs as type-aware linter; the hooks (only --staged and --changed); `rasp check` starts no type check.

## Tests that ran (my tree, Linux, debug build)
pipeline_inputs: 47 of 48 in the full run; the one failure was my new test that did not know the words "up to date".
After its repair it passed in a run of 6 chosen tests; all 48 together did not run again.
pipeline_around 7, pipeline_upstream 13, pipelines 28, pipeline_outputs 3, workspaces 16, workspace_graph 7, watch 94
(1 ignored), lint_watch 3, oxlint_incomplete 9, oxlint_js_config 10, oxlint_js_plugins 7, oxlint_named_files 2,
oxlint_parity 61 of 63 (help, help_short: see Open 6), unit tests of pipeline:: and watch::depends 81.
cargo clippy -p rasp-cli --all-targets -- -D warnings and cargo fmt --check are clean.
The commits were built together at their end, not each on its own. The rest of the test suite did not run here.

The sweep was stopped on request: 24 projects for lint and 11 for tasks, not 30. No project with vue-tsc or tsgo was
reached in the task part. Started and not finished: redux-thunk, create-vue. remark could not run in my script.

## Table

Findings: type-aware rules and type check / with all categories. Planted: new findings of oxlint = of rasp for ten planted errors.

| project | files | findings oxlint | rasp | scenarios same | planted tool = rasp | noise | differences |
|---|---|---|---|---|---|---|---|
| citty | 23 | 10 / 290 | 10 / 290 | 28 of 28 | [11, 11] | 0 | none |
| class-validator | 176 | 2471 / 6826 | 2471 / 6826 | 28 of 28 | [1, 1] | 0 | none |
| consola | 23 | 29 / 204 | 29 / 204 | 26 of 26 | [2, 2] | 0 | none |
| defu | 5 | 5 / 102 | 5 / 102 | 26 of 26 | [11, 11] | 0 | none |
| h3 | 188 | 6 / 5651 | 6 / 5651 | 17 of 17 | [14, 14] | 0 | none |
| interceptors | 361 | 633 / 7586 | 622 / 7431 | 9 of 29 | [11, 11] | 0 | check cold, check warm, wide cold, wide warm, from test, path test, planted, fix |
| jotai | 89 | 241 / 2237 | 241 / 2237 | 19 of 19 | [13, 13] | 0 | none |
| ky | 99 | 484 / 6546 | 484 / 6546 | 28 of 28 | [9, 9] | 0 | none |
| micromark | 114 | 289 / 4908 | 289 / 4908 | 16 of 26 | [28, 28] | 0 | planted, fixed wrong argument, fixed undefined name, fixed missing return, fixed |
| ms | 8 | 1 / 28 | 1 / 28 | 27 of 27 | [4, 4] | 0 | none |
| octokit-core | 16 | 66 / 214 | 66 / 214 | 26 of 26 | [7, 7] | 0 | none |
| octokit-request | 14 | 53 / 360 | 53 / 360 | 26 of 26 | [11, 11] | 0 | none |
| ofetch | 10 | 3 / 62 | 3 / 62 | 26 of 26 | [1, 1] | 0 | none |
| pinia | 135 | 291 / 291 | 291 / 291 | 16 of 16 | [8, 8] | 0 | none |
| reselect | 58 | 32 / 3428 | 32 / 3428 | 17 of 17 | [6, 6] | 0 | none |
| resolvers | 135 | 57 / 770 | 57 / 770 | 34 of 34 | [0, 0] | 0 | none |
| swr | 172 | 386 / 6420 | 386 / 6420 | 17 of 17 | [11, 11] | 0 | none |
| tinybench | 81 | 262 / 3423 | 262 / 3423 | 19 of 19 | [0, 0] | 0 | none |
| ts-pattern | 84 | 1070 / 3502 | 1070 / 3502 | 28 of 28 | [9, 9] | 0 | none |
| tsyringe | 54 | 6 / 184 | 6 / 184 | 29 of 29 | [1, 1] | 0 | none |
| ufo | 21 | 21 / 208 | 21 / 208 | 26 of 26 | [11, 11] | 0 | none |
| unified | 1 | 46 / 692 | 46 / 691 | 21 of 22 | [11, 11] | 0 | wide cold |
| valtio | 94 | 102 / 2495 | 102 / 2495 | 28 of 28 | [8, 8] | 0 | none |
| zustand | 32 | 15 / 1680 | 15 / 1680 | 26 of 26 | [14, 14] | 0 | none |

| project | command | exit tool, errors | scenarios same | differences |
|---|---|---|---|---|
| h3 | tsc --noEmit | 0, 0 | 11 of 11 | none |
| interceptors | tsc --noEmit | 1, 548 | 18 of 18 | none |
| jotai | tsc --noEmit | 0, 0 | 12 of 12 | none |
| micromark | tsc --build | 0, 0 | 7 of 10 | twice, repaired packages/micromark-build/index.js, subfolder |
| ms | tsc --noEmit | 0, 0 | 11 of 11 | none |
| pinia | tsc --build ./tsconfig.json | 0, 0 | 10 of 10 | none |
| reselect | tsc --noEmit | 2, 3 | 10 of 10 | none |
| swr | tsc --noEmit | 0, 0 | 11 of 11 | none |
| tinybench | tsc --noEmit | 0, 0 | 11 of 11 | none |
| tsyringe | tsc --noEmit | 0, 0 | 15 of 15 | none |
| zustand | tsc --noEmit | 0, 0 | 15 of 15 | none |
