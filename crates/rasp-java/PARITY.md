# Java parity

Date: 2026-12-22

The formatter is a port of google-java-format 2.0.0. The judge is the official
`google-java-format-2.0.0-all-deps.jar` on OpenJDK 25.0.5.

## What is compared

55,411 `.java` files from the release source jars of 59 open source projects on Maven Central.
`tests/corpus.txt` pins each jar by version and SHA-256. Every file is compared byte by byte in
both styles. Release source jars are used in place of git checkouts, because the machine that runs
the comparison can reach only this repository on GitHub. The jars do not hold the lint
configuration files of the projects.

## Formatter

| Style  |  Files | Identical | Both reject | The official tool crashes | Different |
| ------ | -----: | --------: | ----------: | ------------------------: | --------: |
| Google | 55,411 |    55,392 |          17 |                         2 |         0 |
| AOSP   | 55,411 |    55,392 |          17 |                         2 |         0 |

This compares one run of each tool.

- "Both reject" are 12 files with a comment or a line break inside an import, 2 files with a
  comment between two groups of imports, and 3 files that call a method named `yield` without a
  qualifier. Both tools leave them as they are.
- The official tool dies with a `StackOverflowError` in `RemoveUnusedImports` on two files of
  lucene-analysis-common 10.1.0 with strings of thousands of parts, `HTMLStripCharFilter.java` and
  `UAX29URLEmailTokenizerImpl.java`. With a larger Java stack (`-Xss900m`) it formats them, and its
  output is then identical to that of rasp.

### Where the official tool is not stable

rasp repeats the formatting until nothing changes, so a second run never changes a file.
The official tool is not stable on 593 files in Google style and on 4,295 files in AOSP style.
On those files the output of rasp differs from one run of the official tool. Causes:

- A long string that is split gets a continuation indent that the next run corrects. In AOSP style
  this happens for almost every split string.
- A `//` comment that is wrapped after the last token of a line is aligned with the comment, and
  the next run moves it to the indent of the code.
- In three files the official tool adds one more `<p>` to a doc comment on every run and never
  settles. rasp formats these files and leaves their doc comments as they are. An example is in
  `DIVERGENCES.md`.

### Settled output

On the files where the official tool is not stable, it was run again up to seven times until
nothing changed, and the result was compared with one run of rasp.

| Style  | Files | Identical | The official tool never settles |
| ------ | ----: | --------: | ------------------------------: |
| Google |   593 |       590 |                               3 |
| AOSP   | 4,295 |     4,292 |                               3 |

A second comparison covers hibernate-core 8, quarkus-core, quarkus-test-common, the Quarkus code
samples and netty-testsuite-autobahn. Two kinds of files differ from the settled output, and in both
the official tool is wrong: doc comments that get one more `<p>` on every run, and the tabs in front
of a Markdown doc comment that the official parser rejects. Both are in `DIVERGENCES.md`. When a
Markdown doc comment leaves a code fence open, the official tool adds the closing fence, and rasp
accepts that as a change that keeps the meaning.

### Imports that only a doc comment uses

The official tool keeps an import when a doc comment refers to it. `tests/doc_references.tsv` holds
287 doc comments, valid and broken, each as `/** */` and as `///`, with the imports that the
official tool keeps. rasp keeps the same ones in all 574 cases.

### Safety

After formatting, the tokens, the values of the strings and the text of all comments are compared
with the input. A file that fails this check is left as it is. No file of the corpus fails it.
71,940 randomly changed files gave no crash, no output that a second run changes and no output that
a second run rejects.

### Switches

3,000 files of the corpus were compared with each of `--skip-sorting-imports`,
`--skip-removing-unused-imports`, `--skip-reflowing-long-strings` and `--skip-javadoc-formatting`:
0 different.

### Speed

2,000 files (23 MB on disk), 4 cores, no cache, copied fresh before each run:

| Tool                                |   Wall |    CPU |
| ----------------------------------- | -----: | -----: |
| `rasp fmt`, thin LTO, median of 3   |  2.9 s |  9.2 s |
| google-java-format 2.0.0 jar, 1 run | 22.7 s | 87.0 s |

rasp formats every file twice in that time, to prove that a second run changes nothing. A later
change cut the instructions for one large file by 40%; the table is from before that change.

### Parser

The lexer and the parser give the same tokens, comments, tree and positions as the parser of
JDK 25 on 47,715 files. Input that is refused, so the file is left as it is: unicode escapes
outside strings, characters and comments, a byte order mark, and invisible characters in names.

## State in rasp

`rasp fmt` uses this crate. The download of google-java-format, its jar and the `runtime` option
are removed. `tests/java_format_parity.rs` compares rasp with the official tool in CI, with the
default options and with each of the five switches. Java lint still uses the official checkstyle
and PMD.

## Size

A thin LTO build of rasp with the formatter is 109,086,544 bytes, the build of the main branch it
starts from 108,519,696 bytes: 566,848 bytes more.
