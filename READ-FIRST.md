# What an independent reader found

For the session that works on this branch. Found by reading only: prove each point first. Repair 1 to 6, each with a test that fails without it, then 7 and 8. Then move the work onto origin/wip-settings-with-all-reviews (later settings-with-all-reviews), the new base of 0.2.0, by hand where the reader names conflicts. Delete this file, finish with your report and READY. The contents of 0.2.0 freeze on Sunday at 06:30.

I read the code only; nothing was built or run. Paths are relative to `the repository` at 00a7ed644.

## Must fix

**1. Silenced findings come back.** `src/lint_javascript/strict.rs:30`, `crates/rasp-oxc-linter/src/disable_directives.rs:~362`. Certain.
- **Input:** `// eslint-disable-next-line react-hooks/exhaustive-deps` above `}, []);`.
- **Effect:** strict swaps in `biome/use-exhaustive-dependencies`. The comment doesn't match that name, and missing dependencies are reported on the hook's line. An override with `"react/exhaustive-deps" = "off"` is missed too, because `add_to` (~143) reads only top-level rules. `jsx-key` and `no-cond-assign` have the same naming problem.
- **Repair:** Keep the oxlint twin for renamed pairs, at least exhaustive-deps. Also collect names from overrides.

**2. A nested preset is ignored by lint.** `src/lint_javascript.rs:~265`, `src/config.rs:1254`. Certain.
- **Input:** strict root; `packages/old/rasp.toml` has only `preset = "recommended"`.
- **Effect:** `read()` returns None, so lint stays strict there while `rasp check` obeys the nested preset.
- **Repair:** Resolve preset and table from the merged layers. Count a file that sets either as a config.

**3. A nested strict drops the root's table.** Same place. Certain.
- **Input:** root has `eqeqeq = "off"`, excludes and globals; `packages/api/rasp.toml` has only `preset = "strict"`.
- **Effect:** all of them are lost in that package. A root `.oxlintrc.json` is bypassed too, since only the same folder is searched (~259).
- **Repair:** Add strict to the nearest inherited table. Search for an oxlint config up to the root.

**4. Categories and `extends` are overruled.** `strict.rs:~126-200`, `crates/rasp-oxc-linter/src/config/oxlintrc.rs:428`. Certain.
- **Input:** `categories.style = "off"`, or an extended file that turns a rule off.
- **Effect:** strict writes explicit errors, which win. `site/src/data/guides/lint.ts:399` promises that categories keep their level.
- **Repair:** Skip strict rules whose category the user set. Read rule names from extended files too.

**5. Flood for strict users.** `strict.rs:~126` makes rules that `crates/rasp-biome-rules/rules.txt` marks `warn` into errors. Mechanism certain, volume not measured. Worst:
- `css-duplicate-properties`: the fallback `height: 100vh; height: 100dvh`.
- `css-important-styles`: `.hidden { display: none !important }`.
- `css-descending-specificity`: `.nav a {}` before `a {}`.
- `biome/use-literal-keys`: `process.env["PORT"]`, which TypeScript's `noPropertyAccessFromIndexSignature` requires.
- `biome/use-template`, `typescript/no-non-null-assertion`: taste.

**Repair:** Keep Biome's own levels. Turn the first three off, or make them warnings.

**6. The "ESLint is not read" warning disappears.** `src/tools/other_setups.rs:364` and `:~523`. Certain.
- **Input:** `preset = "strict"`, no `[lint.javascript]`, and an `eslint.config.js`.
- **Effect:** rasp.toml now counts as an oxlint config, so the warning is skipped. `src/hooks/migrate.rs` loses its note the same way.
- **Repair:** Let only a written `[lint.javascript]` table suppress it. Keep `file_in` for choosing the config.

## Should fix

**7. New `secrets` errors in every preset.** `src/rules.rs:~1324-1429`. Certain.
- **Effect:** signed test tokens without `exp`, and tracked bundles and source maps, can now fail. The expiry limit is fixed at 2027-01-01, so tokens that expired since then are still reported.
- **Repair:** Compare with the current time. Name the change in the release notes.

**8. Docs.** `lint.ts:403` names only `.css` files, but `<style>` and `style=` in HTML are checked too. `configuration.astro` calls every rule in its table an error, including some that strict leaves off.

## Clean-up and tests

- **Behaviour:** I found no accidental change. Two are deliberate: clippy gets `--exclude` for fully excluded crates, and migrated `no-unused-vars` ignores `_` names.
- **Tests:** I found none removed or ignored. Two "strict leaves these off" tests were inverted on purpose.
- **Limits:** `rasp.toml` turns off about 35 rules for rasp's own files.
- **Still open:** `WORK-REPORT.md` lists the full test run as not done.

## Conflicts with `origin/settings-with-review`

There are 11 blocks in 9 files:
- **`crates/rasp-biome-rules/src/lib.rs`** (dangerous): the body moved to `analysis.rs`. Taking "ours" silently loses `read_as`, `still_parses`, `organized`, `as_its_package_says` and the faster `changed`. Port them by hand; `noRedundantUseStrict` and `useStrictMode` need their own analysis run.
- **`crates/rasp-biome-rules/src/native.rs`**: keep both changes.
- **`src/rules.rs`** (2): keep `strict(` with `false`.
- **`src/migrate/biome.rs`**: keep `names_rule`, drop the second `like_biome`.
- **`tests/html_and_json_rules.rs`**: keep both tests.
- **Docs** (`configuration.astro` 2; `maintaining-config`, `overview`, `rules/index` 1 each): the other branch says strict leaves CSS and HTML off. Rewrite them, and avoid the phrases its new `tests/docs_match.rs` forbids.
- **`src/rules/by_language/biome.rs`**: merges cleanly, but unreadable template pages get two prefixes, so `a_page_with_template_tags_gives_no_false_errors` should fail. Keep one prefix.

## Not checked

`eval/*.py`, and whether fmt, deadcode or spell read `preset`. I saw no such use in the diff.

## Verdict

**Yes**, after repairs 1-6, the hand-ported merge and a green full test run. If any of these is missing at the freeze, leave it out.
