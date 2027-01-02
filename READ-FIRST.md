# What an independent reader found

Your part is W, origin/wip-windows-and-signals-2: points 4, 5, 6 and 7 in any case, then 8 and 12. Your tests have to run on macOS and Windows before this can go in: when you are finished, say so in the first line of the report, and the coordinator starts a full run for your branch. Found by reading only: prove each point first, then one commit for each repair with a test that fails without it. Afterwards move the work onto origin/wip-settings-with-all-reviews (later settings-with-all-reviews), the new base of 0.2.0. Delete this file, finish with your report and READY. The contents of 0.2.0 freeze on Sunday at 06:30.

Reading only, nothing was built or run. Both branches start at `5a9b02bf`.

- **G** = `origin/wip-smaller-gaps-2` at `ba06b3c56`
- **W** = `origin/wip-windows-and-signals-2` at `f84181c29`

## Repair before the freeze

**1. G, `crates/rasp-oxlint/src/lint.rs:420`, `crates/rasp-oxc-linter/src/lib.rs:434`: green although a rule never ran.**
- Input: `"oxlint/typescript/no-floating-promises" = "error"` in `rasp.toml`, without `type_aware = true`.
- Result: typed rules are skipped, and the "left out" notice only appears when `type_aware` is on. The docs say `"error"` turns a rule on.
- Certain by reading.
- Repair: when a chosen rule needs types and `type_aware` is off, report it as left out and exit 2. Add a test.

**2. G, `src/rules/chosen.rs`, `everywhere()` and `in_places()`: rules in a folder's `rasp.toml` pass silently.**
- Input: `part/rasp.toml` with `"oxlint/import/no-cycle" = "error"`, and no import plugin elsewhere.
- Result: both functions read only the root config, so the module graph is never built and no cycle is found. Typed rules set there are missing from the left-out check too.
- Very sure. The nested test covers only `no-debugger` and F401.
- Repair: collect the turned-on rules of every home in the tree. Extend that test with `no-cycle`.

**3. G, `crates/rasp-ruff/src/chosen.rs`, `applied`: changes code the user protected.**
- Input: `ruff.toml` with `select = ["E"]`, `unfixable = ["F401"]`; `rasp.toml` with `"ruff/F401" = "error"`; then `--fix`.
- Result: `enable(rule, true)` marks the rule fixable, so the import is removed.
- Very sure; I read ruff's `RuleTable::enable`.
- Repair: pass the resolved fixable/unfixable choice instead of `true`. Test with `unfixable`.

**4. W, `src/child/still.rs:227` (`is_halted`): the SIGSTOP helper does not work on macOS.**
- Input: `kill -STOP` to rasp's group while a `source` task runs.
- Result: the helper reuses one `System`. sysinfo 0.38.4 sets `process_status` only when it first sees a process, so the stop is not noticed and tasks in their own session run on. Ctrl-Z is not affected, because it takes a fresh list.
- Very sure from the library source. `a_signal_to_the_whole_group_stops_every_task_and_lets_all_go_on` should fail on macOS.
- Repair: create a new `System` for each look. Run `tests/stopped_runs.rs` on macOS.

**5. W, `src/child/still.rs:390`: Ctrl-C can kill a foreign process on macOS.**
- Input: a shell script that starts `rasp run build`, then `(/bin/sleep 1000 &)`.
- Result: system binaries hide their environment. Same group, parent 1 and a later start are then enough, so rasp kills it. The report says that without the mark rasp touches nothing.
- Logic certain; the hidden environment is from knowledge.
- Repair: without a readable mark, end only processes already seen below rasp. Record descendants while tasks run.

**6. W, `src/pipeline/repository.rs:261`: wrong "cached".**
- Input: `run = "sh changed.sh"`, where the script runs `git diff origin/main`; then `git fetch`.
- Result: `references` reads only the command, so the moved branch is not in the key. `git log --all`, `git branch` and `for-each-ref` also miss other branches.
- Certain. The base had this fault too, but the branch claims to solve it.
- Repair: collect references from scripts and inputs as well. For commands that list refs, add all refs.

## Smaller

**7. W, `src/pipeline/chosen.rs:53`: wrong "cached".** With `run = "cargo build"` and `inputs = ["src/**"]`, a changed `rust-toolchain.toml` beside the task does not count, but one folder higher it does (`skip(1)`). Certain. Start at the task's own folder and add a test.

**8. W, `src/child/still.rs:256`: processes left stopped.** After Ctrl-Z and then `kill -9` of rasp, the helper wakes only what it stopped itself, so tasks in their own session stay stopped. Fairly sure. Let it also record processes that were already stopped, and continue them all when rasp is gone.

**9. G, `src/rules/assigned.rs:138`: false alarm, an error in the default preset.** Supabase's public demo `service_role` token (`iss: supabase-demo`) in a compose file or `.env.example` is reported; only `anon` is exempt. So are made-up tokens in test files. Sure. Exempt that issuer, and consider a warning in test folders.

**10. G, `crates/rasp-ruff/src/importers.rs`, `imports_in`: quadratic time.** `before.rfind("from")` scans back to the file start for each `import`, so a generated file with thousands of plain imports is slow. It runs only when F401 removes something with `--unsafe-fixes`. Sure. Search only the current statement.

**11. G, `site/src/data/guides/lint.ts:328`: wrong docs.** It still says these levels do not apply to ruff or oxlint. Certain. Delete the sentence and link to the configuration page.

**12. W, `crates/rasp-write/src/still.rs:15`: possible slowdown.** On Windows every folder listing takes one exclusive lock, so the parallel walk lists one folder at a time. The cost is unmeasured. Measure a large tree first.

## Tests

- I found none skipped or removed.
- One expectation is reversed on purpose: `.gitignore` in `tests/comments_of_other_languages.rs`.
- These pass without the change: the SVG/JSX test and the "no secret" test in `strict_examples.rs`, and the "commit changes nothing" test in `pipeline_key.rs`.
- W's report says its Windows tests have never run, and its full test run is missing.

## Merging with `origin/wip-settings-with-all-reviews` (`ae3792248`)

- **Each branch alone:** no text conflict.
- **Merged by git, to reread in G:** `src/comments/every.rs`, `src/daemon/shadow.rs`, `src/rules.rs`, `src/python.rs`, `src/engine.rs`, `configuration.astro`.
- **Merged by git, to reread in W:** `src/pipeline/around.rs`, `src/pipeline/mod.rs`, `pipelines.astro`.
- **In meaning:** I found no clash, but did not compile. The `lint.ts` sentence survives the merge.
- **G with W:** both add `WORK-REPORT.md`, which will conflict; drop it. Both edit `crates/rasp-ruff/src/cache.rs`, in separate places.

## Verdict

- **G: yes**, after 1, 2, 3, 9 and 11.
- **W: yes**, after 4, 5 and 6, and only with green CI on macOS and Windows. Without those runs: no.

Two side effects: my `git merge-tree --write-tree` check left unreferenced objects in the repository's object store; no file or branch changed. One `grep` ran too wide and I stopped it.
