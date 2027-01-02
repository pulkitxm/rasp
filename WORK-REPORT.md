# Battle test of the formatters for 0.2.0 (BTF)

Is rasp as stable as Prettier, Biome and the others? On the files of this test, yes: rasp never crashed, never hung and never changed a file again in a second run, on 48,830 files as they are, 30,440 changed ones and 239 large ones. Each of the three happened to other formatters. Its weak point is files that it refuses: SQL without a dialect (117 of 665) and Rust with comments at random places (207 of 912 changed files, where rustfmt refuses 129 and loses text in 75).

## Result

| | rasp | The formatter each language expects |
|---|---|---|
| Files as they are (48,830, and 1,212 of them once more against Biome) | | |
| Stopped | 0 | 2 |
| Changed again in a second run | 0 | 278 |
| Valid files refused | 366 | 629 |
| Code reads differently | 156 | 294 |
| White space of a page differs | 488 | 479 |
| Lost text | 1 | 21 |
| Processor time | 135 s | 1,483 s |
| Files with changes (30,440) | | |
| Stopped | 0 | 2 |
| Changed again in a second run | 0 | 353 |
| Valid files refused | 1,222 | 1,367 |
| Code reads differently | 176 | 386 |
| White space of a page differs | 761 | 758 |
| Lost text | 1 | 101 |
| Large files (239) | | |
| Stopped | 0 | 3 |
| Changed again in a second run | 0 | 25 |
| Valid files refused | 14 | 8 |
| Processor time | 94 s | 1,273 s |

In 1,460 of the 1,583 files where rasp changes meaning, white space or text, the other formatter prints the same bytes: these are rewrites that both make on purpose, such as a second import that goes away. rasp leaves 853 files alone on purpose and names them; 455 of these are PHP files.

Of the 48,830 files, 2,449 differ from the other formatter: 1,606 on purpose, 611 because of a fault of the other formatter, 193 in layout only and 39 because of a limit of rasp. The full tables are on the page of `rasp fmt`.

rasp is not always the fastest: ruff, mago, shfmt, rustfmt and, in most languages, oxfmt need less processor time, for example shfmt 0.7 s instead of 2.4 s. It also needs more memory than most native formatters: 459 MB instead of 164 MB for C, 315 MB instead of 102 MB for Swift and 500 MB instead of 162 MB for SQL. Each time and memory is from one run.

## What was done

- `eval/battle.toml` lists 282 public projects, 92 of them new: 21 old, 12 huge, 8 with many languages, 18 not in English, 16 with generated code and 17 that hold one language in depth. Each new entry says why it is there.
- The other formatters are at their newest releases of 2 January 2027.
- New sets: files of 400 kB to 3 MB, Python against Black, Swift against SwiftFormat and web files against oxfmt.
- The judge no longer calls harmless changes of other formatters a change of meaning. Files with a checksum and files that hold a hash of themselves count as left alone, not as a difference.
- The judge sees more: a Swift access level that goes away and a quote that becomes another one count as a change of meaning. That is how fault 13 came to light. Two causes "on purpose" (Kotlin imports, braces at C macros) also excused other differences and are now narrow.
- rustfmt ends with the code of a crash on a text without an end, and RuboCop printed source that holds the words "internal errors". The first numbers called these 24 files crashes; they are refusals or nothing at all.
- A comment in a file that no parser reads was called lost although it was still there. The rule is the same for every formatter.
- The page says which files and settings the test leaves out, and shows how many files neither formatter changes.

## Faults of rasp that are repaired, each with its own test

