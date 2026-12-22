# Parity with swift-format and SwiftLint

Updated: 2026-12-22

## Reference tools

| Tool         | Version | Where the binary comes from                                                          |
| ------------ | ------- | ------------------------------------------------------------------------------------ |
| swift-format | 6.4.4   | the official `swift:6.4.4-noble` container image                                     |
| SwiftLint    | 0.65.1  | nixpkgs binary cache, which repackages the `swiftlint_linux_amd64.zip` release asset |

The Rust code is a port of the `swift-6.4.2-RELEASE` source of swift-format and swift-syntax. The 6.4.4 binary is the judge.

## Test files

| Corpus                                                                                     | Swift files |
| ------------------------------------------------------------------------------------------ | ----------- |
| Source release of Swift 6.1.3: 38 swiftlang and apple repositories at their release pins   | 26,968      |
| 269 released npm packages that carry Swift sources, such as Expo, Capacitor and lottie-ios | 5,049       |

Files keep the `.swift-format` and `.swiftlint.yml` files that come with them. GitHub is not reachable for other repositories from the machine that does this work, so pinned releases from package registries stand in for clones.

## Formatter

State: complete. It is not wired into the commands of rasp yet; that follows once the lint rules are done.

32,016 files, each with the `.swift-format` file that applies to it, one pass of the official tool against one pass of this crate:

| Result                                                 | Files  |
| ------------------------------------------------------ | ------ |
| Compared                                               | 32,016 |
| Byte-identical                                         | 25,037 |
| Refused by both tools (mostly invalid code on purpose) | 6,882  |
| Different, each one a bug of swift-format listed below | 69     |
| Refused here, because swift-format writes broken code  | 28     |
| Not explained                                          | 0      |

The same comparison on 12,606 files (everything except the `swift` repository) with three other configurations that turn on more rules and change the layout options:

| Configuration                                                        | Identical | Refused by both | Bugs of swift-format |
| -------------------------------------------------------------------- | --------- | --------------- | -------------------- |
| 120 columns, 4 spaces, one argument per line                         | 12,572    | 11              | 23                   |
| 80 columns, tabs, existing line breaks ignored, all strings reflowed | 9,794     | 12              | 2,800                |
| 60 columns, 3 spaces, no trailing commas, long strings reflowed      | 12,527    | 11              | 68                   |

2,706 files of the second row differ because swift-format removes their blank lines (bug 8).

A second run changes nothing in any file that this crate formats: `format` repeats the pass until the text is stable. swift-format itself is unstable on 53 files of the first comparison. There this crate writes the stable text, which is the result of the second official run in 47 of them; the other files also have one of the bugs below.

### Bugs of swift-format 6.4.4

This crate differs on purpose in these cases. The counts are files of the first comparison by main cause.

| #   | Files | What swift-format does                                                                                         | Example                                                        | What this crate does                  |
| --- | ----- | -------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------- | ------------------------------------- |
| 1   | 28    | Rules delete comments: merged duplicate imports, `fallthrough` cases, parentheses around conditions            | `case 1: // note` followed by `fallthrough`                    | Skips that rule in the file           |
| 2   | 26    | Glues words of attributes and generic clauses together, so the code does not parse any more                    | `reversewhere`, `Collectionwhere`, `notEscapingself`           | Writes a space                        |
| 3   | 15    | Writes `A< >` as `A<>`, which is an operator                                                                   | `Outer< >.self` becomes `Outer<>.self`                         | Writes `A< >`                         |
| 4   | 15    | Leaves a space between `.` and a comment, so the code does not parse any more                                  | `print(a . /*note*/b)` becomes `print(a. /*note*/b)`           | Leaves the file as it is and says why |
| 5   | 6     | Moves lines of a multi-line interpolation left of the string around them, which is an error                    | `\(` and `)` on different lines of a `"""` string              | Moves the lines with the string       |
| 6   | 3     | Removes a semicolon or parentheses that the code needs                                                         | `return;` and then `g()` becomes `return` with the value `g()` | Keeps them                            |
| 7   | 3     | Breaks a line before an operator, which gives the operator another meaning                                     | `...x` at the start of a line                                  | Leaves the file as it is and says why |
| 8   | 0     | Removes blank lines with spaces when `respectsExistingLineBreaks` is off and `indentBlankLines` is on          | the second run removes the blank lines of the first run        | Keeps them                            |
| 9   | 0     | Adds one more `\` line to a long string on every run with `reflowMultilineStringLiterals: onlyLinesOverLength` | a line longer than the limit that ends with `\`                | Does not add the line                 |
| 10  | 0     | Joins `#if` or `#endif` to the line before or after it when `respectsExistingLineBreaks` is off                | `#endif@available(...)`                                        | Leaves the file as it is and says why |

The one file left is a test file with a byte order mark that swift-format drops or keeps depending on whether anything else changes; this crate gives the same result over the whole run. The comments and the code of every file are compared before and after, so a case that is not in this list leaves the file as it is too.

### Speed and size

4,971 files with 672,258 lines, on the same machine:

| Tool                                 | Time   |
| ------------------------------------ | ------ |
| swift-format 6.4.4, one thread       | 59.9 s |
| swift-format 6.4.4 with 4 threads    | 18.7 s |
| This crate, one thread, one pass     | 13.5 s |
| This crate, one thread, until stable | 22.1 s |

A small program with only the formatter is 1.2 MB; an empty Rust program is 0.3 MB. So the formatter adds about 0.9 MB.

## Linter

State: in progress. The engine is done: configuration files (nested, parent and child), `swiftlint:` comments, reports and fixes. The default rules follow in five groups at the same time.

Findings are compared as a set of rule, line, column, severity and message, on 13,067 files (the packages and the projects without the `swift` repository) and on 12,034 files of the `swift` repository. Fixes are compared byte for byte.

| Rule                       | Official findings | Same here | Only official | Only here |
| -------------------------- | ----------------- | --------- | ------------- | --------- |
| line_length                | 66,141            | 66,141    | 0             | 0         |
| comma                      | 46,335            | 46,335    | 0             | 0         |
| trailing_whitespace        | 44,933            | 44,933    | 0             | 0         |
| blanket_disable_command    | 29                | 29        | 0             | 0         |
| invalid_swiftlint_command  | 0                 | 0         | 0             | 0         |

The examples of the documentation of each finished rule, with the result of the official binary, are in `tests/lint` and run with the tests of the crate.

### Bugs of SwiftLint 0.65.1

| #   | What SwiftLint does                                                                       | Example                          | What this crate does              |
| --- | ----------------------------------------------------------------------------------------- | -------------------------------- | --------------------------------- |
| 1   | The fix of `comma` deletes the comment next to the comma                                  | `f(a, // note` and `b)`          | Fixes the spaces and keeps it     |
| 2   | On Linux every line of a file with CRLF line ends counts twice, so the lines are wrong    | line 10 is reported as line 19   | Reports the real line             |

### Not comparable

The official Linux binary cannot run `statement_position` and `custom_rules`, because both ask for SourceKit there. Both follow the documentation here.

## Next

1. The default rules of SwiftLint.
2. Wire both into rasp, remove the downloads, add parity tests.
