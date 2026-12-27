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

`.java` files from 112 release source jars of open source projects on Maven Central.
`tests/corpus.txt` pins each jar by version and SHA-256. That is 79,720 different files. "Settled
output" below was compared on the first 59 jars, 55,411 files. Every file is compared byte by byte in
both styles. Release source jars are used in place of git checkouts, because the machine that runs
the comparison can reach only this repository on GitHub. The jars do not hold the lint
configuration files of the projects.

## Formatter

| Style  |  Files | Identical | Both reject | The official tool crashes | Different |
| ------ | -----: | --------: | ----------: | ------------------------: | --------: |
| Google | 79,720 |    79,657 |          61 |                         2 |         0 |
| AOSP   | 79,720 |    79,657 |          61 |                         2 |         0 |

This compares one run of each tool.

- "Both reject" are 12 files with a comment or a line break inside an import, 46 files with a
  comment between two groups of imports, and 3 files that call a method named `yield` without a
  qualifier. Both tools leave them as they are.
- The official tool dies with a `StackOverflowError` in `RemoveUnusedImports` on two files of
  lucene-analysis-common 10.1.0 with strings of thousands of parts, `HTMLStripCharFilter.java` and
  `UAX29URLEmailTokenizerImpl.java`. With a larger Java stack (`-Xss900m`) it formats them, and its
  output is then identical to that of rasp.

### Where the official tool is not stable

rasp repeats the formatting until nothing changes, so a second run never changes a file.
The official tool is not stable on 819 files in Google style and on 6,446 files in AOSP style.
On those files the output of rasp differs from one run of the official tool. Causes:

- A long string that is split gets a continuation indent that the next run corrects. In AOSP style
  this happens for almost every split string.
- A `//` comment that is wrapped after the last token of a line is aligned with the comment, and
  the next run moves it to the indent of the code.
- In three files the official tool adds one more `<p>` to a doc comment on every run and never
  settles. rasp formats these files and leaves their doc comments as they are. An example is in
  `DIVERGENCES.md`.
- Some long lines change between two layouts for ever, in most cases in AOSP style. rasp takes the one
  whose longest line is shorter, and its own output stays as it is.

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
The two known cases: a character reference in a code fence of a `///` comment, which the official tool
replaces, and a file that holds nothing but unused imports, which the official tool empties. A list
item of a `///` comment without text on its first line keeps its comment as written, because the
official tool writes an empty line behind it, which takes that part away from the declaration.
71,940 randomly changed files gave no crash, no output that a second run changes and no output that
a second run rejects.

### Switches

3,000 files of the corpus were compared with each of `--skip-sorting-imports`,
`--skip-removing-unused-imports`, `--skip-reflowing-long-strings` and `--skip-javadoc-formatting`:
0 different.

### Speed

1,994 files (23 MB on disk), 4 cores, no cache, copied fresh before each run:

| Tool                                 |   Wall |    CPU |
| ------------------------------------ | -----: | -----: |
| `rasp fmt`, thin LTO, median of 6    |  2.9 s |  9.2 s |
| google-java-format 2.0.0 jar, 2 runs | 20.3 s | 77.8 s |

rasp formats every file twice in that time, to prove that a second run changes nothing.

### Parser

The lexer and the parser give the same tokens, comments, tree and positions as the parser of
JDK 25 on 47,715 files. Input that is refused, so the file is left as it is: unicode escapes
outside strings, characters and comments, a byte order mark, invisible characters in names, and a
member of an integer such as `4 .size`, which no compiler takes and which reads as `4.` without its space.

## State in rasp

`rasp fmt` uses this crate. The download of google-java-format, its jar and the `runtime` option
are removed. `tests/java_format_parity.rs` compares rasp with the official tool in CI, with the
default options and with each of the five switches.

`rasp lint` uses the two rule sets of this crate when the project has no rules file of its own. With a
Checkstyle file, also one that `pom.xml` or a Gradle file names, a PMD ruleset or `[lint.java] config`,
rasp reads that file. When it has every rule
and every property of the file, it reports the findings itself. Otherwise the official tool runs with
the file for all files, and a note names what rasp does not have. Only such a
project needs Java and the download. The Google style takes the project's
`checkstyle-suppressions.xml` and `checkstyle-xpath-suppressions.xml` into account, as the official
tool does. `tests/java_lint_parity.rs` compares both paths in CI.

## Lint: checkstyle