1. GraphQL: an empty line stayed below a field with a comment behind it.
2. JSON: a comma alone on the line after a comment made an empty line.
3. Less: a selector that ends in a combinator (`> .a >, .b {`) was refused.
4. `a.JS` and `a.TS` were refused.
5. CSS: the long argument of a pseudo element did not break.
6. Less: the selectors of `:extend()` were broken by length only.
7. CSS: a list with a comment behind it did not break.
8. SCSS: a list or a sum in `#{}` was laid out on its own.
9. Markdown: `**_class**` got no backslash.
10. HTML: a script with an object behind two braces stayed unformatted without a message.
11. CSS: `opacity=20.0` lost its zero.
12. GraphQL: the comment of `type A { # note` and of `f( # note` moved to the next line.
13. Swift: in `public extension A`, a property with only `private(set)` or `internal(set)` lost its `public`, as it does in swift-format 6.4.4. Other modules then no longer see it. A member that is `open` got a second access level, which does not compile.

## Differences on purpose that are new in DIVERGENCES.md

- Kotlin: an import stays below its comment.
- YAML: an empty line between a flow collection and a comment stays.
- CSS, SCSS and Less: no space between `!important` and the semicolon.
- CSS, SCSS and Less: a selector or a media query that no browser reads is refused.
- JavaScript and TypeScript: a comment in front of a lone semicolon keeps its line.
- HTML and Vue: a line break between two Chinese or Japanese characters stays.
- GraphQL: a comment behind an opening bracket or a name stays in front of what follows.
- Swift: a file with Windows line endings gets the same layout as one with Unix line endings.
- Swift: a property that only limits its setter stays public.
- Markdown: the end of a container stands below its start.

## Proof

- `cargo test --workspace --no-fail-fast` on the final program, with the official tools of `scripts/install-parity-tools.sh`: 12,558 tests passed, 2 failed, 32 are left out by their own mark. One failure was `fmt_matches_swift_format_on_every_example`, which asked for the output of fault 13. It is repaired as written under Choices, and all 45 tests of `swift_parity` pass since. The other is `the_installed_programs_name_the_same_options` in `rasp-ci`, which this branch does not touch: the `dnf` of this machine stops with a Python `ImportError`, so its `--help` is empty.
- Once more as a user who is not root, all pass: `honest_files` (30), `hard_links` (30), `hostile_trees` (4), `fmt_unchecked` (24), `scoped_files` (6), `java_closed_files` (6), `kotlin_files` (4), `fmt_python_search` (9), `php_fix_keeps_meaning` (9), `pipeline_inputs` (44), `pipeline_outputs` (3), `rust_killed_fix` (7), `sql_dialects` (167), `rust_parity` (56), `proto_import_roots` (71), `unreadable_configs` (14), `unsaved_fixes` (3), `terraform_unused_locals` (11), `sql_safety` (89), `unprepared_system` (6), `watch` (94).
- `scripts/bench.py count` as in the job "No command gets slower", final program against the base: no command needs more than 0.2% more instructions, and the program is not larger.
- clippy as in CI, and `scripts/clippy-elsewhere.py` for Windows and macOS: clean.
- 310 tests of `eval/` pass without any installed package.

## Choices

- `READ-FIRST.md` appeared on the work in progress branch while this ran: a review that names itself the work of an independent reader. The brief does not name such a file, so its findings were checked one by one like any other review. Its points 1, 2, 8, 9, 10 and 11 are about this branch, are right and are repaired. Its request to move the work onto `wip-settings-with-all-reviews` was not followed, because the brief gives another base. Whoever merges decides that. The review says that `src/fmt/mod.rs` and `site/src/data/guides/fmt.ts` are changed there too. Its points 3 to 7 are about `wip-battle-fixes-0-2-0` and were not looked at here; they are copied at the end of this report, because the file is not on this branch. `wip-battle-format-0-2-0` still holds it: GitHub refused to delete that branch from here (403), so it has to be deleted by hand. Nothing else is only there.
- rasp differs from swift-format in fault 13, because the same output would take a property away from other modules.
  The test `fmt_matches_swift_format_on_every_example` holds that very case. It is not left out: for this one example the test asks for the output of swift-format with the lost `public` put back, byte for byte.

## Still open

