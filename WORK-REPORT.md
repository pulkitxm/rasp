# Work report: fuzz-before-0-2-0 (FZZ)

Eight faults repaired, one wrong alarm of a fuzz test corrected. Built on `one-settings-file-and-more-rules` at `5a9b02bf`. Every repair has a small made-up input as a test, one commit each.

## What was wrong and what changed

1. **Java: a file with a long `///` comment was refused.** When the line width broke a tag such as `<a href="...">` of a Markdown comment, the check after formatting compared the tags line by line, found half a tag on each side and said "formatting would change a comment". The lines of one comment are now compared together. The check became stricter in one place: the words of a plain `//` comment are compared letter by letter, and a `<` inside a tag of a `///` comment ends the tag. (nightly run 53120960123)
2. **`rasp check --fix` broke HTML, and `rasp lint --fix --fix-suggestions` broke JSX.** Rules that take an attribute out also took the white space on both sides of it: `<main⏎  tabindex="0" id="tea">` became `<mainid="tea">`, and `<nav⏎  role="navigation" id="tea">` became `<navid="tea">`, which is still valid JSX with another meaning. One space is kept now. New in 0.2.0, so no release had it.
3. **With `style = "biome"` rasp lost text.** A comment between the names and the `from` of an import (`import { a } /* tea */ from "a"`) and text beside the values of a `test.each` table (`${1} | ${2} // note`) were gone after `rasp fmt`. The fault is in the formatter of Biome. rasp now compares the comments and the tables before and after, names the file, leaves it as it is and ends with 2. The first form of this check looked for the text `.each` and missed `test. each`; the last fuzz run on the release build found that, and now the text of every template is compared. On 1487 public scripts with templates both forms refuse the same 11 files. (`biome_js_syntax`, already in `Cargo.lock` through the formatter, is now a direct dependency.)
4. **Lines that end with a carriage return alone counted as one long line.** Such a script or style sheet was taken for a minified file and left. With `end_of_line = "cr"` rasp refused on the second run what it had written on the first.
5. **`rasp deadcode` waited for ever** when a named pipe had the name of a style sheet, a page or a Python file. Special files found in a walk are left out now.
6. **`rasp fmt` of C, C++ and Objective-C measured the whole rest of a long string at every break.** A blob of 200 KB in one string literal took 0.9 s and 800 KB 14.7 s; now they take 0.03 s and 0.07 s. `tests/hard_inputs` has the shape: the second step of three times the size cost 8.5 times the instructions of the first (limit 5), now 3.0 times. One input of an existing test had to change: the third case of `a_huge_comment_stops_at_the_time_limit` (`crates/rasp-cfamily/tests/meaning.rs`) needs a string that is slow, and a plain one is fast now, so it is made of `ö`. The limit is the same. A long string with letters outside ASCII therefore still grows with the square of its length, up to the time limit.
7. **Two fixes that touch could join two words.** With `trailing-whitespace` and an HTML rule, `<html role="a"⏎aria-live="b" lang="en">` became `<htmllang="en">`: each fix left the space that the other one took. The first of the two now waits for the next round (`apply_counted` in `src/engine.rs`, for the fixes of every rule; the model that its random test compares with, `src/engine/before.rs`, has the same rule). Found by the fuzzing of this session.
8. **The copied rules of Biome (CSS, HTML, JSON and `biome/...`) wrote and compared the whole file for every finding with a fix.** A page with 1000 findings took 0.8 s, with 4000 findings 14 s. Only the branch of the tree that differs is read now. It still grows a little faster than the file, because all siblings of the changed element are looked at. With 4000 findings before and after, in release builds: HTML 13.3 s and 0.8 s, JavaScript 8.3 s and 0.8 s. Old and new way were compared inside one build and gave the same fix for every example of every rule (`tests/biome_examples.rs`), in the other rule tests, and in the fuzzing named below.

The fuzz test of Swift gave one wrong alarm: `@k1000k var a: T, b = nil` becomes two lines that both carry the attribute, as `swift-format` writes them, and the test took the name of the attribute for a comment that is printed twice. Only the test was changed (`tests/fuzz_fmt.rs`).

