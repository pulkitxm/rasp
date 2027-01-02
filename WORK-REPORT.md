# No lost words: everything that is not a web language (WRC)

Work in progress: the numbers of the last runs are still missing.

Four faults were found in which `rasp fmt` loses text. All four are in the released 0.1.10. Each has a test that fails without the repair, one commit, and applies to `1d51d125d` without a conflict (tried with `git cherry-pick` in this order). A fifth commit closes the gap in the check that let the Ruby fault through.

## What was wrong and what changed

| Commit | What was lost | In 0.1.10 | Meaning of the code | How likely |
| --- | --- | --- | --- | --- |
| Keep the text in an unfinished paragraph or item tag of a Javadoc comment | In a Javadoc comment, `</p`, `</li`, `</dt` or `</dd` without its `>` took all text up to the next `>` away: sentences and whole `@param` lines. `<p id="x">` at the start of a comment went away as well. | yes | stays, only the comment loses text | Rare but real: one of 89,977 files, `MethodGenerator.java` of OpenJDK |
| Keep a comment in the head of an endless Ruby method | `def name(user) = # why` over two lines, when its first line is longer than `Layout/LineLength` allows: the comment was gone. Also in `rasp check --fix` through `Style/EndlessMethod`. | yes | stays | Likely in code for Ruby 3 with long comments, because the default settings are enough |
| Keep a note behind a +build line of a Go file | `// +build linux // the old form` beside a `//go:build` line: the note was gone. gofmt does the same. | yes | stays, `//go:build` decides | Very rare: the only lines of this kind in 75,261 files are in a test of Go itself |
| Leave a PHP file alone when it holds an empty group of imports | `use A\{};` was removed without a word. PHP does not accept this code, but the parser of rasp does. | yes | the broken file became a valid one | Very rare: one file of the tests of PHP |
| Leave a Ruby file alone when its layout corrections would change a comment | No fault of its own. Ruby was the only language here whose check after formatting did not look at comments. | yes | | |

The five repairs in short:

- Java: an unfinished closing tag is now ordinary text, and only a plain `<p>` at the start of a comment is left out. The check in `crates/rasp-java/src/check.rs` skipped the same text, so it could not see the loss. It now skips only tags that hold nothing else.
- Ruby: a method with a comment between its name, arguments and body stays as it is written. The check after formatting compares the text of all comments as well, and leaves the file as it is when one differs.
- Go: `// +build` lines with words that can be no build tag stay as they are written. All other lines are written as before, the same as gofmt.
- PHP: an empty group of imports counts in the check, so the file stays as it is and rasp says so.