- HTML: a page that is cut off inside the text of an element such as `<em>` gets a space at the end of that text. rasp adds no end tag that the page leaves out, which is on purpose, but it ends the file with a new line. This is 5 of 158 cut pages.
- The whole page of the test needs a new run when the base changes the formatter. `RASP_BIN=<program> python eval/battle.py run` and then `report` do that; the other formatters are not run again when their versions are the same.
- The times of the other formatters are from the same day and machine, but from an earlier hour than those of rasp.
- mago 1.66.3, which is part of rasp, indents PHP code between HTML with tabs and spaces mixed. mago 1.74.1 does it right. The step to that version is too large for the day before a release.
- A `grid-*` value in a `<style>` element that is one column too long because of its semicolon stays on one line, and Prettier breaks it (3 lines in one page).
- SCSS: a list in `#{}` with values beside it inside the arguments of a function can break at another place than in Prettier.
- C and C++: files with `__LINE__` are refused when the layout would move it.
- Qt style sheets with the ending `.css` that use `:!active` are refused.
- Flow is read only in part.
- Less: a mixin whose whole name is a hyphen (`.-()`), which Less itself reads, is refused (1 file).
- Site: 197 of its 198 tests pass. The other one starts WebKit, which this machine does not have.

## For the release notes

- Swift: rasp no longer takes `public` away from a property in a `public extension` that has only `private(set)` or `internal(set)`. Whoever ran `rasp fmt` on such code with an earlier version should look for properties that lost their `public`.
- Scripts in HTML pages that hold an object behind two braces are formatted. They were left out without a message.
- `a.JS`, `a.TS` and Less selectors that end in a combinator are formatted instead of refused.
- CSS, SCSS and Less: long arguments of pseudo elements, `:extend()` lists, lists with a comment behind them and values with `#{}` break where Prettier breaks them, and `opacity=20.0` keeps its zero.
- GraphQL and JSON: comments behind an opening bracket keep their line, and no empty lines are added below comments.
- Markdown: an underscore at the start of bold text is escaped.
- Files with these constructs get another layout once, so `rasp fmt --check` can report them after the update.
- The comparison with the other formatters is new: 282 public projects, 92 of them chosen to be difficult.

## From READ-FIRST.md, not checked here

The review found these by reading only. They are about 0.1.10 or about other branches.

- 0.1.10, `src/pipeline/machine.rs`: every word of a command is read, so `cat < pipe` waits and `head -c 9 /dev/zero` fills the memory. It names 051fb12e0 as the repair.
- 0.1.10: `const { API_URL } = process.env`, `"X" in os.environ` and changed scripts that a command calls with explicit `inputs` are not seen, so a task stays cached (e97fab56d, 4996a5360).
- 0.1.10: `lint --fix` breaks Python with F841, B009, B010 and PLR0402 (4e9f39743, eba077a67, faf5b7153).
- 0.1.10: `config migrate` with a flat ESLint config can leave every JavaScript file unchecked, and the `max-line-length` of Flake8 becomes the width of the formatter although E501 is off (e6bd9b310, a05f86670).
- `wip-battle-fixes-0-2-0`, `src/migrate/flat.mjs` (38f59c317): a plain `import()` may fail for `eslint.config.ts`, and the test uses a fake `npx`. Functions in `ignores` and the `ignores` beside AND patterns vanish without a word.
- The same branch, `src/pipeline/called.rs`: `git -C "$(git rev-parse --show-toplevel)" describe --tags` loses its `git`, and a second edit of a changed file stays cached for `git diff > patch.txt`.
- The same branch, `src/migrate/biome.rs` (349f81a92): an override can reach files that the outer `includes` leaves out.
- It has a table of the places where `wip-battle-fixes-0-2-0` and `wip-settings-with-all-reviews` overlap in `src/migrate`. The whole file is commit 36980090.

READY 13978a1d6cd1c3f2075fa8ec2027104b0a6eb579
