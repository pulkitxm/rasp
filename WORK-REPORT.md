# Battle test of the formatters for 0.2.0 (BTF)

Work in progress. The numbers of the last run are filled in at the end.

## What was done

- `eval/battle.toml` lists 282 public projects, 92 of them new: 21 old, 12 huge, 8 with many languages, 18 not in English, 16 with generated code and 17 that hold one language in depth. Each new entry says why it is there.
- The other formatters are at their newest releases of 2 January 2027.
- New sets: files of 400 kB to 3 MB, Python against Black, Swift against SwiftFormat and web files against oxfmt.
- The judge no longer calls harmless changes of other formatters a change of meaning. Files with a checksum and files that hold a hash of themselves count as left alone, not as a difference.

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

## Differences on purpose that are new in DIVERGENCES.md

- Kotlin: an import stays below its comment.
- YAML: an empty line between a flow collection and a comment stays.
- CSS, SCSS and Less: no space between `!important` and the semicolon.
- CSS, SCSS and Less: a selector or a media query that no browser reads is refused.
- JavaScript and TypeScript: a comment in front of a lone semicolon keeps its line.
- HTML and Vue: a line break between two Chinese or Japanese characters stays.
- GraphQL: a comment behind an opening bracket or a name stays in front of what follows.
- Swift: a file with Windows line endings gets the same layout as one with Unix line endings.

## Proof

- `cargo test --workspace --no-fail-fast`, with the official tools of `scripts/install-parity-tools.sh`: 12,558 tests pass, 1 fails, 32 are left out by their own mark. The one that fails is `the_installed_programs_name_the_same_options` in `rasp-ci`, which this branch does not touch: the `dnf` of this machine stops with a Python `ImportError`, so its `--help` is empty.
- Once more as a user who is not root, all pass: `honest_files` (30), `hard_links` (30), `hostile_trees` (4), `fmt_unchecked` (24), `scoped_files` (6), `java_closed_files` (6), `kotlin_files` (4), `fmt_python_search` (9), `php_fix_keeps_meaning` (9), `pipeline_inputs` (44), `pipeline_outputs` (3), `rust_killed_fix` (7), `sql_dialects` (167), `rust_parity` (56), `proto_import_roots` (71).
- `scripts/bench.py count` as in the job "No command gets slower": every command needs between 0.1% fewer and 0.05% more instructions than the base, the program is 15 kB larger.
- clippy as in CI, and `scripts/clippy-elsewhere.py` for Windows and macOS: clean.
- 308 tests of `eval/` pass without any installed package.

## Still open

- mago 1.66.3, which is part of rasp, indents PHP code between HTML with tabs and spaces mixed. mago 1.74.1 does it right. The step to that version is too large for the day before a release.
- A `grid-*` value in a `<style>` element that is one column too long because of its semicolon stays on one line, and Prettier breaks it (3 lines in one page).
- SCSS: a list in `#{}` with values beside it inside the arguments of a function can break at another place than in Prettier.
- C and C++: files with `__LINE__` are refused when the layout would move it.
- Qt style sheets with the ending `.css` that use `:!active` are refused.
- Flow is read only in part.
- Less: a mixin whose whole name is a hyphen (`.-()`), which Less itself reads, is refused (1 file).
