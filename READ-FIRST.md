# What an independent reader found

Your part is origin/wip-wide-sweep-green: points 1, 2 and 3. Found by reading only: prove each point first, then one commit for each repair with a test that fails without it. Afterwards move the work onto origin/wip-settings-with-all-reviews (later settings-with-all-reviews), the new base of 0.2.0. Delete this file, finish with your report and READY. The contents of 0.2.0 freeze on Sunday at 06:30.

**Nothing from these branches belongs in tonight's release.** I read code only and ran no tests. I found no repair here for a 0.1.10 fault that loses or changes code, or stays green on a broken project.

- **Flow:** 0.1.10 cannot read the files, exits 2, and `deadcode --fix` removes no JS (`src/deadcode/mod.rs:203`).
- **Nested oxlint options:** 0.1.10 fails the run, so it is red, not green.
- **Only file change:** `final-newline --fix` adds LF to a healthy file with CR-only line ends. This is cosmetic; 53c2e45dd repairs it.

## wip-wide-sweep-green

**1. Error turned into a warning** (0ff589595, `crates/rasp-oxlint/src/config_loader.rs:719`; sure)
- **Input:** `clients/.oxlintrc.json` with `typeAware`, `denyWarnings` or `respectEslintDisableDirectives: false`, and no config above it.
- **Result:** the options are dropped. Type-aware rules do not run, warnings do not fail, and disable comments count again. With no other errors the exit is 0. The same `typeAware` at the top, without tsgolint, exits 2.
- **Repair:** Check the files, but report the run as incomplete (exit 2) when a dropped option would make it stricter. Better, apply `denyWarnings` and `maxWarnings` per folder.

**2. New gap in `--fix`** (8c1b044f2, `src/deadcode/js/parse.rs:643`, used in `fix.rs:249`; fairly sure)
- **Input:** a Flow `.js` file whose only module syntax is an unused export, such as `export const a = (x: Item) => x`.
- **Result:** the file is now read and fixed, but `has_module_syntax` still parses plain JS. `export {};` is not added, so the module becomes a script. `is_module` (`:618`) and `aliases` (`:319`) share the fault.
- **Repair:** Retry with `with_types` in all three. Test a fix that removes the last export.

**3. Mixed reasons** (0cec32aaf, `eval/wide.toml`, swift-algorithm-club `opening_brace`; sure)
- The entry for `SlowSort.swift` (count 1, syntax error) became count 45 with the layout reason only.
- **Repair:** Split it into two entries. Recount all entries on the new base.

**Sound:** 19eb5a792 (Go order) repairs the cause. The remaining manifest commits list known results and change no rule. The main new tests should fail without their repairs; the second oxlint and second Flow tests are guards that pass either way.

**Into 0.2.0? Yes, after 1 and 2.**

## wip-new-projects-sweep

**4. Real broken links silenced** (2bd1b5431, `src/tools/links.rs`; sure)
- **`:342`:** with `packages/app/rasp.toml` as root, `[ui](../ui/GONE.md)` resolves to `packages/ui/GONE.md`. Its first part, `packages`, counts as a Git host page. In a checkout at `~/projects/shop`, `../gone.md` is silent too, so the result depends on the parent folder's name.
- **`:351`:** a missing `größe@2x.png` counts as a mail address.
- **`:377`:** `next.html` passes wherever `next.md` exists, without any site, and `next.html#gone` is never checked.
- **Repair:** Accept host pages only outside the root's parent folder, and mail only without an image extension. Require a site marker for `.html` too, and check the fragment against the Markdown page.

**5. `undefined-key` made blind on Android** (6b1fc1fbc, `src/i18n/elsewhere.rs:10,21`; sure)
- **Input:** `<!-- <string name="gone">…</string> -->` plus `R.string.gone`.
- **Result:** silent, because comments are not removed; commented-out `resValue` lines count too. Prefixes such as `project_id`, `facebook_` and `material_` also hide the app's own missing `R.string.material_title`.
- **Repair:** Strip comments before matching. Compare full names exactly and keep prefixes only for reserved ones such as `abc_` and `mtrl_`.

**6. Swift checks switched off** (6b1fc1fbc, `src/i18n/usage.rs:562`, `check.rs:1764`; sure)
- **Input:** `Text("Cancel")` without a catalog entry: no longer reported.
- **Worse:** if an app's only matching lookups are plain words such as `Text("Home")`, `matched_any` stays false and `unused-key` is off for the whole project.
- **Repair:** Exempt only interpolation and text that starts with a digit. Count a soft hit in the catalog for `matched_any`.

**7. Old skills not recognised** (09a05597d, `src/agents/parts.rs:34`; sure, hashes computed)
- `RELEASED` lacks the 0.1.9/0.1.10 texts of `rasp-config`, its `settings.md`, `rasp-migrate` and its `tools.md`, all changed since. After upgrading, `init --agents` leaves them stale and `--undo` keeps them. The new base has the same gap.
- **Repair:** Add the four hashes. Add a test that compares against the last tag.

**8. Unfinished commit** (3e0919c3d; sure)
- `WORK-REPORT.md` ends in `@@REST@@`, and its open points are missing. The PHP part is a shortcut, not a repair. I found no text loss: `Same` needs equal tokens and comments.
- **Repair:** Finish the report. Leave the PHP part out unless its speed gain is measured.

**Minor:** `protobuf` now covers every `google.*` import (0dcb4d9b6). Any `.json` with front matter is skipped (b0d2c3bbc).

**Remaining commits:** mostly messages, correct by reading. Their tests should fail without the repair; f148cc284 is docs only.

**Into 0.2.0? Yes, after 4 to 7, with 8 finished or dropped. Without them, no.**

## Overlap with wip-settings-with-all-reviews

- **Wide sweep:** no shared files, but a clash in meaning. b926513cb makes a package's `[lint] deny_warnings` count from everywhere, while finding 1 drops `[lint.javascript] deny_warnings` in `web/rasp.toml`.
- **`src/fmt/biome.rs`, `component.rs`:** expect conflicts with 4f2c6808d. `with_newlines` moved to `biome/kept.rs`, and `script_as` has another first parameter. Keep `Lost::below` and the new checks, and add only the error location.
- **Also shared:** `src/fmt/mod.rs`, `src/rules.rs`, `src/migrate/mod.rs`, `tests/config_migrate.rs`, `tests/fmt_own_table.rs`, `site/src/data/rules.ts`, `site/src/data/guides/lint.ts`. They look like separate places, but I did no merge.
