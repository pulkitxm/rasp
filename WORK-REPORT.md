NOT SAFE as delivered, SAFE TO MERGE with the repairs of this branch, once the open checks named below are done. Work in progress.

# Review of land-72: Java and Kotlin formatted and linted by rasp itself (tag RV72)

Base: `land-72` does not exist yet, so everything here stands on `wip-land-72` 1b0196d0e, which holds main 9266c924f.

Why the batch is not safe as delivered: `rasp fmt` left whole Java files unformatted that google-java-format formats, a slow
pattern in a PMD rule set hid the findings of later files without a word, a suppression file that was not UTF-8 counted as a missing
one, a config that names `[fmt.java] runtime`, which 0.1.6 documents, stopped nearly every command, and a Python file with the name of an
option made `rasp doctor` write a report over another file, also outside of the project.

## Repairs, one commit each

### Files left out, or called clean, without being checked

| Fault | Fix |
| --- | --- |
| Java: one comment that a slow PMD pattern gave up on hid the findings of the files after it on the same thread | The mark is cleared before each file, and the file is named |
| Java: an `optional` suppression file that cannot be read, or is not UTF-8, counted as a missing file | Only a file that is not there counts as nothing |
| A shell or PHP file whose name is not UTF-8 was skipped and the run ended with 0 | It counts as not checked, exit code 2 |
| `rasp lint --staged` and `--changed` in a subfolder left changed files out and ended with 0 (older than the batch) | They see the whole repository |
| `rasp hooks migrate` took the value of an option for a file name, so the new hook checked nothing (older) | The options stay as they are, and so does the folder of `cd sub && …` |
| `rasp watch` kept a finding after the file that a Checkstyle, PMD or Gradle config names had changed | Those files are followed |
| Java: a build file that is not UTF-8 was not read | It is read |
| Java: the libraries of PMD were not found when `RASP_PMD` names its own program (older) | They are found |

### Files that rasp refused and the official tool formats

| Fault | Fix |
| --- | --- |
| Java: a `///` comment with `<BR>`, with two open fences, with an open fence above the first class, or that wraps before a `>` (JabRef) | They are formatted, and the message names the place of a comment that cannot be kept |
| Kotlin: a file with `if (a) else { … }` (WordPress for Android) | It is formatted |
| Kotlin: one function without a type switched `function-expression-body` off for the whole file, and `rasp lint` still called its findings correctable (mosaic) | Only that function keeps its body |
| Kotlin: a blank line between imports stayed when a license stands directly above them | It goes |
| `[fmt.java] runtime`, documented in 0.1.6, was an unknown field and stopped every command | It is read and has no effect, which a note says |

### Other results than the official tool

| Fault | Fix |
| --- | --- |
| Checkstyle: the text of a `<message>` was shown for every fault of its module | Only for the fault whose key it has |
| Checkstyle: `allowedDistance` 0 was read as 1 | 0 is 0 |
| Checkstyle: a variable named `sealed` was taken for the keyword (Besu) | It is a name |
| Checkstyle: `import java.util.Map.*` counted as an import of `Map` in IllegalType (jgrapht) | It does not |
| Checkstyle: one `@throws` described two exceptions of the same last name | One describes one |
| Checkstyle: GenericWhitespace missed the space before an annotated array, `Argument<?> @Nullable []` (micronaut-core) | It is found |
| Checkstyle: `basicOffset` 0 lost findings of Indentation | Checkstyle itself does it |
| Checkstyle: a repetition with reversed bounds, a number that Java cannot hold | Refused, as Checkstyle does |
| PMD: a line comment was read without its line end, the message of a whole category replaced every message, the last of two values of a property won, a value in another case and a priority with blanks were accepted | As PMD does |
| Spotless steps of other formatters, and `prettier-plugin-java` without a build file, were formatted by rasp | The files stay as they are and a note says why |
| Endless loops in each other took a time that doubled with each | One walk gives both answers |

### Files and terminals that a project must not reach

| Fault | Fix |
| --- | --- |
| `rasp doctor` and `{staged_files}` in a hook gave a file named like an option to ruff as an option (older) | Names are only names |
| Control characters of a project still reached the terminal in notes, failures and skipped files. Main 6d9502287 repaired the rest, and its way of showing them is used here too | They are shown as text, in JSON and SARIF nothing changes |
| `rasp fmt` said "failed biome.json" without a reason when a Biome config extended itself (older) | The reason is shown |
| Python on standard input had no limit for nesting and ended in a stack overflow (older) | Refused with a message, exit code 2 |
| `rasp lint --diff` named no place for a syntax error in Python (older) | It names line and column |

### Documents

The origins of rasp-kotlin are named in THIRD-PARTY.md, the Apache text names no stranger, and the places where rasp differs from the four
tools that this review found are in the `PARITY.md` of each crate, in DIVERGENCES.md and on the page about languages.

