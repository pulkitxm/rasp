# land-58-next

The built-in Java and Kotlin support of land-58 (3493db26f) on top of `origin/main` at 027838e27, where #971 has landed.

#748 IN
#750 IN
#756 IN
#761 IN
#769 IN
#770 IN

## What it holds

- The branch is linear: main, then the content of the six pull requests as one commit (769de22ea), then two commits of this review: its fixes, and the work on the two numbers. A squash merge gives the same tree.
- The first commit is the merge of land-58 and the base, without the history of land-58, so no old commit with another author comes along.
- The difference between the base and that merge was compared with the difference that the six pull requests bring onto their own base. They are the same apart from the five files that both sides changed, which were merged by hand.
- The work was done on 7db605702. When #971 landed, main differed from it only in `tests/watch/unix.rs`, which repairs an unreliable test. The three commits were rebased without a conflict, and the difference they bring is byte for byte the same as before.

## What the review found and fixed

The whole difference was read in eight parts. Each finding was tried with the program and, where there is one, with the official tool. The fixes have tests; for Checkstyle and PMD the expected results come from the official programs.

Formatting

- Java files with an unusual blank in a comment, such as a no-break space, or with a Markdown fence in a `///` comment that google-java-format closes, were refused. They are formatted now, and a comment may change by nothing but that one added fence.
- Doc comments with many open tags, and long strings, took quadratic time.
- Java that nests without an end is refused with a message before the stack is used up. Long chains of `+` or calls still work.
- Nested function types in Kotlin took exponential time. They are read once now.
- The message about nesting no longer says that `[limits]` helps.

Checkstyle

- Findings that the official tool does not have, or that were missing: LeftCurly and RightCurly with an empty enum, an empty `switch`, a package or an import on the line of a type, and resources; EmptyCatchBlock with more than one comment; joined `///` comments; columns behind tabs; generics and comments without a space.
- A configuration file with an entity, with a pattern that nests too deep, with `errorLimit` 0 or with a filter of one TreeWalker is refused by the built-in linter and goes to the official one.
- A pattern that takes too long on a file is an error that names the file. Before, the findings were missing without a word.
- Repairing a configuration and reading suppressions took quadratic time.

PMD

- Types that refer to themselves, hundreds of overloads and thousands of type parameters could run without an end. Every such search has a limit now.
- `@SuppressWarnings` with a constant, on a type parameter and with violations that a rule hides itself; `violationSuppressXPath` that starts with `//`; messages with quotes.

Kotlin

- A name that a destructuring declaration uses keeps its import.
- `<` and `>` in a section of `.editorconfig` are plain characters, and long sections are read in linear time.

Settings of builds

- Formatters that a Gradle build or a pom sets up were missed, so rasp formatted files that belong to another tool: a formatter from the version catalog, Eclipse without a config file, ktfmt, scripts that are applied, and classes of a plugin. A style that is no literal, the files that the Gradle plugin of google-java-format leaves out, and the steps that fmt-maven-plugin skips are followed or named.
- Build files with a byte order mark are read.
- A build whose blocks open without an end, whose values grow, or whose patterns spell out more than 256 names stops in time. For the last case the cache of RuboCop results is off.

## The two numbers

Both were measured with binaries built like the ones of the job "No command gets slower", against the base 7db605702.

| | land-58 on this base | land-58-next | limit |
| --- | ---: | ---: | ---: |
| `check`, instructions for each more byte of plain text | 19.72 | 17.55 | 20 |
| lint one | +2.5% | +1.4% | +3% |
| python fmt warm | +2.3% | -0.8% | +3% |
| lint warm | +1.5% | +0.3% | +3% |
| files | +0.3% | +0.2% | +3% |
| loc | +0.5% | +0.5% | +3% |

- Plain text: the search for secrets had `xox` as its shortest word, so the vector search compared three bytes and checked many false starts. The six real prefixes (`xoxb-` and so on) let it compare four. That is 2.2 instructions per byte less.
- python fmt warm: `fmt` asked twice for each file whether it is Python, and each time took the path apart from its end. It asks once now, and reads the bytes behind the last dot. This makes every command a little cheaper.
- lint one: a thread looked for settings of ESLint, Biome and Stylelint that are not read. For one named file it runs without a thread, and it compares a file name with the 30 known names only when it can be one of them.

## Checked with public projects

The optimised binary of the final tree against the official programs, on the Java and Kotlin files of guava, okhttp, spring-petclinic and Exposed. The clones are deleted.

