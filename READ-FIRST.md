# What an independent reader found

Your part is Shell, origin/wip-own-shell-rules-2: points 1, 2, 3 and 4 (a setting that names a code without a rule gets a warning), then 5. Commit titles must not sound as if tests of another tool had been copied: say "our tests about shell scripts". Found by reading only: prove each point first, then one commit for each repair with a test that fails without it. Afterwards move the work onto origin/wip-settings-with-all-reviews (later settings-with-all-reviews), the new base of 0.2.0. Delete this file, finish with your report and READY. The contents of 0.2.0 freeze on Sunday at 06:30.

Nothing was built or run, so every finding comes from reading code. One slip under the read-only order: I ran `git merge-tree --write-tree` five times. That wrote unreferenced objects to the git store, but changed no ref, index or file.

Shell = `origin/wip-own-shell-rules-2`, Own = `origin/wip-own-commands-start-nothing-5`.

## Findings

**1. Stale "no findings" for scripts inside other files (class 1)**
- **Where:** Shell, `src/tools/shell_scripts.rs:130`, `src/tools/shell/embedded.rs:268`, `src/tools/lint_cache.rs:524`
- **Input:** `.shellcheckrc` has `external-sources=true`. A Makefile recipe is `. ./env.sh; echo $$NAME`. `env.sh` changes from `NAME=abc` to `NAME="a b"`.
- **Result:** The Makefile's stored result stays, so SC2086 is missing. `check` drops the followed files, and the branch removed the guard (`reads_outside_inputs`) that refused the cache here. Shell files record their sources; workflows that source files are not cached.
- **Sure:** yes, from code.
- **Repair:** Pass `Checked.sources` through `Answer` into `linted.deps`. Add a Makefile case to `tests/cache_honest/linters.rs`.

**2. Long scripts can fail the run (5)**
- **Where:** Shell, `crates/rasp-shell-lint/src/flow.rs:246` (`MOST_STEPS = 400_000`)
- **Input:** a large generated script, such as a committed autoconf `configure.sh`.
- **Result:** Past the limit, flow rules are left out and the file counts as failed (exit 2). The old code also failed on heavy scripts, but at a memory limit. The comparison cannot show this: `eval/shell_lint.py:24` skips files over 200,000 bytes and ignores the `flow` value from `examples/check.rs:68`.
- **Sure:** of the mechanism; the script size needed is unmeasured.
- **Repair:** Count `flow: false` in the comparison and include large scripts. Raise the limit if real scripts reach it.

**3. A misplaced directive silences the next line (2)**
- **Where:** Shell, `crates/rasp-shell-lint/src/directive.rs:193`, `rules/syntax/directives.rs:165`
- **Input:** `a=$1 # shellcheck disable=SC2086`, next line `rm $b`.
- **Result:** SC1126 is reported as an error, so the run is not green. SC2086 on the next line is hidden.
- **Sure:** fairly.
- **Repair:** Use `Applies::Nowhere` when code stands before the directive on its line. Test that the next line is still reported.

**4. Codes without a rule (2, 5)**
- **Where:** Shell, `DIVERGENCES.md:3628`
- **Input:** `"shellcheck/SC2114" = "error"` in `[rules]`.
- **Result:** The setting is accepted but does nothing; `src/rules.rs` accepts any `shellcheck/` name. About 28 codes are affected, including SC2114, SC2067 and SC2289.
- **Sure:** yes.
- **Repair:** List the codes in the release notes. Better, warn when a config names one.

**5. Possible quadratic time (6)**
- **Where:** Shell, `rules/variables/unreached.rs:51`
- **Input:** `exit`, then thousands of loops containing `break`.
- **Result:** Every unreached statement walks all `break`/`continue` calls.
- **Sure:** plausible, unmeasured.
- **Repair:** Compute jumps once per parent. Add this input to `tests/long_scripts.rs`.

**6. Unfinished report (Own)**
- **Where:** `WORK-REPORT.md:82` still holds `@@CHECKS`, and the report says nothing was run on macOS or Windows.
- **Repair:** Fill it in from a real run. Keep the file out of the release.

## No fault found

- **Own, wrong "cached":** no realistic case. Variables, redirects, `cd`, unknown options and outside paths all fall back to counting every program. Not checked: whether secrets can set PATH.
- **False alarms (3):** none found in the rules I read. The branch's own figures, not re-run: 55,767 of 55,874 findings matched, 166 extra.
- **Fixes (4):** `lint --fix` applies only SC2006 and SC2250, behind the earlier meaning check.
- **Defaults (5):** the family stays on, with the same names and levels.
- **Panics, recursion (6):** none found; nesting, calls and sources are limited.
- **GPL (7):** nothing looked copied. The commit titles "Move the tests of ShellCheck…" and "Finish moving the tests of ShellCheck…" could be misread as ported tests, so reword them.

## Conflicts

**Shell with all-reviews**
- `site/src/pages/docs/languages.astro`, two places: the workflow row and the hadolint/actionlint paragraphs. Keep Shell's wording plus `[lint.actions]`.
- All-reviews adds no new test lines using `RASP_SHELLCHECK`.

**Shell with far-folders**
- `Cargo.toml`, `crates/rasp-oxc-linter/Cargo.toml`, `crates/rasp-swift/Cargo.toml`
- `src/pipeline/cache.rs`, `src/pipeline/mod.rs`
- `src/workspaces/detect.rs`, `src/workspaces/mod.rs`
- The pipeline and workspace conflicts come from Shell's base, not its own commits.

**Own with all-reviews**
- `src/fmt/mod.rs`, the `discover` re-export. Keep both `may_start_node_for` and `size_of`.

**Own with far-folders**
- The same seven files, plus `WORK-REPORT.md`.
- In `src/pipeline/mod.rs`: `hashed()`/`Hashes`, `around_step`, `node_key`, the key's `extra` list, and the watching loop.
- The watching loop is Own's change. Combine `steps_behind` with `Beyond::of`, `named.files`, `global_files(node)` and `node.workspace`.
- Beyond the text: `Hashed::project` needs the new `takes_ignored` field. `never_looks_far` uses `step_of`, so it treats own commands as plain `run` tasks.

**Shell with Own**
- `site/src/pages/docs/languages.astro`.

## Verdict

- **Shell: yes**, after 1 and 3, with 2 measured and 4 in the release notes. 5 can wait if a timing looks harmless.
- **Own: yes**, after 6 and the `src/pipeline/mod.rs` merge, with its cache tests run on the merged result.

**Not read in Shell:** many rule files, including `commands/portable/*`, `quoting/{splitting,arrays,marks}`, `syntax/{operators,operands,spacing}` and `variables/{ahead,arguments,streams}`, and most moved tests. For those, class 3 rests on the branch's own comparison.