The rules of `google_checks.xml` are written from the public description of the rules and from the
output of the official 14.5.0 binary. No checkstyle source, test or message text is used.
`ORIGIN.md` names the documentation of every module and has the audit against the Checkstyle source.
The comparison is the set of file, line, column and rule. The official tool prints more lines than there
are places, because it reports some places twice for one rule, such as a `<p>` with two faults.
rasp mostly prints one line for such a place.

|  Files | Rules that occur | Places, the same | Missing | Extra |
| -----: | ---------------: | ---------------: | ------: | ----: |
| 79,720 |               83 |        9,004,467 |       0 |     0 |

`@SuppressWarnings` and `CHECKSTYLE.OFF` comments are included. The largest rules: Indentation
4,978,458, FileTabCharacter 1,499,897, LineLength 584,673, MissingJavadocMethod 198,309, ParenPad
188,381.

`tests/checkstyle` holds 36 synthetic files with the findings of the official binary, and the other
`tests/checkstyle_*.rs` files hold small cases for each group of rules. `tests/token_columns.txt`,
`tests/comment_columns.txt`, `tests/operator_columns.txt` and `tests/generic_columns.txt` hold 2,250
layouts with every column the official binary accepts for a wrapped token or a comment.

Corpus files were also changed at random places and compared:

| Change                        | Files | Places, the same | Missing | Extra |
| ----------------------------- | ----: | ---------------: | ------: | ----: |
| Line breaks, all 83 rules     | 3,418 |          315,810 |       0 |     0 |
| Comments, CommentsIndentation | 5,600 |           60,691 |       0 |     1 |

### Known differences

None of these is in the corpus. They come from files written to break the rules.

The official tool is wrong:

- It also reads `@SuppressWarnings` on the use of a type, such as `new @SuppressWarnings("all") A()`,
  and then drops every finding up to the end of the file. The language does not allow the annotation
  there, so rasp ignores it.
- It stops with an exception on a doc comment with `{@snippet}` or `<!---->`. rasp carries on.

rasp is not exact yet:

- Indentation, on a few layouts that no formatter writes, such as an annotation with its qualified name
  on three lines, a parenthesis of a record pattern on its own line, or an annotation argument on the
  line where the declaration goes on, such as `1) int f()`.
- CommentsIndentation, on a comment between two `->` rules that starts in the column of the whole
  `switch`, when misplaced comments also follow that `switch`. The official tool then sometimes
  accepts the first comment.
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

The styles that come with Checkstyle, on 500 files:

| File                                                        | The same | Missing | Extra |
| ----------------------------------------------------------- | -------: | ------: | ----: |
| `sun_checks.xml` of 14.5.0                                  |   51,538 |       0 |     0 |
| copy of `google_checks.xml` of 14.5.0                       |   58,686 |       0 |     0 |
| copy of `google_checks.xml` of 13.4.0                       |   57,905 |       0 |     0 |
| copy of `google_checks.xml` of 12.1.0                       |   57,728 |       0 |     0 |
| copy of `google_checks.xml` of 10.20.1                      |   57,427 |       0 |     0 |
| copies of 10.17.0, 10.12.7 and 10.3.4, each                 |   56,552 |       0 |     0 |
| copies of 9.3 and 8.45, each                                |   56,547 |       0 |     0 |
| built-in Google style with two suppression files, 300 files |   23,437 |       0 |     0 |

Checkstyle 14.5.0 refuses the Google copies of 8.29 and 8.12 and the Sun copies of older versions. It
stops at a rule, a property or a token that it no longer has, at a rule in the wrong
place, at a missing file and at a `${name}` that nothing sets. rasp takes these out of its copy of the
file, names each in a `checkstyle/config` warning and runs the rest without Java. The official tool ran
with the same adapted copy. Four more published PMD rulesets are for PMD 5, and PMD 7.30.0 cannot load
them.

A file goes to the official tool, with a note, when it has something that is not in rasp:

- custom Checkstyle modules, PMD rule classes of the project, and PMD's XPath rules
- Checkstyle modules that rasp does not have: UnusedPrivateField and about 40 newer ones, such as the
  OpenJDK style modules. None of the 25 published files uses one
- VariableDeclarationUsageDistance `validateBetweenScopes`, JavadocRegexp `ignoreMarkup`, an
  ImportControl file with `module`, InnerAssignment `tokens`, and filters by message text