## Fuzzing

| Program | Seed | Length | Result |
| --- | --- | --- | --- |
| `fuzz_fmt`, all 36 languages, 5 minutes each | 1798882495 | 60 min, 3 at a time | one wrong alarm (Swift, above) |
| `fuzz_fmt`, Swift and the languages of the web, 15 minutes each | 1798888877 | 45 min, 3 at a time | no fault |
| Java mutations of 23125 public files | 1798879551 | 60 min | no fault |
| Kotlin mutations of 5770 public files | 1798880438 | 60 min | no fault |
| C family, 500000 broken files | 1798875643 | 19 min | no fault |
| C family, 500000 broken files, with the repair of long strings | 1798883269 | 23 min | no fault |
| Strings of 200000 random macros | 1798882835 | 61 min | no fault |
| Own programs for what is new in 0.2.0, five at a time (the last run two) | 875939, 878358, 880779, 884473, 888972, 893158, 894400 | 19, 40, 60, 50, 40, 30 and 25 min | faults 2, 3, 4 and 7 |

The own programs (not in the repository) write random projects: pages, style sheets and components with every CSS and HTML rule and `check --fix`, random `[fmt]` and `[lint]` tables, scripts and styles inside pages, config files of other tools and `rasp migrate`. They look for a crash, a second change, a lost comment, a tag or attribute that a fix changed, and a file that a fix broke. The run with seed 884473, on a debug build with every repair, had 16853 rounds and no fault. The run with seed 888972 had 36158 rounds and no fault, but its release build lacked the repairs of `rasp-java` and `rasp-cfamily` (1 and 6), because cargo took the objects of the BASE for them. It was therefore repeated on a complete release build (seed 893158: 52631 rounds, which found the gap in repair 3 named above), and the formatting of scripts, styles and pages once more on a debug build with that gap closed (seed 894400, 25 min: 22233 rounds, no fault); two more runs of the rules (3127 rounds, seeds 990101 and 990102) compared the old and the new way of fault 8. One Java and one Kotlin run of an hour before these are not counted, because their logs were lost.

