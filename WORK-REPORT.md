# Text kept in 0.1.11 (tag LST)

One commit on 26a947d66. It also applies without a conflict to the newer `release-0.1.11` (0e8ef11b).

## What was wrong

With a `biome.json`, rasp formats with the crates of Biome. They drop or move text in these places, and `rasp fmt` ended with exit code 0:

| Form (in a project with a `biome.json`) | 0.1.10 | now |
| --- | --- | --- |
| `import { tea } /* x */ from "./tea.js"` | comment lost | comment stays in its place |
| `import { default as tea } /* x */ from` | comment lost | stays |
| `import { "odd name" as tea } /* x */ from` | comment lost | stays |
| `import type /* x */ { Tea } from` | comment lost | stays |
| `import type { Tea } /* x */ from` | comment lost | stays |
| `import { type Tea as Mug } /* x */ from` | comment lost | stays |
| text beside or behind a value of a `test.each` table | text lost | the table stays as it was written |
| the same in `test.for`, `test.prop`, `test. each`, a line break around the dot, a comment with a backtick before the table | text lost | the same |
| the same with the tag in brackets, `(test.each)` and `(test).each` (found here) | text lost | the same |
| `type A = "b" \| - /* x */ 1 \| null` | comment lost | refused, file unchanged |
| `test.each`, a comment on its own line, the table | comment lost | refused |
| CSS `progid:` filter with a comment on its own line | comment lost | refused |
| CSS `alpha` with a comment on its own line before `(opacity=50)` (found here) | comment lost | refused |
| a comment on its own line between any tag and its template (found here) | comment became a part of the text of the template, which changes what the program does | refused |
| a line comment inside a JSX attribute name such as `a:b=` (found here) | comment became text of the page | refused |

In the default style only the tables lost text. The repair in 26a947d66 is right. It now has tests with the exact output, one with CRLF and one with a `|` inside the text.

A refused file stays as it is, the others are formatted, and the run ends with exit code 2, with and without `--check`. That is what rasp does with a file that does not parse. Example:

`failed a.ts  the style of Biome would lose the comment ``/* x */`` on line 1, so the file stays as it is`

## What changed

- `src/fmt/biome/kept.rs` (new) compares the comments and the text of test tables before and after. A cheap look at the text comes first. The result is parsed only when that look is not sure. Nothing is compared when the file did not change.
- When an import or a table would lose text, the script is formatted a second time with a mark that makes Biome print that place in full, the mark is taken out, and the result is compared again. An import that is close to the line width may be broken over several lines because of the mark; a second run changes nothing.
- CSS, JSON and GraphQL are compared in the same way, without the second attempt. Scripts of Vue, Svelte and Astro files go through the same function, and the message names the line of the page. Scripts in HTML and Markdown never go through Biome.
- `common()` still gets the original text, so mixed line ends give what they gave in 0.1.10.
- `Cargo.toml`: `biome_js_syntax` and `biome_rowan` are named as dependencies. Both were in `Cargo.lock` already. In debug builds `biome_formatter` is built without its own assertions, because it panics there on a lost comment and the tests could not see the message of rasp.

The first repair (wip-fuzz-before-0-2-0) was not taken over. It missed `for`, `prop`, `(test.each)` and comments that become text. A comparison of whole comments also refuses healthy files: Biome joins two line comments into one (`// a // b`), which 3 of the public files have. That is now counted as kept.

## Proof

- Marks: a block comment, a line comment, a comment on its own line and a comment of several lines at each position between two tokens of 453 samples (JavaScript, JSX, TypeScript, TSX, CSS, SCSS, Less, JSON with comments, GraphQL, and scripts in Vue, Svelte, Astro, HTML and Markdown), 47,623 files:
  - 0.1.10 with a `biome.json`: 660 files lost the mark. Now: none; 44 are refused and unchanged. 16 more files had the mark moved into text in 0.1.10; these are among the refused.
  - 0.1.10 without a `biome.json`: 616 lost it. Now: none, none refused.
  - A second run changes nothing in either.
