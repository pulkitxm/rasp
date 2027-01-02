# No lost words: everything that is not a web language (WRC)

Five faults were found in which `rasp fmt` loses text. All five are in the released 0.1.10. Each has a test that fails without the repair, one commit, and applies to `1d51d125d` without a conflict (tried with `git cherry-pick`, in this order). One more commit closes the gap in the check that let the Ruby fault through, and another one corrects that commit.

## What was wrong and what changed

| Commit | What was lost | In 0.1.10 | Meaning of the code | How likely |
| --- | --- | --- | --- | --- |
| Keep the text in an unfinished paragraph or item tag of a Javadoc comment | In a Javadoc comment, `</p`, `</li`, `</dt` or `</dd` without its `>` took all text up to the next `>` away: sentences and whole `@param` lines. `<p id="x">` at the start of a comment went away as well. | yes | stays, only the comment loses text | Rare but real: one of 89,977 files, `MethodGenerator.java` of OpenJDK |
| Keep a comment in the head of an endless Ruby method | `def name(user) = # why` over two lines, when its first line is longer than `Layout/LineLength` allows: the comment was gone. Also in `rasp check --fix` through `Style/EndlessMethod`. | yes | stays | Likely in code for Ruby 3 with long comments, because the default settings are enough. Not seen in 37,705 files, most of which are older than this syntax |
| Keep a note behind a +build line of a Go file | `// +build linux // the old form` beside a `//go:build` line: the note was gone. gofmt does the same. | yes | stays, `//go:build` decides | Very rare: in 75,261 files only in a test of Go itself |
| Leave a PHP file alone when it holds an empty group of imports | `use A\{};` was removed without a word. PHP does not accept this code, but the parser of rasp does. | yes | the broken file became a valid one | Very rare: one file of the tests of PHP in 42,288 |
| Keep a +build line of a Go file that names more than its go:build line | `// +build linux see issue 123` beside `//go:build linux`: every word of the note could be a build tag, so the line was written anew without it. | yes | stays | Very rare |
| Leave a Ruby file alone when its layout corrections would change a comment | No fault of its own. The check after formatting a Ruby file did not look at comments, as the checks of Go, Java, Dart, Swift, Protobuf, shell and C do. | yes | | |
| Format a Ruby file with a comment like ##foo again | A mistake of the commit above, never released. Always take both or none. | no | | |

The repairs in short:

- Java: an unfinished closing tag is now ordinary text, and only a plain `<p>` at the start of a comment is left out. The check in `crates/rasp-java/src/check.rs` skipped the same text, so it could not see the loss. It now skips only tags that hold nothing else.
- Ruby: a method with a comment between its name, arguments and body stays as it is written. The check after formatting compares the text of all comments as well, and leaves the file as it is when one differs.
- Go: `// +build` lines stay as they are written when they hold words that can be no build tag, or tags that the `//go:build` line does not have. All other lines are written anew from the `//go:build` line as before, the same as gofmt.
- PHP: an empty group of imports counts in the check, so the file stays as it is and rasp says so.

The commits in the order of this branch, and the state of `release-0.1.11` at 12:05 UTC: it holds all seven.

1. 139c5983e Keep the text in an unfinished paragraph or item tag of a Javadoc comment
2. b6edb3c46 Keep a note behind a +build line of a Go file
3. 54a6b7e40 Keep a comment in the head of an endless Ruby method
4. b1dca5360 Leave a Ruby file alone when its layout corrections would change a comment
5. 2cd8e9398 Leave a PHP file alone when it holds an empty group of imports
6. fbff24971 Format a Ruby file with a comment like ##foo again
7. 851d3d38c Keep a +build line of a Go file that names more than its go:build line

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

The same files with the repairs:

| Language | Files | Changed | Refused | Words lost |
| --- | ---: | ---: | ---: | --- |
| Java | 89,977 | 83,105 | 315, as before | none |
| Go | 75,269 | 1,577 | 244 | none (this run was before the second repair of Go) |
| PHP | 42,289 | 37,722 | 182, before 180 | none |
| Ruby | 38,003 | 19,644 | 208 | none (this run was before the correction for `##foo`, which explains some of the refusals) |

The folder had grown by a few files between the two runs of Go and Ruby. So both builds were compared file by file as well:

- Go, 75,261 files, before the second repair of Go: 237 refused by both, and only the two copies of `buildtag5.go` of Go come out differently. This is the first repair. The second one is covered by its test, by random comments and by the comparison with gofmt below.
- Ruby, 12,000 files, with the correction: the same 27 refused by both, and every result is the same.

## Marks and random comments

