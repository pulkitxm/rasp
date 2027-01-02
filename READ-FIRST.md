# What an independent reader found in the repairs of the lint fixes

For the session that works on wip-review-lint-fixes-1: points 1, 2, 5, 6, 7 and the weak tests are yours, as commits with tests that fail without them; then delete this file and finish with your report and READY. For the session that puts all reviews together (wip-settings-with-all-reviews): points 3 and 4 are yours, because they arise where the two branches meet. Found by reading only: prove each one first.

Read-only review; nothing was built or run, so every result below comes from reading the code. I found no panic, no endless loop and no rule whose findings vanish. W = `origin/wip-review-lint-fixes-1`, R = `origin/review-one-settings-file`.

## Findings, by weight

**1. Type-aware and JS-plugin fixes skip the comment check.**
- **Where:** W `crates/rasp-oxc-linter/src/tsgolint.rs:988` (`from_tsgo_lint_diagnostic`) and `external_linter.rs`. `harms_a_comment` is called only in `context/mod.rs:491` and `:547`.
- **Input:** with `type_aware`, `const a = b as /* cents */ number;`.
- **Result:** `fix_readably` checks only syntax, so a fix that removes `as …` deletes the comment.
- **Sure:** the gap is certain. Which tsgolint fixes trigger it is likely, but I did not read that tool.
- **Repair:** Move the two comment checks into a function over source text, comments and `Fix`. Call it before `fix_readably` for these messages.

**2. `biome/organize-imports` refuses ordinary commented imports.**
- **Where:** W `rasp-biome-rules/src/lib.rs:485` (`changed`) with `context/mod.rs:596` and `:612`.
- **Input:**
```
import { a } from "a";
// the till
import { t } from "t";
// the shop
import { s } from "s";
```
- **Result:** The smallest difference starts inside the first comment, after the shared `// the `. The replacement text therefore lacks the whole `// the shop`, and the fix counts as losing a comment. The same happens when trailing comments end in the same letters. The finding stays forever.
- **Sure:** certain. `loses_a_comment` already refused it before this branch; `writes_behind_a_line_comment` now refuses the leading-comment case too. The `comments.ts` fixture comments only one of the two swapped imports.
- **Repair:** Widen the organizer's change until neither end lies inside a comment. Add this input to the fixtures.

**3. R 4e533d72d is still quadratic.**
- **Where:** R `rasp-biome-rules/src/lib.rs`, `different_part`.
- **Result:** Each finding collects all children of the root twice and detaches every shared one behind the change.
- **Evidence:** The commit's own figure, 3.2 billion instructions for 1,800 findings in 1,800 statements, is about 1,000 per finding and statement. If that share dominates, 18,000 findings cost about 300 billion. The test in af2f681c4 measures one size, so it cannot show growth.
- **Sure:** the code path is certain, the extrapolation likely.
- **Repair:** Take the range from the mutation (`to_text_range_and_edit`) or find the changed child by offset. Test two sizes and compare the ratio.

**4. The branches conflict in exactly this closure.**
- **Where:** `problems()` in `rasp-biome-rules/src/lib.rs`. `git merge-tree` reports conflicts there and in five other files.
- **Result:** Taking W's side restores printing the whole file per finding; taking R's side restores reading the statement per finding.
- **Repair:** Keep `change_between(text, root.syntax(), &after, is_safe)` in the closure and `drop_unreadable_fixes` after it. Run both growth tests on the merge.

**5. A fix that empties an HTML script is refused.**
- **Where:** W `fixer/readable.rs:54` (`before.len() == after.len()`). `loader/partial_loader/html.rs` leaves out blank scripts.
- **Input:** `html = true`, `<script>debugger;</script>`, `--fix-suggestions`.
- **Result:** One section becomes none, so the fix is dropped.
- **Sure:** certain; new in f5525ccd5. Vue, Svelte and Astro keep empty sections.
- **Repair:** Compare sections by position, and accept one that is now blank.

**6. An empty `//` comment blocks healthy fixes.**
- **Where:** W `context/mod.rs:605`.
- **Input:** `sort-keys` on `{ url: "https://a.b", open() {⏎//⏎// Opens⏎//⏎} }`.
- **Result:** `//` also matches inside the URL, so the safe fix is refused.
- **Sure:** certain, but rare.
- **Repair:** Compare positions of parsed comments instead of searching text. At least skip matches inside strings.

**7. A refused first suggestion promotes the second.**
- **Where:** W `context/mod.rs:451` and `:477`; the fixer applies index 0.
- **Input:** `forwardRef(/* row */ (props) => null)` with `--fix-suggestions`.
- **Result:** It used to unwrap the call; now it adds an unused `ref` parameter.
- **Sure:** certain, low weight.
- **Repair:** If the first suggestion is refused, offer none for automatic use. Keep the others for editors.

**8. More than about 64 breaking fixes in one file starve the rest.**
- **Where:** W `readable.rs:11` (`MOST_TRIALS`).
- **Result:** Every pass spends its 128 trials on the same breaking fixes.
- **Sure:** likely, rare.
- **Repair:** Remember refused fixes between passes, or try the untested rest once as a whole.

## Weak tests

- `a_default_import_is_not_named_twice` very likely passes without 13b5dc103: `fix_readably` already refuses the doubled name, and the test expects unchanged text. Add a third, mergeable import.
- `no_suggestion_puts_code_into_a_comment_or_takes_a_comment_away` and the tests using `written_by_any_fix` check only the file. They would pass if the finding vanished.

## Found right

- 3966c80ce handles byte marks and CRLF.
- 415f2ec3a handles even backslashes and empty pieces.
- 13b5dc103's logic is correct.
- `no-else-return` checks names itself, and `fix_readably` catches two fixes that clash only together. It keeps refused findings and uses the linter's parse options.
- 4870b3011 tries each fix alone when the joint read fails.
- `change_between` matches the whole-text result, including multi-byte text and repeated characters.
- Slicing stays on character boundaries; a missing final line end is harmless.
- 0ee6ea1f5 refuses suggestions that 0.1.10 applied, which its message states as intended.

**Before release:** 1, 2 and 4. Finding 3 matters for generated files.