- PMD ConfusingMethodName, OneDeclarationPerLine `strictMode`, UseUtilityClass `ignoredAnnotations`, and a
  `violationSuppressXPath` outside of the common forms: `//X[..]`, `ancestor::X[..]`,
  `ancestor-or-self::X[..]` on classes, methods and constructors, compared by name, `@Arity` or `public`
- Checkstyle path queries outside the grammar that rasp reads, and suppressions by the `id` of a module
  of the built-in Google style
- a file where rasp cannot tell if a path query covers a finding; this is known only after the run, and
  the official tool then runs for all files
- a Checkstyle file without a published document type, which the official tool refuses too
- `violateExecutionOnNonTightHtml`, SummaryJavadoc with another `period`
- regular expressions with syntax that only Java has, and values that are out of range
- PMD properties that made a difference in a probe: UseExplicitTypes `allowLongTypeNames`,
  VariableDeclarationUsageDistance `maxDistance` 0

### Known differences

None of these is in a real file of the comparison. They come from generated and changed code.

- A `message` with a `{0}` in a Checkstyle file or a PMD ruleset, and a `message` for a Checkstyle module
  that has a text for more than one fault: rasp prints its own text. Line, column and rule are the same.
- Only `.java` files are checked. OrderedProperties, UniqueProperties and Translation, and modules whose
  `fileExtensions` leave `java` out, find nothing, where the Maven plugin also checks `.properties` files.
- PMD LawOfDemeter, UnnecessaryImport and other rules that ask for types, in Java code that uses the
  libraries of PMD's own `lib` folder other than Groovy, such as picocli or the Kotlin standard library:
  PMD knows their types and rasp does not. 4 more findings in 36,652.
- An assignment to something that is no variable, such as `f() = 3;` or `this = null;`: the official PMD
  names the file as one it cannot read. rasp checks it, and the compiler refuses it.
- Checkstyle LeftCurlyEol before the `{` of a method with brackets after its parameters, as in
  `int[] a()[] {`, and Indentation of explicit type arguments such as `a.<A>b()` on a line of their own.
- Checkstyle FallThrough with a `reliefPattern` that matches the name of a syntax node such as `EXPR`
  goes to the official tool, which compares it with these names.
- Checkstyle ArrayTypeStyle with `javaStyle` off and `new int[] {a}.length`, NPathComplexity with `max` 0,
  and Indentation of a field on the line where a nested class ends.
- Checkstyle CustomImportOrder with `SAME_PACKAGE(n)`, in a file without a package: the official tool
  uses the package of the file it read before. The same file gives "should be separated from previous
  import group" when it is first and "is in the wrong order" after a file of the package `a.b`. rasp
  takes the file as one without a package.
- Checkstyle CommentsIndentation: 7 of 9,230 findings differ in 1,000 files with comments put in at
  random places.
- Checkstyle Javadoc modules: 43 of about 165,000 findings differ in broken Javadoc such as `**<p>`.
  UnusedImports differs for broken references such as `{@link X<>}`.
- Checkstyle names another line for the syntax error of a doc comment when a `*` or a `"` is glued to a
  type argument, as in `{@link A<B>*}`, and reads `java.base/` and `Foo#bar(])` in a link differently.
- Checkstyle JavadocTagContinuationIndentation: a table cell that the end of the table closes, as in
  `<tr><td>a</table>`, on a line without a blank after the `*`.
- Checkstyle UnusedImports names another column when a comment stands inside the name of the import.
- Checkstyle JavadocMethod `validateThrows`, with a comment or an annotation inside `throw new X()` or
  inside a name of the `throws` clause.
- Checkstyle Indentation and CommentsIndentation, where a block comment of several lines stands right
  before `{`, `(` or `)`, or before the `package` of the file.
- Checkstyle Indentation: an annotation whose qualified name is split over two or more lines, and a
  statement that starts with `(` and goes on too far left on the next line.
- Checkstyle AnnotationOnSameLine and the class coupling modules, for an annotation inside a qualified
  type in a cast, `new` or `throws`, such as `(p.@X B) o`.
- PMD reports CallSuperFirst, CallSuperLast and ExceptionAsFlowControl twice at one place in rare
  cases. rasp reports them once.
- PMD CloseResource with `closeNotInFinally` keeps names from the file it read before. rasp does not.
- PMD MissingStaticMethodInNonInstantiatableClass reports nothing when its property `annotations` holds
  no name or one name. rasp reports the class.