- 22,542 public files from npm packages with a `biome.json`: none is refused that was formatted before, and every result is the same, byte for byte.
- Time, instructions under valgrind, 1,063 public files with a `biome.json`, before and after:
  - every file has to change: 10,872 M and 11,084 M, +1.95 %
  - already formatted: 5,085 M and 5,084 M, 0.0 %
  - tables of 20,000 rows, 20,000 addresses on one line and the like stay linear (under 1 s).
- `scripts/bench.py count --limit 3` against 26a947d66: every command within the limit. The largest is `loc` with +1.3 %, `fmt cold` has -0.0 %, the binary +0.1 %.
- `tests/fmt_text_is_kept.rs` (16 tests, exact messages). Against a release build of 26a947d66 12 of them fail; the 4 that pass are the default style, the line ends, the healthy files and the joined comments. All 16 pass against a debug build and a release build of this commit.
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` (without the vendored crates, as in CI) are clean. For Windows `cargo clippy --all-targets --target x86_64-pc-windows-msvc -- -D warnings` is clean, with the stand-in for the C compiler from `scripts/clippy-elsewhere.py`.
- `tests/honest_files.rs` passes as a user that is not root (30 tests).
- The whole suite (924 test programs, debug build): 908 pass, 16 fail; 12,243 tests pass, 97 fail.
  - These fail only because a tool is missing here or has another version: 12 files `tests/deadcode_*.rs` (knip and vulture are not installed), `tests/oxlint_parity.rs` (oxlint is not installed), `tests/ruff_parity.rs` (ruff 0.16.9 here, rasp has 0.17.7), one test of `tests/fmt_js_unformatted.rs` (`only_a_blank_line_after_a_node_stays_a_blank_line`, prettier 3.10.2 here, 3.10.3 expected) and `tests/grep_parity.rs` (ripgrep 14.1.0 here). The last two fail in the same way with the unchanged program of 26a947d66. The others do not reach the changed code.

## On BASE (one-settings-file-and-more-rules, 5a9b02bf)

The commit does not apply by itself. `git cherry-pick` stops with one conflict, in the line `js = [...]` of `Cargo.toml`. Keep the line of BASE and add `"dep:biome_js_syntax", "dep:biome_rowan"` to it. After that `tests/fmt_text_is_kept.rs` (16 of 16) and `tests/fmt_own_table.rs` (15 of 15) pass, and `style = "biome"` in a `rasp.toml` behaves in the same way, exit code 2 for a refused file included. I ran only these two test files there, not the whole suite.

## Still open

- The refused forms in the table above are not formatted. Each needs a change in the crates of Biome or a repair of its own; none of them occurs in the 22,542 public files.
- A comment on its own line between `<` and the name of a JSX tag is printed as `<// x`, as in 0.1.10. The comment is kept, but other parsers may not read the result. No public file here has it.
- The instruction counts and tests are from Linux on x86-64. For Windows only clippy ran, no test. Nothing ran on macOS.
- `wip-text-kept-in-0-1-11` could not be deleted from here (GitHub access of this environment answers 403 to a delete). It holds the same commits as this branch and can go.
- The parity tests named above have to run in CI, where the right versions are installed.

## Release notes

`rasp fmt` no longer deletes text in these places. In a project with a `biome.json`, 0.1.10 could delete a comment beside the braces of an import (`import { tea } /* note */ from "./tea.js"`). With and without a `biome.json` it could delete text that stands beside a value in a table of `test.each`, `test.for` or `test.prop`. Both now stay where they are, and a table with such text is left as you wrote it. In a few rare places the formatter of Biome would still lose a comment or turn it into text of the program. rasp then leaves the file unchanged, names the comment and its line, and ends with exit code 2. If you formatted a project with 0.1.10 or an earlier version, look at the imports and test tables in that change: a deleted comment does not come back by itself.

READY cde42cfef973d20057c6339bc3f3f35cf6dc6978