## What was read

- Every changed line of `src/tools`, `src`, the crates of rasp, `docs`, `site`, `scripts`, `.github` and `tests` against main, in six parts, and each finding was
  tried on the built program before it counted.
- Not read line by line, because they are data: `tests/fixtures/kotlin`, the `.java` and `.txt` files under `crates/rasp-java/tests`, `javadoc/markdown/entities.txt`,
  the middle of `javadoc/unicode_tables.rs`, the class table `classes.bin`, `crates/rasp-java/examples`. All of them are compared with the official tools by the tests.
- Parts of the vendored parsers that are equal to the published crates were compared by a diff with those crates, not read.
- The base moved from e1e7844ef to 1b0196d0e while this review ran. Each merge in between was read as the difference between what git makes of it and what was
  committed, so every line that a person decided was seen. One thing was wrong: a Biome config that extends itself was called failed without a reason (repaired here).

## Decisions

- Checkstyle modules for `.properties` files stay silent, and the documents say so. A note for each would meet nearly every user of `sun_checks.xml`.
- PMD differences that come from its own library folder (picocli, jline, Groovy, JNA and Kotlin are in it, so PMD knows types that the project never gave it) are
  named in the document and not copied.
- A comment directly above the first import still keeps the order of the imports as it is, since nobody can know whether it belongs to that import.
- Escape sequences in the output formats for programs (`github`, list-different) stay as they are.
- Seen, older than the batch, left alone: `rasp lint --no-cache` turns off the cache of ruff only, `RASP_NO_CACHE=1` turns off all of them; `# prettier-ignore` before
  the first entry of a YAML list covers one entry, where Prettier covers the list (now documented).

## Comparison with google-java-format, ktlint, Checkstyle and PMD

82 public projects that neither report names were formatted and checked by rasp as it was delivered and by the official tools: google-java-format with its default style,
ktlint with the `.editorconfig` files of the project, Checkstyle with `google_checks.xml`, PMD with `rulesets/java/quickstart.xml`. In each project `rasp fmt`, `rasp fmt --check`,
`rasp lint` and `rasp check` also ran once as a user would run them, with the settings of the project. Each group of differences was then read, and everything
that was a fault of rasp is in the tables above.

| Tool | Projects | Compared | Different | Why |
| --- | --- | --- | --- | --- |
| google-java-format | 56 | 21,425 files | 192 | The official tool reaches the text of rasp at its second run |
| ktlint, format | 55 | 10,768 files | 831 | Numbers 4, 14, 20, 21, 25 and 31 to 33 in `crates/rasp-kotlin/PARITY.md`, and builds whose Spotless or ktfmt settings rasp follows |
| ktlint, lint | 55 | 151,585 findings | 484 only rasp, 5,443 only ktlint | Mostly builds that Spotless configures (Balloon, sandwich, landscapist), where rasp follows settings that ktlint alone does not see |
| Checkstyle | 56 | 1,670,440 findings | 66,788 only rasp, 9 only Checkstyle | Checkstyle stops at one file of slf4j and of JCTools that it cannot parse; GenericWhitespace (repaired); a samples folder that rasp leaves out |
| PMD | 56 | 46,296 findings | 31 only rasp, 9 only PMD | Errors inside PMD on single files, and the libraries in its own folder |

Beside that, one part at a time: 9,204 Java files of 101 projects in Google and AOSP style, 1,974 files with `///` comments, 556 Checkstyle modules on 1,500 files
(about 3.8 million findings), PMD on 1,400 files (277,144 findings the same, 3 missing, 8 more), 43 Kotlin projects in full and 91 formatted twice, where the second run changed nothing.
More than 40,000 files that were damaged on purpose never made rasp crash.

## How each repair was proven

Every new integration test was run against the program as delivered, and every new test of a crate against the sources as delivered: each one fails there. Two
tests for Kotlin only got a new sample, because the old one is formatted now. Unit tests of functions that did not exist before (`java_inputs`, `depends`, the map of
tools in `migrate`, `a_changed_comment_is_named_by_its_place`) could not be run against the old sources.

## The suite

| Run | Result |
| --- | --- |
| Whole workspace with the parity tools, `CI=true GITHUB_ACTIONS=true` | 10,259 of 10,259 passed, 19 skipped by the profile |
| The same without both variables | 10,259 of 10,259 passed |
| 122 test programs that take a permission away, as a user that is not root (`hostile_project`, `honest_files`, `honest_options`, `honest_owner` and `honest_acl` among them) | About 4,200 tests passed. Three cannot pass there: two start the cargo of root, whose path is built into the test, and one mounts a disk. Eight more needed a file with certificates that this user can read, and passed with it |