- PMD translates an escape such as `\u00A0` in a comment before the regular expressions of its comment
  rules and the `NOPMD` marker are looked for. rasp reads the comment as it is written.

`tests/projects` holds rules files with small Java files and the findings of the official tools.

## Whole projects

`tests/projects.txt` pins 223 source archives of public projects by address and SHA-256, 144 from
archive.apache.org and 77 from gitlab.com, with the Checkstyle and PMD files that each project
carries. Measured 2026-12-22 on 4 cores.

Lint, with the files of the projects: each of the 164 rules files, on up to 150 files of its project,
evenly picked. The official tools are run by rasp 0.1.6 or by a build of this branch that always takes the
official path, both with the adapted copy of the file.

| Outcome                                                               | Rules files |
| --------------------------------------------------------------------- | ----------: |
| rasp has every rule and reports the same places, rules and severities |         132 |
| rasp runs the official tool and says why, or neither can read it      |          28 |
| rasp has every rule and the result differs                            |           4 |

The 136 that ran without Java share 85,543 findings. They took 39.1 s together, the official tools
2,081.7 s. The four that differ:

- hudi and ignite name a suppression file that is optional and stands next to the `checkstyle.xml`.
  rasp uses it, the official tool started in the project does not find it.
- turbine has a rule in the wrong place twice. rasp keeps both.
- wss4j: rasp 0.1.6 could not read its PMD ruleset. On the whole project PMD 7.30.0 itself gives the
  same 4,492 findings as rasp.

Lint, with the rules that rasp uses when nothing is set, which includes a rules file that rasp finds by
itself: 117 projects, up to 40 files each, once for Checkstyle and once for PMD. Of 233 runs 220 are
equal, 5 run the official tool and 8 differ, with 370,959 findings the same. 33.7 s against 3,635.3 s.
The eight that differ:

- arrow, camel, drill and ddp-lab hold templates or broken files. PMD reports a processing error as a
  finding, rasp names the file as not linted.
- commons-imaging and commons-text: one finding each that PMD gives on JDK 25 and not on JDK 21, which
  ran here.
- jacoco-log: the `NodeList` of Groovy, see "Types".
- alelec: one file of a decompiler, with a `$` in the name of the class.

Formatter: 114 projects, up to 1,000 files each in Google style and every fourth of them in AOSP style.

| Outcome of 73,705 comparisons                                         |  Files |
| --------------------------------------------------------------------- | -----: |
| the same bytes, and a second run changes nothing                      | 72,108 |
| the same after one run; the official tool is not stable, rasp settles |  1,410 |
| both refuse the file                                                  |    184 |
| the official tool then refuses its own output, rasp does not          |      3 |
| different                                                             |      0 |

### Speed on whole projects

Every Java file of three projects, all rules files left out, 4 cores, no result cache, in seconds.
google-java-format is the native program of its release, PMD runs with `-t 4`. The lint times of rasp
are those of a thin LTO build, the format times those of a build without LTO at `opt-level = 2`.

| Work                                | hadoop, 12,470 files | flink, 13,983 files | camel, 22,600 files |
| ----------------------------------- | -------------------: | ------------------: | ------------------: |
| Checkstyle, `/google_checks.xml`    |                260.9 |               172.9 |               184.4 |
| rasp, the same rules                |                  3.9 |                 5.9 |                11.1 |
| PMD, `rulesets/java/quickstart.xml` |                 71.0 |                58.6 |                54.4 |
| rasp, the same rules                |                  4.7 |                 4.3 |                 6.0 |
| google-java-format `-n`             |                112.8 |                93.5 |               107.5 |
| `rasp fmt --check`                  |                 11.5 |                11.2 |                12.3 |

Checkstyle stops at the first file that it cannot parse, in flink and in camel, so it did not check all
of their files in that time. On hadoop after `rasp fmt` google-java-format needs 103.1 s and rasp 3.5 s.
So whole projects are 9 to 66 times faster to lint and 8 to 10 times faster to format, 29 times when
nothing has to change. The aim of 100 times is not reached there.

### Size

The Java tools add 5,155,584 bytes to the release binary: 95,862,808 against 90,707,224 for main at
51b97d54, both built with `CARGO_PROFILE_RELEASE_LTO=thin cargo build --release --locked --bin rasp`.
Of this, 800 KB are the class table and the rest is code. `opt-level = "s"` for this crate would save
827 KB and make linting 12 to 16% slower. A stronger packing of the whole table (xz) would save 270 KB.
Neither halves it, and neither is used.

