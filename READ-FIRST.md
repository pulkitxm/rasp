# What an independent reader found

For the session that works on this branch. Found by reading only: prove each point first. Repair 1, 2, 3, 4 and 6 first, then the others, one commit each with a test that fails without it. For 3 look at wip-right-answers-in-0-1-11, which repairs the excludes of Black for 0.1.11: the same result in both. For 5 write the width to lint.pycodestyle.max-line-length and leave line-length to Black. Delete this file, finish with your report and READY. The session that puts all reviews together (wip-settings-with-all-reviews) takes your state after that.

I read the code only and ran nothing. All lines are on `origin/wip-review-config-and-migrate-1`. Findings 1, 2 and 3 should be repaired before tonight, because each deletes the old config and reports it as fully imported. Most of these faults were not added by this diff; 2 and 3 are also in v0.1.10.

## Faults, by weight

**1. ESLint override that sets only a level loses the rule's options.** `src/migrate/eslint.rs:388-400`, also `:177`
- **Input:** `"no-console": ["error", {"allow": ["warn"]}]`, plus an override for `scripts/**` with `"no-console": "warn"`.
- **What happens:** ESLint keeps the options. rasp's linter resets them (`rules.rs:204-210`; the test at `config_store.rs:1867` expects `None`), so `console.warn` is now reported there. `no-unused-vars` loses `argsIgnorePattern` the same way. Nothing is named, and `.eslintrc.json` is deleted.
- **Sure:** yes.
- **Repair:** When an override holds only a level, copy the options from the base and from earlier overrides with the same files. If the overlap is unclear, mark the rule as lost.

**2. Flake8's `exclude` also turns the formatter off.** `src/migrate/python.rs:778-781`; Black's reverse case is at `:303-312`
- **Input:** `.flake8` with `exclude = tests,migrations`, and Black formatting everything.
- **What happens:** It becomes ruff's top-level `extend-exclude`, so `rasp fmt` skips `tests` as well. Black's `exclude` likewise stops linting.
- **Sure:** yes.
- **Repair:** Write Flake8's list to `lint.exclude` and Black's to `format.exclude`. Use the top level only for globs that both tools leave out.

**3. Black's regex for part of a file name becomes a whole name.** `src/migrate/python.rs:226-247`
- **Input:** `extend-exclude = '_pb2\.py$'`.
- **What happens:** It becomes the glob `_pb2.py`, which does not match `user_pb2.py`. Generated files get formatted, and `[tool.black]` is deleted. `/(app/gen)/` also now matches only at the top, while Black matches it at any depth. This is separate from the known `./` fault.
- **Sure:** yes.
- **Repair:** Accept an alternative only when slashes bound it on both sides. Turn `name\.py$` into `*name.py`, and put `**/` before folders with several parts.

**4. Biome 1 `ignore` and `include` lose their depth.** `src/migrate/globs.rs:118-143`
- **Input:** Biome 1 with `"linter": {"ignore": ["generated"]}` and a file `packages/a/generated/x.ts`.
- **What happens:** Biome 1 ignores it at every depth. rasp writes `generated` and `generated/**`, which cover only the top folder's contents, so the nested file is linted and fixed. `settle` prints this only as "stricter than before" and still allows deletion.
- **Sure:** about 85%. rasp's side is certain; Biome 1's matching is from memory.
- **Repair:** Put `**/` before globs from the old `ignore` and `include` keys. Leave Biome 2's `includes` as they are.

**5. Flake8's width becomes the formatter's width when Black has no table.** `src/migrate/python.rs:736-749`, `:883`
- **Input:** Black with its defaults, and `.flake8` with `max-line-length = 120`. With no width and E501 on, 79 is written.
- **What happens:** ruff's `line-length` becomes 120, so `rasp fmt` rewrites code that was formatted at 88.
- **Sure:** yes about the behaviour. It may be intended.
- **Repair:** Always write it to `lint.pycodestyle.max-line-length`. Set `line-length` only from Black.

**6. Ctrl-C during the proof leaves an unproven move.** `src/migrate/own.rs:430-431`, `:365`
- **Input:** `--remove-sources`, then Ctrl-C while `rasp fmt` or `rasp lint` checks the project.
- **What happens:** `save()` has already written `rasp.toml` and, outside the Biome lint step, deleted the old config. `restore()` runs only on a normal return, and nothing registers these files with the signal handler. Each file is whole, but the move is neither proven nor undone. An error inside `next.save()?` at line 430 also skips the restore.
- **Sure:** yes.
- **Repair:** Register the originals with the clean-up that `write::try_out` uses. Restore on every error from `save()`.

**7. A second run doubles ESLint overrides.** `src/migrate/eslint.rs:596-602`
- **Input:** `.eslintrc.json` with overrides beside an existing `.oxlintrc.json`. Run without the flag, then with `--remove-sources`, as rasp advises.
- **What happens:** The overrides are appended again and no longer equal `rasp.toml`. `.eslintrc.json` goes, while `.oxlintrc.json` stays with "already has a table with other settings".
- **Sure:** yes.
- **Repair:** Skip overrides already in the list, as `ignorePatterns` does.

**8. Globs in a nested `rasp.toml`.** `src/config.rs:1029-1071`
- **Input:** `packages/web/rasp.toml` below a top `rasp.toml`.
- **What happens:** `./*.js` in `[[fmt.overrides]]` becomes `packages/web/**/*.js`, so it reaches every depth. `!keep.ts` in `[fmt] exclude` becomes `packages/web/**/!keep.ts`, so it takes nothing back.
- **Sure:** yes.
- **Repair:** Anchor `./` as `below` does. Move a leading `!` in front of the prefix.

**9. Two ESLint gaps.** `src/migrate/eslint.rs:765-820`
- `eslintIgnore` in `package.json` is neither moved nor named.
- The top `.eslintrc.json` is deleted even when `packages/a/.eslintrc.json` extends it, which breaks ESLint there. Biome has a guard for this (`extended_below`).
- **Sure:** yes.
- **Repair:** Name `eslintIgnore` as lost. Use the same guard for ESLint.

## What I found right

- Prettier, typos, knip, actionlint, swift-format and oxlint moves are compared before and after, and undone on any difference. This compares only today's findings, so clean code can hide a changed rule.
- A conflict with an existing table is named, and the source is kept.
- Package keys, line ends, links and native overrides are handled correctly, including on a second run.
- Nested configs are named, and a run from a subfolder uses the top folder.
- I found no reachable panic in `src/migrate`.
