# What an independent reader found

Your part is F, origin/wip-battle-format-0-2-0: points 1, 2, 8 and 11, then one new full run of the comparison in a fresh work folder and its battle.json, then 9 and 10. Without a new run the page stays as it is on main. Found by reading only: prove each point first, then one commit for each repair with a test that fails without it. Afterwards move the work onto origin/wip-settings-with-all-reviews (later settings-with-all-reviews), the new base of 0.2.0, and follow the reader's table. Delete this file, finish with your report and READY. The contents of 0.2.0 freeze on Sunday at 06:30.

**No build, test or program was run; everything below comes from reading.** Both branches start at `5a9b02bf9`. F = `wip-battle-format-0-2-0`, X = `wip-battle-fixes-0-2-0`, S = `wip-settings-with-all-reviews`.

## First: in 0.1.10, for tonight's list

Checked against the code of the tag unless noted.

1. **Hang or full memory.** `src/pipeline/machine.rs:416` reads every word of a command, so `cat < pipe` waits and `head -c 9 /dev/zero` fills memory. For tonight, take only the `is_file()` guard from X `051fb12e0`.
2. **Wrong "cached" (stays green).** `const { API_URL } = process.env` and `"X" in os.environ` are not seen (X `e97fab56d`). Nor are changed scripts that a command calls when `inputs` is explicit (X `4996a5360`; take finding 4 with it).
3. **`lint --fix` breaks Python.** The tag has only four guarded rules (`careful.rs`). Missing are F841, B009, B010, PLR0402 and the marked parts (X `4e9f39743`, `eba077a67`, `faf5b7153`).
4. **`config migrate`, flat ESLint: no JavaScript file is checked, still green.** The tag takes the converter's output unchanged (`eslint.rs:696`). The effect itself is from X's report. Do not take X `38f59c317` before finding 3 is settled.
5. **`config migrate`, Flake8.** `max-line-length` becomes the formatter width even with E501 off (`python.rs:692`), so `rasp fmt` rewraps the code. X `e6bd9b310`, `a05f86670`.
6. **HTML script with `${{…}[k]}` stays unformatted without a message** (F `194612aa1`). The scanner is the same in the tag; the silence is from F's report.

Not in 0.1.10: the Biome move, `[lint.javascript]` and `noRedundantUseStrict`.

## Findings by weight

**1. F, `site/src/data/guides/fmt.ts:452`, `battle.ts:145` (`0ce5c47e4`). Certain.**
- `battle.json` was not regenerated: 2026-12-29, rasp 0.1.7, 190 projects, no `chosen`, no large or peer rows.
- The page would say "190 public projects … and 0 chosen", "Large files: 0", and show empty tables.
- Repair: run everything in a fresh work folder after the last judge commit and commit the JSON. Fail the site build when `chosen` or a set is missing.

**2. F, `eval/battle_causes.py:102-105` (`b16dc946b`). Certain.**
- The Kotlin cause "import next to a comment, on purpose" compares all sorted non-blank lines of the file.
- Any difference in blank lines or line order is therefore excused.
- Repair: compare import lines only and require the rest to be identical. `NO_BRACES` (line 41) has the same flaw for C without macros; require `#define`.

**3. X, `src/migrate/flat.mjs:3`, `eslint.rs:843` (`38f59c317`). Likely, about 80%; the converter is not on this disk.**
- A plain Node `import()` replaces the converter's own loading, so `eslint.config.ts` may fail on older Node or with imports without extension.
- The test uses a fake `npx`, so it does not prove that the real converter keeps `rasp-scope:`.
- Repair: give TypeScript configs to the converter directly and name the lost scopes. Test with the real pinned converter.

**4. X, `src/pipeline/called.rs:140` (`4996a5360`). Certain.**
- `git -C "$(git rev-parse --show-toplevel)" describe --tags` is split at the brackets, so `describe` loses its `git` and the task stays "cached".
- Repair: resolve `$(…)` before splitting, or treat any history word in a line with `git` as asked. Add this line to the test.

**5. X, `called.rs:129`. Certain.**
- For `git diff > patch.txt`, only `git status --porcelain` counts.
- With explicit `inputs`, a second edit of an already changed file stays "cached".
- Repair: hash `git diff HEAD` as well.

**6. X, `src/migrate/biome.rs:431,536` (`349f81a92`). About 90%.**
- With `assist` on, `linter.includes: ["src/**"]` and an override for `**/*.test.ts`, the override also reaches `tests/`, where Biome does not look.
- Repair: cut overrides with the outer list, as S does in `below`.

**7. X, `flat.mjs:22,26`. Certain, rare.**
- Functions in `ignores`, and the `ignores` beside AND patterns in `files`, vanish without a word.
- Repair: name them as not imported.

**8. F, `fmt.ts:452`: "both with the settings of the project". Certain, older.**
- `battle.py:75-97` leaves out JavaScript Prettier configs and `.rubocop.yml`.
- `battle.py:67` leaves out vendor, dist, build, minified and lock files.
- Repair: name both on the page.

**9. F, `battle.ts:117`, "Same output". Certain, older.**
- Files that both tools leave unchanged or refuse count as the same.
- Repair: show them separately.

**10. F, `battle.ts:149`. Certain, older.**
- "Of the two tables" leaves out the Biome rows that the tables show.
- Repair: add them or say so.

**11. F, `judge.mjs:249` (`a7305ae60`), `battle_judge.py:202`. Certain from the code.**
- `\"` and `'` become equal, and Swift access words are dropped, so a lost `public` is invisible.
- Repair: unescape by the surrounding quote; equate only `fileprivate` and `private`.

**Point 2:** I found no program change that only flatters the comparison. **Point 5:** a search of the added lines for home paths, names and keys found nothing. `WORK-REPORT.md` is in both branches; leave it out.

## Overlap with S

| Place | Right version |
|---|---|
| `migrate/globs.rs`, `biome.rs` | S for cutting lists; X for take-backs, which S refuses. Combine by hand |
| `biome.rs`: parameters, skipped rules, new findings | X |
| `native.rs` | S: `nowhere` comes last; in X an override switches rules back on in excluded files |
| `rasp-biome-rules/src/lib.rs`, strict mode | S (also `useStrictMode`); drop X's `run_as_script`, keep its test |
| `migrate/mod.rs` | S's `holds_settings` plus X's `of_others` |
| `python.rs` width | same second-run fix; add X's E501 branch |
| `eslint.rs`, `own.rs`, `deadcode/js/mod.rs`, `pipeline/mod.rs`, docs | both, different places |
| F: `fmt/mod.rs`, `fmt.ts` | both, different places |

## Into 0.2.0?

- **F: yes**, after 1, 2, 8 and 11, then a new run. Without a new run, ship only the formatter repairs and leave the page as it was.
- **X: yes**, after 3, 4, 5 and 6 and a merge by hand in `src/migrate`. If 3 stays open, hold back `38f59c317`.