## Lint: PMD

The rules of `rulesets/java/quickstart.xml` are ported from the sources of PMD 7.30.0 (licence notice
in `src/lint/pmd/mod.rs`, text in `LICENSE-pmd`). All 122 rules are in use. The comparison is the set of
file, begin and end position and rule; priority and message text were compared as well.

|  Files | Rules that occur | Findings, the same | Missing | Extra |
| -----: | ---------------: | -----------------: | ------: | ----: |
| 79,663 |              114 |            435,559 |       0 |     0 |

The largest rules: UnnecessaryFullyQualifiedName 77,363, ControlStatementBraces 60,130,
TypeParameterNamingConventions 28,800, UnnecessaryModifier 24,176. The 8 rules that never occur have
cases in `tests/pmd`, 75 files with the findings of the official tool. PMD prints 326 findings twice;
rasp prints each of them once.

### Files where PMD itself fails

PMD stops with an error on 57 files of the corpus. They compile, so rasp checks them like any other
file. They are not in the table above. Examples:

- `AsyncLoggerConfig.java` of log4j-core ends PMD with a `StackOverflowError`, also with a Java stack of
  900 MB, and the files after it get no findings. The two generated files of lucene-analysis-common
  that stop google-java-format do the same with the default stack. With 900 MB PMD finishes them, and
  its findings are those of rasp.
- 6 files, such as `BoundedBuffer.java` of caffeine, with the exception
  `IllegalStateException: Disambiguation pass should resolve everything except qualified ctor calls`.
- `org/apache/kafka/streams/processor/api/Processor.java`: PMD takes the class `Record` of the same
  package for `java.lang.Record` and says `Cannot parameterize java/lang/Record with [KIn, VIn]`.
- `org/apache/cassandra/db/ColumnFamilyStore.java`: a mismatched number of type arguments.

### Types

Many rules need types, overridden methods or the uses of a variable, so the crate resolves names, types
and calls the way PMD does. PMD reads classes from the JDK and from its own libraries. The crate holds a
table with their names and public signatures, `data/classes.bin`, 800 KB, written by `data/Classes.java`.

The table is that of JDK 25. PMD on an older JDK does not know that `Inflater` can be closed or that
`CharSequence` has `getChars`, so it reports a little less there. The classes of Groovy, which PMD
carries with it, are not in the table: LooseCoupling misses `groovy.util.NodeList`.

Known limits, none of them in the corpus: type annotations are left out of type names in messages, module
imports are not followed, PMD does not resolve a return type like `<E> @A java.util.List<E>` and rasp
does, and a file has a budget of 200,000 steps for type inference (the most a corpus
file used was about 51,000). Past the budget a call counts as unresolved.

### Safety

125,600 checks of real files with random edits, with overflow checks on: no panic. A file that does not
parse is named in a warning and the others are still checked.

## Speed of the lint rules

The default rules on 1,991 files, same machine, thin LTO, no cache. rasp is the median of 3 runs, the
official tools ran once:

| Rules                             | rasp, wall | rasp, CPU | Official, wall | Official, CPU |
| --------------------------------- | ---------: | --------: | -------------: | ------------: |
| Google style of Checkstyle 14.5.0 |      1.3 s |     2.2 s |        538.2 s |       577.1 s |
| Quickstart rules of PMD 7.30.0    |      0.9 s |     2.8 s |        111.2 s |       180.2 s |

Rules files of projects, about 500 files each, same machine and build. rasp is the best of 5 runs, the
official Checkstyle the best of 3:

| File                                 |   rasp | Official |
| ------------------------------------ | -----: | -------: |
| airbase `checkstyle.xml`             | 0.39 s |    9.0 s |
| pulsar `checkstyle.xml`              | 0.21 s |    9.2 s |
| storm `checkstyle.xml`               | 0.28 s |    9.2 s |
| wildfly `checkstyle.xml`             | 0.16 s |    8.0 s |
| `sun_checks.xml` of 10.20.1, adapted | 0.37 s |   10.2 s |

## Size

Thin LTO builds of rasp: 98,046,744 bytes for the main branch at f25f69a3, 103,114,200 bytes with this
crate, its two default rule sets and the rules files of projects. That is 5,067,456 bytes more.

## Next

1. The remaining layouts under "rasp is not exact yet".
2. The newer Checkstyle modules that no published rules file of the comparison uses, and PMD's XPath rules.
