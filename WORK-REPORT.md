# No lost words: everything that is not a web language (WRC)

**0.1.11 needs one more commit.** `wip-all-repairs-of-0-1-11` holds "Leave a Ruby file alone when its layout corrections would change a comment". That commit alone is wrong: it refuses every Ruby file with a comment like `##foo`, which 0.1.10 formats. Pick "Format a Ruby file with a comment like ##foo again" (9bca818be9b03ead9310a4fa55b83fd2db746480) as well, or leave both out. The fault itself is repaired by "Keep a comment in the head of an endless Ruby method", which needs neither.

Work in progress: the last runs with the repaired build are still missing.

Four faults were found in which `rasp fmt` loses text. All four are in the released 0.1.10. Each has a test that fails without the repair, one commit, and applies to `1d51d125d` without a conflict (tried with `git cherry-pick`, in this order). A fifth commit closes the gap in the check that let the Ruby fault through.

## What was wrong and what changed

| Commit | What was lost | In 0.1.10 | Meaning of the code | How likely |
| --- | --- | --- | --- | --- |
| Keep the text in an unfinished paragraph or item tag of a Javadoc comment | In a Javadoc comment, `</p`, `</li`, `</dt` or `</dd` without its `>` took all text up to the next `>` away: sentences and whole `@param` lines. `<p id="x">` at the start of a comment went away as well. | yes | stays, only the comment loses text | Rare but real: one of 89,977 files, `MethodGenerator.java` of OpenJDK |
| Keep a comment in the head of an endless Ruby method | `def name(user) = # why` over two lines, when its first line is longer than `Layout/LineLength` allows: the comment was gone. Also in `rasp check --fix` through `Style/EndlessMethod`. | yes | stays | Likely in code for Ruby 3 with long comments, because the default settings are enough. Not seen in 37,705 files, most of which are older than this syntax |
| Keep a note behind a +build line of a Go file | `// +build linux // the old form` beside a `//go:build` line: the note was gone. gofmt does the same. | yes | stays, `//go:build` decides | Very rare: in 75,261 files only in a test of Go itself |
| Leave a PHP file alone when it holds an empty group of imports | `use A\{};` was removed without a word. PHP does not accept this code, but the parser of rasp does. | yes | the broken file became a valid one | Very rare: one file of the tests of PHP in 42,288 |
| Leave a Ruby file alone when its layout corrections would change a comment | No fault of its own. Ruby was the only language here whose check after formatting did not look at comments. | yes | | |

The repairs in short:

- Java: an unfinished closing tag is now ordinary text, and only a plain `<p>` at the start of a comment is left out. The check in `crates/rasp-java/src/check.rs` skipped the same text, so it could not see the loss. It now skips only tags that hold nothing else.
- Ruby: a method with a comment between its name, arguments and body stays as it is written. The check after formatting compares the text of all comments as well, and leaves the file as it is when one differs.
- Go: `// +build` lines with words that can be no build tag stay as they are written. All other lines are written as before, the same as gofmt.
- PHP: an empty group of imports counts in the check, so the file stays as it is and rasp says so.

## The tool

`eval/code_words.py` counts words, numbers, string contents, comments and signs of every file before and after `rasp fmt`. It reads the bytes and uses no parser of rasp. The differences that a style asks for are listed per language with the reason. With `--marks` it puts a unique word, a comment, a ruler, a switch such as `// fmt: off`, or an odd blank between every two tokens, one after the other, and demands that the mark is there afterwards or that the file is refused. Its tests are in `eval/test_code_words.py`, its sample files in `eval/code_words/`.

The brief names it `eval/words.py`. It is called `code_words.py` because the session for the web languages writes a file with that name.

## Files

All runs in this table use a build without the repairs. Together 589,470 files: the source packages of compilers, formatters, standard libraries and large projects, with their test suites.

| Language | Files | Changed | Refused | To look at |
| --- | ---: | ---: | ---: | ---: |
| C, C++, Objective-C | 142,846 | 123,409 | 939 | 383 |
| Java | 89,977 | 83,105 | 315 | 157 |
| Go | 75,261 | 1,576 | 237 | 18 |
| Python | 69,803 | 38,926 | 155 | 143 |
| Rust | 54,711 | 19,369 | 4,842 | 393 |
| PHP | 42,288 | 37,723 | 180 | 105 |
| Ruby | 37,705 | 19,498 | 195 | 5 |
| Swift | 26,807 | 15,854 | 6,890 | 84 |
| Kotlin | 16,550 | 15,698 | 14 | 2 |
| Shell | 14,695 | 11,348 | 183 | 52 |
| SQL | 10,989 | 5,454 | 146 | 9 |
| Terraform | 3,212 | 716 | 15 | 4 |
| TOML | 3,202 | 1,563 | 107 | 0 |
| Protobuf | 1,370 | 1,010 | 15 | 0 |
| Dart | 54 | 27 | 0 | 0 |

Every file to look at was judged. Three files showed a fault of the first table. The others are changes that the style asks for: unused and repeated imports, grouped PHP imports, `null|x` to `?x`, redundant `internal`, `Array<A>` to `[A]`, closing notes of C++ namespaces, `${a/b}` to `${a/b/}`, case of keywords.
