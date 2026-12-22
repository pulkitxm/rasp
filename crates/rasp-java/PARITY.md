# Java parity

Date: 2026-12-22

The formatter is a port of google-java-format 2.0.0. The judge is the official
`google-java-format-2.0.0-all-deps.jar` on OpenJDK 25.0.5.

## What is compared

47,715 `.java` files from the release source jars of 48 open source projects on Maven Central,
each pinned by version and SHA-256. Every file is compared byte by byte in both styles.
Release source jars are used in place of git checkouts, because the machine that runs the
comparison can reach only this repository on GitHub. The jars do not hold the lint configuration
files of the projects.

## Formatter

| Style  |  Files | Identical | Both reject | Different |
| ------ | -----: | --------: | ----------: | --------: |
| Google | 47,715 |    47,670 |          45 |         0 |
| AOSP   | 47,715 |    47,670 |          45 |         0 |

This compares one run of each tool. "Both reject" are files with a comment between two imports:
both tools refuse to sort them and leave the file as it is.

### Where the official tool is not stable

rasp repeats the formatting until nothing changes, so a second run never changes a file.
The official tool is not stable on 522 files in Google style and on 4,099 files in AOSP style.
On those files the output of rasp differs from one run of the official tool. Causes:

- A long string that is split gets a continuation indent that the next run corrects. In AOSP style
  this happens for almost every split string.
- A `//` comment that is wrapped after the last token of a line is aligned with the comment, and
  the next run moves it to the indent of the code.
- In two files the official tool adds one more `<p>` to a doc comment on every run and never
  settles. rasp formats these files and leaves their doc comments as they are.
- In one more file, in AOSP style only, the official tool alternates between two ways to split a
  string. rasp formats the file and leaves its strings as they are.
- In one file the official tool wraps the comment behind an import, and then rejects its own
  output. rasp leaves the file as it is and says why.

### Safety

After formatting, the tokens, the values of the strings and the text of all comments are compared
with the input. A file that fails this check is left as it is. No file of the corpus fails it.

### Settled output

On the files where the official tool is not stable, it was run again and again until nothing
changed, and the result was compared with one run of rasp.

| Style  | Files | Identical | The official tool never settles |
| ------ | ----: | --------: | ------------------------------: |
| Google |   521 |       519 |                               2 |

AOSP style is being compared.

### Parser

The lexer and the parser give the same tokens, comments, tree and positions as the parser of
JDK 25 on all 47,715 files. Input that is refused, so the file is left as it is: unicode escapes
outside strings, characters and comments, a byte order mark, and invisible characters in names.

## State in rasp

`rasp fmt` uses this crate. The download of google-java-format, its jar and the `runtime` option
are removed. `tests/java_format_parity.rs` compares rasp with the official tool in CI, with the
default options and with each of the five switches. Java lint still uses the official checkstyle
and PMD.

## Not measured yet

- Speed against the official tool on a quiet machine.
- Size added to the binary.

## Next

1. Compare the four switches on a sample of the corpus.
2. The default rules of checkstyle and PMD.