## Tests and measurements

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: clean.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`: exit code 0. The container has no Microsoft compiler, so small stand-ins took the place of its C compiler and assembler. This proves the Rust code only, and nothing was run on Windows or macOS.
- `cargo test --workspace --no-fail-fast`: 956 test binaries, 12453 tests passed, 102 failed in 20 test files, 32 ignored. All 20 files pass when they run again with the tools in the versions of `scripts/install-parity-tools.sh` and with a normal terminal. The causes were knip, vulture, ripgrep and oxlint that were not installed, another version of Ruff and Prettier, and `TERM=dumb`, which I had set myself (`crash_proof`, `journeys`, `lint_watch`, `watch`). After the run started, three things changed: one line of `tests/fuzz_fmt.rs`; the check of repair 3 in `src/fmt/biome.rs`, after which the unit tests of the program and the 26 test files that have to do with Biome ran again and pass; and `crates/rasp-biome-rules/Cargo.toml`, where `test = false` is gone, so that the unit tests of that crate run (12 passed; they had never run in the workspace). The tests of both areas were run again and pass.
- Tests that take a permission away, as a user that is not root: `honest_files` (30 tests) and 37 more test files, the tests of `rasp-write` (119), `buf_folders` (12), `watch` (94) and the 1690 unit tests of the program all pass. A few first failed only because that user could not reach the `cargo` and the certificates of root, and passed with copies of them.
- `tests/hard_inputs -- --ignored --skip every_case` on the release build: 5 passed. This build and the one of the next line are from before the last change of `src/fmt/biome.rs`, which is only reached with `style = "biome"`.
- `scripts/bench.py count --limit 3`, set up as in the job "No command gets slower": every command between -0.1% and +0.5% (`watch`), the program +0.0%.

## Growth with nesting and length

Measured as CPU time at 1x, 2x, 4x and 8x, up to 64000 items in a row and 400 levels, for every language and for `fmt`, `check`, `lint`, `spell` and `deadcode`. Almost everything is linear. What grows faster, and why it was left:

| Shape | Time |
| --- | --- |
| Kotlin nested `when` | 50 levels 0.02 s, 200 0.25 s, 400 1.5 s |
| Kotlin `+`, `&&` and call chains | 1600 terms 0.09 s, 8000 1.07 s |
| Dart nested widgets | 100 levels 0.03 s, 400 1.1 s |
| C and C++ nested `?:` | 400 levels 0.3 s |
| C, C++ and Objective-C `a *****b`, `a < b && ...` | 1600 items 0.3 s to 0.5 s |
| SQL column lists and `OR` chains | 8000 items 4.6 s; rows of an `INSERT` are linear |
| Ruby `&&` in `lint` | 100 terms 0.03 s, 800 0.9 s, 2000 over 10 s |
| Swift imports and parameters in `lint` | 3000 0.06 s, 24000 3.8 s |
| PHP operator chains in `lint` | 4000 terms 0.04 s, 32000 3.7 s to 6.7 s |
| JavaScript `switch` in `lint` | 8000 cases 0.9 s and 1.3 GB |

I judged files of these sizes to be rare, and each needs seconds and not minutes, so nothing was changed for them. Ruff (`elif` chains, the same name set again and again), clang-tidy (one word of 40 KB needs 6 s) and ShellCheck grow in the same way when the official programs run alone.

## Files as the world has them

- 332 example files of 32 languages in 19 variants each (BOM, CRLF, mixed ends, no last line break, tabs, NUL, invalid UTF-8 and others) through `fmt`; 396 files through `check` and `check --fix`, 112 through `spell` and `spell --fix`, 39 through `lint` and `lint --fix`: no crash, no second change, no file changed that could not be read.
- 10 MB in one line for `fmt`, `loc`, `grep`, `deadcode` and `files`, 5 MB for `check --fix`, `spell` and `lint`: no crash. Slow ones: `lint` of Kotlin 25 s, of a C table 11 s and of Protobuf 10 s; `fmt` of MDX, Kotlin and SQL was stopped at the limit of the measurement (8 s to 12 s) at 10 MB, and grows in a straight line below that; clang-tidy does not end in useful time on a C file that is one word of 5 MB.
- 1155 files and 280 folders with odd names (spaces, quotes, line breaks, leading dashes, control characters), links in circles, pipes, devices, folders and files without read permission as a user that is not root, for every command that reads or writes files: no crash, and no write by a command that only reads.

## Left as it is

- A pipe in the place of a config file (`tsconfig.json`, `ruff.toml` and others) is still waited for, because a pipe can be meant there.
- `fmt -l`, `fmt --diff`, `files`, `grep`, `deadcode` and `doctor` print an escape character in a file name as it is.
- `rasp lint --fix` and `rasp fmt` of Kotlin write line feeds into a file with CRLF, as ktlint does.
- A Markdown file of 1.6 MB with thousands of runs of backticks of growing length does not settle; it is named and left as it is.
- When rasp is ended with `kill -9`, an external tool that it started runs on to its end.

## For the coordinator

- `wip-fuzz-before-0-2-0` could not be deleted: GitHub answered 403 to the deletion, while normal pushes work. It points to the same commit as this branch and can be deleted.

## For the release notes

- Java: a long `///` comment no longer stops a file from being formatted.
- `style = "biome"`: a file from which Biome's formatter would lose a comment or a note in a test table is named and left as it is.
- Scripts and style sheets with old Mac line ends are formatted.
- `rasp deadcode` no longer waits for a named pipe.
- `rasp check --fix`: two fixes that touch no longer take the last space between two words.
- `rasp fmt` of C, C++ and Objective-C is fast with very long strings. `rasp check` and `rasp lint` are fast on a file with thousands of findings that can be fixed.
- The faults in the HTML and JSX fixes were never in a release, so they need no note.

READY 0f764b2641c968e12e4e553228c3b3aea17c66ad
