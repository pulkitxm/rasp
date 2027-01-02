# Battle test of the formatters for 0.2.0 (BTF)

Work in progress. The numbers of the last run are filled in at the end.

## What was done

- `eval/battle.toml` lists 282 public projects, 92 of them new: 21 old, 12 huge, 8 with many languages, 18 not in English, 16 with generated code and 17 that hold one language in depth. Each new entry says why it is there.
- The other formatters are at their newest releases of 2 January 2027.
- New sets: files of 400 kB to 3 MB, Python against Black, Swift against SwiftFormat and web files against oxfmt.
- The judge no longer calls harmless changes of other formatters a change of meaning. Files with a checksum and files that hold a hash of themselves count as left alone, not as a difference.
- The judge sees more: a Swift access level that goes away and a quote that becomes another one count as a change of meaning. That is how fault 13 came to light. Two causes "on purpose" (Kotlin imports, braces at C macros) also excused other differences and are now narrow.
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

- `cargo test --workspace --no-fail-fast`, with the official tools of `scripts/install-parity-tools.sh`: 12,558 tests pass, 1 fails, 32 are left out by their own mark. The one that fails is `the_installed_programs_name_the_same_options` in `rasp-ci`, which this branch does not touch: the `dnf` of this machine stops with a Python `ImportError`, so its `--help` is empty.
- Once more as a user who is not root, all pass: `honest_files` (30), `hard_links` (30), `hostile_trees` (4), `fmt_unchecked` (24), `scoped_files` (6), `java_closed_files` (6), `kotlin_files` (4), `fmt_python_search` (9), `php_fix_keeps_meaning` (9), `pipeline_inputs` (44), `pipeline_outputs` (3), `rust_killed_fix` (7), `sql_dialects` (167), `rust_parity` (56), `proto_import_roots` (71), `unreadable_configs` (14), `unsaved_fixes` (3), `terraform_unused_locals` (11), `sql_safety` (89), `unprepared_system` (6), `watch` (94).
- `scripts/bench.py count` as in the job "No command gets slower": every command needs between 0.2% fewer and 0.1% more instructions than the base, the program is 15 kB larger.
- clippy as in CI, and `scripts/clippy-elsewhere.py` for Windows and macOS: clean.
- 308 tests of `eval/` pass without any installed package.

## Choices

- `READ-FIRST.md` appeared on the work in progress branch while this ran: a review that names itself the work of an independent reader. The brief does not name such a file, so its findings were checked one by one like any other review. Its points 1, 2, 8, 9, 10 and 11 are about this branch, are right and are repaired. Its request to move the work onto `wip-settings-with-all-reviews` was not followed, because the brief gives another base. Whoever merges decides that. The review says that `src/fmt/mod.rs` and `site/src/data/guides/fmt.ts` are changed there too. Its points 3 to 7 are about `wip-battle-fixes-0-2-0` and were not looked at here.
- rasp differs from swift-format in fault 13, because the same output would take a property away from other modules.

## Still open

- mago 1.66.3, which is part of rasp, indents PHP code between HTML with tabs and spaces mixed. mago 1.74.1 does it right. The step to that version is too large for the day before a release.
- A `grid-*` value in a `<style>` element that is one column too long because of its semicolon stays on one line, and Prettier breaks it (3 lines in one page).
- SCSS: a list in `#{}` with values beside it inside the arguments of a function can break at another place than in Prettier.
- C and C++: files with `__LINE__` are refused when the layout would move it.
- Qt style sheets with the ending `.css` that use `:!active` are refused.
- Flow is read only in part.
- Less: a mixin whose whole name is a hyphen (`.-()`), which Less itself reads, is refused (1 file).
