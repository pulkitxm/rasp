# Java parity

Date: 2026-12-22

| Part                     | State                                                     |
| ------------------------ | --------------------------------------------------------- |
| google-java-format       | done, used by `rasp fmt`, the download of the jar is gone |
| checkstyle default rules | done, used by `rasp lint`, no Java and no download needed |
| PMD quickstart rules     | done, used by `rasp lint`, no Java and no download needed |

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
default options and with each of the five switches.

`rasp lint` uses the two rule sets of this crate when the project has no rules file of its own. With a
`checkstyle.xml`, a PMD ruleset or `[lint.java] config`, rasp reads that file. When it has every rule
and every property of the file, it reports the findings itself. Otherwise the official tool runs with
the file for all files, and a note names what rasp does not have. Only such a project needs Java and
the download. `tests/java_lint_parity.rs` compares both paths in CI.

## Lint: checkstyle

The rules of `google_checks.xml` are written from the public description of the rules and from the
output of the official 14.5.0 binary. No checkstyle source, test or message text is used.
The comparison is the set of file, line, column and rule. The official tool prints more lines than there
are places, because it reports some places twice for one rule, such as a `<p>` with two faults.
rasp mostly prints one line for such a place.

|  Files | Rules that occur | Places, the same | Missing | Extra |
| -----: | ---------------: | ---------------: | ------: | ----: |
| 55,411 |               83 |        6,241,703 |       0 |     0 |

`@SuppressWarnings` and `CHECKSTYLE.OFF` comments are included. The largest rules: Indentation
3,324,712, FileTabCharacter 1,004,211, LineLength 372,574, ParenPad 187,027, LeftCurlyEol 170,510.

`tests/checkstyle` holds 36 synthetic files with the findings of the official binary, and the other
`tests/checkstyle_*.rs` files hold small cases for each group of rules. `tests/token_columns.txt`,
`tests/comment_columns.txt`, `tests/operator_columns.txt` and `tests/generic_columns.txt` hold 2,180
layouts with every column the official binary accepts for a wrapped token or a comment.

### Known differences

None of these is in the corpus. They come from files written to break the rules.

The official tool is wrong:

- It also reads `@SuppressWarnings` on the use of a type, such as `new @SuppressWarnings("all") A()`,
  and then drops every finding up to the end of the file. The language does not allow the annotation
  there, so rasp ignores it.
- It stops with an exception on a doc comment with `{@snippet}` or `<!---->`. rasp carries on.

rasp is not exact yet:

- Indentation, on a few layouts that no formatter writes, such as an annotation with its qualified name
  on three lines, or the parentheses of a record pattern on their own line in a switch expression.
- EmptyLineSeparator after a block comment between two members on one line, GenericWhitespace at
  `a.<A>super()`, and the line that is named for some broken doc comments.

## Lint: rules files of projects

Measured 2026-12-22 on 9,236 files of the corpus, every sixth one.

| Tool       | Rules with their properties              |  The same | Missing | Extra |
| ---------- | ---------------------------------------- | --------: | ------: | ----: |
| Checkstyle | all 335 configured modules of real files | 4,813,798 |      10 |     0 |
| PMD        | 217 rules, 13 of them deprecated         |   502,309 |       0 |     0 |

The 335 modules are the distinct ones, with their properties, of 25 `checkstyle.xml` files that public
projects publish on Maven Central, plus every module with its defaults. The 10 places are all
JavadocPackage, which reports at the first file of a folder: the official run was split in parts, so
some folders had two first files.

Files used whole, as a project has them:

| Files                               | The same | Missing | Extra |
| ----------------------------------- | -------: | ------: | ----: |
| 23 `checkstyle.xml`, each 500 files |  444,615 |       0 |     0 |
| 3 PMD rulesets, each 1,000 files    |   14,529 |       0 |     0 |

Properties that 14.5.0 no longer knows were taken out of the Checkstyle files first, because the
official tool stops at them. Four more published PMD rulesets are for PMD 5, and PMD 7.30.0 cannot load
them.

A file goes to the official tool, with a note, when it has something that is not in rasp:

- a Checkstyle module or property that 14.5.0 does not have; rasp takes it out, runs the official tool
  with the rest and names it in a finding
