# Java parity

Date: 2026-12-22

| Part                     | State                                                     |
| ------------------------ | --------------------------------------------------------- |
| google-java-format       | done, used by `rasp fmt`, the download of the jar is gone |
| checkstyle default rules | in work, `rasp lint` still runs the official tool         |
| PMD quickstart rules     | in work, `rasp lint` still runs the official tool         |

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
| AOSP   | 4,098 |     4,095 |                               3 |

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
JDK 25 on all 47,715 files. Input that is refused, so the file is left as it is: unicode escapes
outside strings, characters and comments, a byte order mark, and invisible characters in names.

## State in rasp

`rasp fmt` uses this crate. The download of google-java-format, its jar and the `runtime` option
are removed. `tests/java_format_parity.rs` compares rasp with the official tool in CI, with the
default options and with each of the five switches. Java lint still uses the official checkstyle
and PMD.

## Lint: checkstyle

The rules of `google_checks.xml` are written from the public description of the rules and from the
output of the official 14.5.0 binary. No checkstyle source, test or message text is used.
The comparison is the set of file, line, column and rule. Work in progress, not used by `rasp lint`.

46,675 files of the corpus, `@SuppressWarnings` and `CHECKSTYLE.OFF` comments included (1,040 more
files are being compared, the first run of the official tool over them was cut off):

- 82 rules report exactly the same places, 2,345,020 findings in total. The largest: FileTabCharacter
  1,075,838, LineLength 330,951, ParenPad 185,072, MissingJavadocMethod 104,741, CustomImportOrder
  91,227, SummaryJavadoc 56,869, EmptyLineSeparator 52,018, LeftCurlyEol 50,853.
- The others so far:

| Rule                |      Same | Missing | Extra |
| ------------------- | --------: | ------: | ----: |
| Indentation         | 2,662,329 |      10 |    61 |
| CommentsIndentation |         0 |   1,472 |     0 |

`tests/checkstyle` holds 20 synthetic files with the findings of the official binary.

Known differences, none of them in the corpus. OneStatementPerLine: when several anonymous classes
with members are nested in the arguments of one constructor call or enum constant on a single line,
the official tool carries the end of an inner statement over to the outer one, as in
`N n = new N(new N() { int a; }) { };`, and reports it. rasp does not. The official tool also reads `@SuppressWarnings` on the use of a type, such as
`new @SuppressWarnings("all") A()`, and then drops every finding up to the end of the file. The
language does not allow the annotation there, so rasp ignores it.

## Lint: PMD

The rules of `rulesets/java/quickstart.xml` are ported from the sources of PMD 7.30.0 (licence notice
in `src/lint/pmd/mod.rs`, text in `LICENSE-pmd`). The comparison is the set of file, begin and end
position and rule. Work in progress, not used by `rasp lint`.

2,994 files of the corpus (the 6 others of the 3,000 make PMD itself fail with an exception):

- 62 of the 122 rules are ported and in use. 43 of them occur in these files, and 40 of those report
  exactly the same places, 27,708 findings.
- SimplifyBooleanReturns: 161 the same, 16 missing. UselessParentheses: 219 the same, 2 missing.
  IdenticalCatchBranches: 7 the same, 1 extra. All three need the types of expressions.
- The other 60 rules need types, overridden methods or the uses of a variable. The part that resolves
  names, types and calls the way PMD does is written and is now checked against PMD. PMD resolves
  classes from the JDK and from its own libraries, so the crate holds a table with their names and
  public signatures, `data/classes.bin`, 786 KB. `data/Classes.java` writes it.

## Size

A thin LTO build of rasp with the formatter is 109,086,544 bytes, the build of the main branch it
starts from 108,519,696 bytes: 566,848 bytes more.

## Next

1. The two open checkstyle rules, then the 1,040 files left.
2. The other 60 rules of PMD, then all 47,715 files.
3. Use both in `rasp lint` for the default configurations and drop the download of the two tools.