- Marks between every two tokens, one after the other, in samples of every syntax form: no language loses one apart from the Ruby fault. Each language ran with three sets of settings, among them narrow lines and the optional rules. A second set of samples holds the newest syntax of each language.
- Two to four comments at once at random places: 1,000 to 1,500 files per language and seed, several seeds and settings, samples and real files. Two losses, the Ruby and the Go fault.
- Comments with random content (HTML tags, Javadoc tags, lists, code blocks, tables, odd blanks): 1,000 to 1,500 files per language with the default settings. 21 Java files lost text, all through the Javadoc fault. With the repairs 4,500 files each of Java, Go, Ruby and PHP lose nothing.

## Speed

`scripts/bench.py count`, both programs built like in the job "No command gets slower": every command between -0.3% and +0.1%. The project of that script holds no Ruby, Go, Java or PHP, so `rasp fmt` was counted over 60 real files of each as well: Ruby -0.10%, Go 0.00%, Java -0.32%, PHP +0.11%.

## Tests

- `cargo fmt --all --check` is clean. `cargo clippy` with `-D warnings` is clean over the whole workspace on Linux, and with `scripts/clippy-elsewhere.py` for Windows and macOS. A plain `cargo check` for Windows stops in this container at a dependency that needs an assembler for Windows, and that script exists for this case.
- `cargo test --workspace --no-fail-fast` with the settings of `.github/tests.toml`: 12,450 pass, 97 fail, 32 are ignored. All 97 are in 16 files that compare rasp with programs which this container does not have (knip, vulture, ruff, ripgrep, oxlint, Prettier). With these programs installed, 15 of the 16 files pass. In `tests/oxlint_parity.rs` 61 pass and 2 fail, `--help` and `-h`, because the oxlint of npm prints its usage without its name.
- As a user that is not root: `tests/honest_files.rs` passes, 30 of 30. Of the other test files that take a permission away, the only failures come from programs that this user could not download (lychee, ShellCheck) and from one test that needs the Rust folder of root.
- Compared with the official programs: rasp writes what gofmt 1.27.5 writes on the Go tree (`tests/go_parity.rs`, all 9 pass), and the tests against RuboCop 1.93.0 and clang-format 23.1.8 pass. In `tests/java_format_parity.rs` one of 7 fails here, `matches_google_java_format`. It stops at `Docs.java`, where only a `///` comment differs: google-java-format leaves it as it is, rasp formats it. The likely reason is the Java 21 of this container, which was not tried with a newer Java. rasp without and with the repairs writes the same for all files of `crates/rasp-java/tests/fixtures`, so the repairs are not the reason.
- `python3 -m unittest discover -s eval`: 311 pass.

## On top of 0.1.10

The seven commits that change code, applied to `1d51d125d`: no conflict, and every test of `rasp-go`, `rasp-java` and `rasp-ruby` passes there.

## Still open

- `wip-no-lost-words-code` still exists: GitHub answered 403 to `git push origin --delete`, twice. It holds nothing that is needed from this session and can be deleted. Its two notes of other sessions, `FOR-THE-INTEGRATOR.md` and `READ-FIRST.md`, are not on this branch. The first is also on `wip-right-answers-in-0-1-11`.
- Migrations of 0.1.11 (`src/migrate`, `src/hooks/migrate.rs`): a note on the wip branch asked this session at 10:56 UTC to take them over and to push them to `wip-group-three-migrations`. The brief of this session allows neither, so nothing was started. The findings are also on `group-three-findings` and the other branches of that group.
- Swift: a `/// note` in front of the `;` after an enum case is written twice. Text is added, none is lost.
- Kotlin: some `when` entries on one line with comments between them end in an internal error. The file stays as it is.
- Go: a `// +build` line that only differs in signs, such as `!linux` beside `//go:build linux`, is written anew from the `//go:build` line, as gofmt does. No word is lost.
- C and C++: a closing note that holds only the name of a namespace, such as `// end namespace a` or a wrong name, is replaced by the right one, as clang-format does. A note with any other word stays.
- Ruby: `rasp check --fix` runs more rules than `rasp fmt`, and its check does not compare comments. Only the rule in which the fault was found was repaired there.
- Lua, Nix and Dockerfile are not formatted by rasp, so nothing was tested for them.

## For the release notes

- `rasp fmt` keeps text in Javadoc comments behind an unfinished `</p`, `</li`, `</dt` or `</dd`, and a `<p>` with attributes at the start of a comment.
- `rasp fmt` and `rasp check --fix` keep a comment in the head of an endless Ruby method with a long first line.
- `rasp fmt` keeps notes behind the `// +build` lines of Go files.
- `rasp fmt` leaves PHP files with an empty group of imports as they are and says so.

READY 851d3d38c48022fce95d391c7dc847df563fbff0