- custom Checkstyle modules, PMD rule classes of the project, and XPath rules or XPath suppressions
- a Checkstyle file without a published document type, which the official tool refuses too
- JavadocMethod `validateThrows`, `violateExecutionOnNonTightHtml`, SummaryJavadoc with another `period`
- regular expressions with syntax that only Java has, and values that are out of range
- PMD properties that made a difference in a probe: UseExplicitTypes `allowLongTypeNames`,
  VariableDeclarationUsageDistance `maxDistance` 0

### Known differences

None of these is in a real file of the comparison. They come from generated and changed code.

- Checkstyle CustomImportOrder with `SAME_PACKAGE(n)`, in a file without a package: the official tool
  uses the package of the file it read before. The same file gives "should be separated from previous
  import group" when it is first and "is in the wrong order" after a file of the package `a.b`. rasp
  takes the file as one without a package.
- Checkstyle CommentsIndentation: 7 of 9,230 findings differ in 1,000 files with comments put in at
  random places.
- Checkstyle Javadoc modules: 43 of about 165,000 findings differ in broken Javadoc such as `**<p>`.
  UnusedImports differs for broken references such as `{@link X<>}`.
- Checkstyle Indentation: an annotation whose qualified name is split over two or more lines, and a
  statement that starts with `(` and goes on too far left on the next line.
- PMD reports CallSuperFirst, CallSuperLast and ExceptionAsFlowControl twice at one place in rare
  cases. rasp reports them once.
- PMD CloseResource with `closeNotInFinally` keeps names from the file it read before. rasp does not.

`tests/projects` holds rules files with small Java files and the findings of the official tools.

## Lint: PMD

The rules of `rulesets/java/quickstart.xml` are ported from the sources of PMD 7.30.0 (licence notice
in `src/lint/pmd/mod.rs`, text in `LICENSE-pmd`). All 122 rules are in use. The comparison is the set of
file, begin and end position and rule; priority and message text were compared as well.

|  Files | Rules that occur | Findings, the same | Missing | Extra |
| -----: | ---------------: | -----------------: | ------: | ----: |
| 55,182 |              114 |            262,053 |       0 |     0 |

The largest rules: UnnecessaryFullyQualifiedName 40,371, ControlStatementBraces 38,519,
TypeParameterNamingConventions 25,919, UnnecessaryModifier 19,692. The 8 rules that never occur have
cases in `tests/pmd`, 75 files with the findings of the official tool. PMD prints 124 findings twice;
rasp prints each of them once.

### Files where PMD itself fails

PMD stops with an error on 29 files of the corpus and reports nothing for them. They compile, so rasp
checks them like any other file, and they are not in the table above. 200 more files are not
compared, because one of them ends PMD with a `StackOverflowError`. Examples:

- 6 files, such as `BoundedBuffer.java` of caffeine, with the exception
  `IllegalStateException: Disambiguation pass should resolve everything except qualified ctor calls`.
- `org/apache/kafka/streams/processor/api/Processor.java`: PMD takes the class `Record` of the same
  package for `java.lang.Record` and says `Cannot parameterize java/lang/Record with [KIn, VIn]`.
- `org/apache/cassandra/db/ColumnFamilyStore.java`: a mismatched number of type arguments.

### Types

Many rules need types, overridden methods or the uses of a variable, so the crate resolves names, types
and calls the way PMD does. PMD reads classes from the JDK and from its own libraries. The crate holds a
table with their names and public signatures, `data/classes.bin`, 800 KB, written by `data/Classes.java`.

Known limits, none of them in the corpus: type annotations are left out of type names in messages, module
imports are not followed, PMD does not resolve a return type like `<E> @A java.util.List<E>` and rasp
does, and a file has a budget of 200,000 steps for type inference (the most a corpus
file used was about 51,000). Past the budget a call counts as unresolved.

### Safety

125,600 checks of real files with random edits, with overflow checks on: no panic. A file that does not
parse is named in a warning and the others are still checked.

## Size

A thin LTO build of rasp with the formatter is 109,086,544 bytes, the build of the main branch it
starts from 108,519,696 bytes: 566,848 bytes more.

## Next

1. The remaining layouts under "rasp is not exact yet".
2. More Checkstyle modules for the rules files of projects: ModifiedControlVariable, RequireThis,
   MissingCtor, ImportControl and others that older files use.