| Project | Checkstyle 14.5.0, places | PMD 7.30.0, findings | ktlint 2.0.0, places |
| --- | --- | --- | --- |
| guava, 3,198 files | 34,187, all the same | 20,532, two messages differ | |
| okhttp, 71 Java and 619 Kotlin files | 426, all the same | 62, all the same | 92, all the same |
| spring-petclinic, 50 files | 3,777, all the same | 9, all the same | |
| Exposed, 1,058 Kotlin files | | | 20,120, all the same |

- A place is a file, line, column and rule. Checkstyle and ktlint sometimes report one place more than once, and rasp reports it once. The words of the Checkstyle findings are rasp's own.
- The two PMD messages hold a number that PMD counts up while it runs (`capture#119 of ?`). rasp leaves the number out.
- google-java-format 2.0.0 on 3,319 files: in Google style every file is the same. In AOSP style 132 files differ from its first run and all 132 are the same as its second run, because rasp writes the settled form at once.
- ktlint formatting: okhttp is the same. In Exposed 12 files differ. One needs a second run of ktlint. The other 11 are the documented differences 20, 21 and 33 in `crates/rasp-kotlin/PARITY.md`: a string with a value whose text would change (7 files), a `return` in a function that returns `Unit`, which keeps the rule off for the whole file (2) and a comment that would move to other code (2). The 2 files that rasp refuses are templates that ktlint refuses as well.

## Checks

Everything ran on Linux. Unless a line says otherwise it ran on the tree before the rebase, which differs from the pushed one only in `tests/watch/unix.rs`.

| Check | Result |
| --- | --- |
| `cargo fmt --all --check`, on the pushed tree | clean |
| `cargo clippy --all-targets -- -D warnings`, on the pushed tree | clean |
| the other clippy run of CI | clean |
| `cargo check --all-targets --target x86_64-pc-windows-msvc` | clean; empty programs stood in for the C compiler and `lib` |
| `cargo test --workspace --no-fail-fast` | 9,745 pass, 5 fail, 20 ignored; the 5 are explained below |
| `cargo test --test watch`, on the pushed tree | 68 pass, 1 ignored |
| tests as a user that is not root | 109 programs, 3,813 pass, 2 fail; `honest_files` 26 of 26 |
| `cargo test --no-default-features --bin rasp` | 1,142 pass |
| Ruby suites with RuboCop 1.90.0 | pass |
| `rasp-oxc-css-parser` and `rasp-oxc-formatter-markdown` | pass |
| `PROPTEST_CASES=400 cargo test --test fuzz_fmt` | pass |
| `crash_proof` with a binary that aborts | 53 pass |
| `hard_inputs --ignored` without `every_case`, optimised binary | 5 pass |
| `scripts/bench.py count --limit 3` | passes; most is +1.4% (lint one) |
| size of the binary | +6.1% |
| licenses, versions, typos, scripts, action and eval tests | pass |
| `cargo package --workspace --locked --no-verify` | passes |
| `rasp --deny-warnings` and `rasp fmt --check` on this repository | clean |

The 5 failures of the workspace run come from this machine:

- `the_installed_programs_name_the_same_options`: `dnf` does not start with the Python of this machine. It passes with Python 3.12.
- `fmt_matches_gofmt_on_the_go_tree` and `fmt_matches_gofmt_simplify_on_the_go_tree`: the Go folder had no `test` folder. Both pass with a whole Go tree.
- `rust_files_match_rustfmt` and `unstable_options_match_nightly_rustfmt`: one file each, of the crates ureq 3.6.0 and simd-json 0.19.0 in the cargo folder of this machine. The base has the same two. Nothing here touches the Rust formatter.

The 2 failures of the user that is not root are `a_toolchain_without_clippy_makes_the_run_incomplete` and `rustup_installs_no_toolchain_unless_asked`. The path of cargo is compiled into them, and here it is below `/root`, which that user cannot enter. Both pass as root.

Not run: anything on macOS or Windows, the comparison with swift-format, and `every_case` of `hard_inputs`.

## Known and left

- Checkstyle: LeftCurly with `eol` on `int[] ab()[] {`, Indentation of explicit type arguments and in some odd layouts, and `new String[]` in `@SuppressWarnings`. A custom message with `{0}` keeps its own words.
- PMD rules about catches and logging take quadratic time in very large methods, as in PMD.
- A Kotlin rule that would change what a file means is off for the whole file, while `rasp lint` still counts its findings as fixable. PARITY.md says so.
- A large Kotlin file in which rasp has to look for such a rule takes long: 3.5 s for `ColumnType.kt` of Exposed with 1,700 lines.
- A `pom.xml` without a parent below a folder with a Spotless root takes the style of that root.
- A TypeScript interface with more than 1,000 lines of `() => void` and an `else if` chain of 1,100 links are refused, as in the base.

LAND READY 1332cd030710a796a885093bb0926afc05630e4e
