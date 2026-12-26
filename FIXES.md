# Kotlin on public projects (tag RK)

Branch `kotlin-wide`, from `land-58-next` (1332cd030). 76 public projects with
158,339 Kotlin files went through `rasp fmt` and `rasp lint`, and through ktlint
2.0.0 (the released jar) with the project's own `.editorconfig`.

## In short

- Lint: no difference to ktlint 2.0.0 in any project (2.8 million findings compared).
- Format: with the safety checks off, the same bytes as ktlint for 43,283 files, except 29 in
  korge and okio that are known differences (see below).
- A second `rasp fmt` changed no Kotlin file in any of the 76 projects.
- Ten faults were found and fixed, each in its own commit with a test.
- The slow file (ColumnType.kt of Exposed) was slow because rasp formatted
  it about 50 times to find the one rule that would change its meaning. It is fixed, and four other rules that were not linear are linear now.

## Results

"Compared": files that went through both ktlint 2.0.0 and rasp (all of them, or the 40 largest and 1,200 others of
a large project). "Findings": lines of ktlint for them. "Lint" and "Format": files where rasp's engine gives another
result, with the safety checks off. "Refused": files that both refuse, because they are not valid Kotlin (test data, templates).
"Changed" and "Second run": Kotlin files that `rasp fmt` changed in the whole project, and that a second run changed again.

| Project | Commit | Kotlin files | Compared | Findings | Lint | Format | Refused | Changed | Second run |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| adrielcafe/voyager | 74d2e45768 | 224 | 224 | 181 | 0 | 0 | 0 | 45 | 0 |
| ajalt/clikt | 2abee8970c | 146 | 146 | 2927 | 0 | 0 | 0 | 122 | 0 |
| android/architecture-samples | ee66e1526b | 61 | 61 | 712 | 0 | 0 | 0 | 53 | 0 |
| android/compose-samples | 924e1b5587 | 388 | 388 | 142 | 0 | 0 | 0 | 68 | 0 |
| android/nowinandroid | 2982e63cb6 | 350 | 350 | 1085 | 0 | 0 | 0 | 12 | 0 |
| apollographql/apollo-kotlin | ce7030fd38 | 1156 | 1156 | 726632 | 0 | 0 | 0 | 1119 | 0 |
| arkivanov/Decompose | 83babf42ef | 490 | 490 | 4199 | 0 | 0 | 0 | 419 | 0 |
| arrow-kt/arrow | cf5933928b | 821 | 821 | 15544 | 0 | 0 | 0 | 549 | 0 |
| aws/aws-sdk-kotlin | c6d87cf2b3 | 773 | 773 | 1 | 0 | 0 | 0 | 0 | 0 |
| bitwarden/android | 5065b15ffa | 2710 | 1221 | 28530 | 0 | 0 | 0 | 2129 | 0 |
| cashapp/molecule | 308f660c4f | 44 | 44 | 262 | 0 | 0 | 0 | 0 | 0 |
| cashapp/paparazzi | adcf624ea8 | 302 | 302 | 4 | 0 | 0 | 0 | 4 | 0 |
| cashapp/redwood | 5c49a0bcc2 | 592 | 592 | 7504 | 0 | 0 | 0 | 49 | 0 |
| cashapp/turbine | 8771a1b456 | 18 | 18 | 439 | 0 | 0 | 0 | 0 | 0 |
| cbeust/klaxon | 1173bdc568 | 104 | 104 | 3611 | 0 | 0 | 0 | 100 | 0 |
| coil-kt/coil | 2c01c73299 | 508 | 508 | 5508 | 0 | 0 | 0 | 2 | 0 |
| corda/corda | d9b24bf808 | 1811 | 1217 | 86399 | 0 | 0 | 0 | 1773 | 0 |
| detekt/detekt | d8ea649f09 | 1169 | 1169 | 217109 | 0 | 0 | 0 | 1033 | 0 |
| DroidKaigi/conference-app-2024 | 57c38a76be | 418 | 418 | 2476 | 0 | 0 | 0 | 290 | 0 |
| duckduckgo/Android | a6bc491bc0 | 7215 | 1228 | 101423 | 0 | - | 0 | 6262 | 0 |
| element-hq/element-x-android | 1ebe724588 | 4788 | 1232 | 11 | 0 | 0 | 3 | 4 | 0 |
| ExpediaGroup/graphql-kotlin | 1614667465 | 1192 | 1192 | 565 | 0 | 0 | 0 | 103 | 0 |
| facebook/ktfmt | 4bfb4059f2 | 109 | 109 | 15589 | 0 | 0 | 0 | 0 | 0 |
| google/ksp | eabf672f73 | 1004 | 1004 | 69811 | 0 | 0 | 136 | 0 | 0 |
| gradle/gradle | 5d44b26726 | 4060 | 1227 | 225445 | 0 | 0 | 1 | 2089 | 0 |
| hexagontk/hexagon | af441e4901 | 424 | 424 | 7071 | 0 | 0 | 0 | 361 | 0 |
| home-assistant/android | e6229d1689 | 1401 | 1206 | 966 | 0 | 0 | 0 | 202 | 0 |
| http4k/http4k | 9ebdc16d1a | 4515 | 1233 | 25746 | 0 | 0 | 0 | 71 | 0 |
| InsertKoinIO/koin | 992804d619 | 541 | 541 | 12476 | 0 | 0 | 0 | 497 | 0 |
| javalin/javalin | 8718275150 | 314 | 314 | 8024 | 0 | 0 | 0 | 302 | 0 |
| jeremymailen/kotlinter-gradle | c25f5a2f8e | 66 | 66 | 29 | 0 | 0 | 0 | 11 | 0 |
| JetBrains/compose-multiplatform | 68f7214b0a | 1832 | 1216 | 96257 | 0 | - | 4 | 1533 | 0 |
| JetBrains/Exposed | 6e282810f9 | 1058 | 1058 | 25158 | 0 | 0 | 2 | 857 | 0 |
| JetBrains/ideavim | 8b092136a8 | 2413 | 1226 | 338016 | 0 | 0 | 0 | 2021 | 0 |
| JetBrains/kotlin | cd1cb3ff26 | 74243 | 1238 | 104662 | 0 | - | 387 | 41070 | 0 |
| JetBrains/lincheck | 0c6982dbd1 | 771 | 771 | 27635 | 0 | 0 | 0 | 725 | 0 |
| JLLeitschuh/ktlint-gradle | 255aaa855f | 109 | 109 | 5 | 0 | 0 | 0 | 2 | 0 |
| korlibs/korge | 6dcf9a2764 | 853 | 853 | 86976 | 0 | 28 | 0 | 757 | 0 |
| kotest/kotest | 6c89b693af | 2602 | 1222 | 41961 | 0 | 0 | 1 | 2279 | 0 |
| Kotlin/binary-compatibility-validator | 534b4eb256 | 188 | 188 | 4775 | 0 | 0 | 0 | 127 | 0 |
| Kotlin/dataframe | 1386f1d2ed | 1487 | 1206 | 139 | 0 | 0 | 0 | 2 | 0 |
| Kotlin/dokka | 256747aac0 | 1345 | 1205 | 62786 | 0 | 0 | 0 | 1053 | 0 |
| Kotlin/kotlin-jupyter | 0cf9aba031 | 634 | 634 | 242 | 0 | 0 | 0 | 52 | 0 |
| Kotlin/kotlinx-datetime | 6cffd79d60 | 260 | 260 | 12469 | 0 | 0 | 0 | 231 | 0 |
| Kotlin/kotlinx-io | 6dd18cd272 | 206 | 206 | 2763 | 0 | 0 | 0 | 147 | 0 |
| Kotlin/kotlinx.collections.immutable | 9d76f7316e | 160 | 160 | 2826 | 0 | 0 | 0 | 152 | 0 |
| Kotlin/kotlinx.coroutines | c4b492a719 | 1102 | 1102 | 23047 | 0 | 0 | 0 | 1036 | 0 |
| Kotlin/kotlinx.serialization | 99172ab9ff | 722 | 722 | 19718 | 0 | 0 | 0 | 665 | 0 |
| kscripting/kscript | 6acd4e1907 | 131 | 131 | 1974 | 0 | 0 | 3 | 107 | 0 |
| ktlint/ktlint | 98a6e06bc3 | 451 | 451 | 0 | 0 | 0 | 0 | 0 | 0 |
| ktorio/ktor | 9e23fdd598 | 2665 | 1218 | 157 | 0 | 0 | 0 | 99 | 0 |
| libktx/ktx | 0f28adef81 | 239 | 239 | 62 | 0 | 0 | 0 | 8 | 0 |
| line/kotlin-jdsl | 402cfcf8ac | 1168 | 1168 | 17 | 0 | 0 | 0 | 2 | 0 |
| LWJGL/lwjgl3 | 72df8db283 | 2075 | 1213 | 47520 | 0 | 0 | 0 | 2074 | 0 |
| mihonapp/mihon | 2c2122124d | 1002 | 1002 | 10 | 0 | 0 | 0 | 6 | 0 |
| mockk/mockk | a517442ff6 | 474 | 474 | 291 | 0 | 0 | 0 | 37 | 0 |
| Ninja-Squad/springmockk | 5198a72b2e | 136 | 136 | 696 | 0 | 0 | 0 | 114 | 0 |
| openrewrite/rewrite-kotlin | e0243b804f | 13 | 13 | 908 | 0 | 0 | 0 | 12 | 0 |
| ReactiveX/RxKotlin | 88176f6691 | 26 | 26 | 3134 | 0 | 0 | 0 | 25 | 0 |
| russhwolf/multiplatform-settings | f95cdff42a | 103 | 103 | 2336 | 0 | 0 | 0 | 69 | 0 |
| signalapp/Signal-Android | c05596c69b | 5568 | 1233 | 99 | 0 | 0 | 1 | 35 | 0 |
| slackhq/circuit | a7573c02f7 | 612 | 612 | 43218 | 0 | 0 | 0 | 0 | 0 |
| spring-petclinic/spring-petclinic-kotlin | a2a84574c7 | 40 | 40 | 0 | 0 | 0 | 0 | 0 | 0 |
| sqldelight/sqldelight | 20a8d09f70 | 753 | 753 | 11964 | 0 | 0 | 0 | 43 | 0 |
| square/anvil | 28419c02dc | 253 | 253 | 15 | 0 | 0 | 0 | 11 | 0 |
| square/kotlinpoet | 8d0b4530f7 | 134 | 134 | 11781 | 0 | 0 | 0 | 0 | 0 |
| square/moshi | fda59acd68 | 99 | 99 | 2367 | 0 | 0 | 0 | 0 | 0 |
| square/okio | 0ad572ba40 | 327 | 327 | 4910 | 0 | 1 | 0 | 231 | 0 |
| square/wire | f8f2420ef1 | 616 | 616 | 25121 | 0 | 0 | 0 | 83 | 0 |
| stripe/stripe-android | aa8a52ed14 | 5686 | 1233 | 91 | 0 | 0 | 0 | 76 | 0 |
| thunderbird/thunderbird-android | fb74f0127d | 3773 | 1231 | 22139 | 0 | 0 | 0 | 77 | 0 |
| touchlab/Kermit | 0529ac32a2 | 123 | 123 | 83 | 0 | 0 | 0 | 25 | 0 |
| typesafegithub/github-workflows-kt | e3056235ac | 233 | 233 | 1714 | 0 | 0 | 0 | 29 | 0 |
| usefulness/ktlint-gradle-plugin | 48ff9498ab | 49 | 49 | 40 | 0 | 0 | 0 | 18 | 0 |
| varabyte/kobweb | 6cb54fdc9e | 701 | 701 | 45116 | 0 | 0 | 0 | 574 | 0 |
| ZacSweers/metro | c72f795bc2 | 3190 | 1227 | 184818 | 0 | - | 268 | 0 | 0 |

## Faults and fixes

| Commit | What a user saw | Fix |
| --- | --- | --- |
| Format a Kotlin file whose doc comment holds a comma without a space | The whole file was left as it was, because ktlint wants a space after a comma in KDoc text too (in backticks, for example) | The comment stays, the finding is reported as not fixed, the rest of the file is formatted |
| Look up a suppression only for the rules it names | One `@Suppress` in a file took up to two thirds of its time: every rule looked for annotations around every node | Only the rules that a suppression names look it up |
| Find the rule that breaks a Kotlin file in fewer runs | 1.9 s for ColumnType.kt on this machine (3.5 s in LAND.md) | The file was formatted about 50 times to find the rule to leave out. The rules that changed something are tried first, and runs that cannot give another result are left out |
| Lint a very long Kotlin line in time proportional to its length | A line of 1,200 calls took 13 times as long as one of 300 | Three rules no longer look at the whole line for each call or lambda |
| Keep Kotlin code as it is where a kept ktlint-disable covers it | okio `Util.kt`: rasp kept the old `ktlint-disable` comment, but formatted the code that it protects | A rule skips the region of a comment that stays |
| Follow the ktlint settings and targets that a Gradle build gives Spotless | Hundreds of files were formatted with other rules than the project's own check wants, with only a note (coil: 390 files) | `editorConfigOverride`, `target`, `targetExclude` and `setEditorConfigPath` are followed; if rasp cannot read them, the files are left alone with a message |
| See ktfmt in kempt, Groovy scripts and tasks that run its main class | metro, ksp and others use ktfmt in ways that rasp did not see, so rasp formatted them as ktlint | `.kempt.toml`, `ktfmt '0.46'` and tasks with `ktfmt.cli.Main` count |
| Check backing properties, imports and the file name in linear time | Files with thousands of properties or imports got slow | Names are looked up in an index; offsets are computed once |
| Take the code style that Spotless gives ktlint by default | Now in Android 196 files, Molecule 31, Redwood 402 were changed although the project's own check passes | Spotless sends `ktlint_code_style = intellij_idea` with every override that names no style, unless the `.editorconfig` of the root project does. rasp does the same. Now 12, 0 and 49 files |
| Follow the ktlint step of Spotless in a Maven build | The settings in `pom.xml` were only noted and the files formatted with others | `editorConfigOverride`, `includes` and `excludes` are followed as in Gradle. `userData` of old Spotless versions is noted |

### Spotless projects against ktlint with the settings of Spotless

The settings of the build were written into `.editorconfig` for ktlint only.

| Project | Files | Same bytes | Only ktlint changes | Reason |
| --- | --- | --- | --- | --- |
| arrow-kt/arrow | 821 | 821 | 0 | |
| cashapp/molecule | 44 | 44 | 0 | |
| cashapp/redwood | 592 | 590 | 2 | outside the `target` |
| android/nowinandroid | 350 | 341 | 9 | outside the `target`, or annotations that rasp does not move |
| square/wire | 616 | 597 | 19 | outside the `target` |
| sqldelight/sqldelight | 753 | 716 | 36, and 1 with other text | excluded by the build, or annotations and comments that rasp does not move |

Lint with these settings: arrow 6,628 of 6,628 findings, redwood 2,584 of 2,584, molecule 0 of 0.

### Which formatter the build uses

- ktfmt: turbine, moshi, kotlinpoet, circuit, ktfmt itself, ksp and metro are left alone with
  "belongs to ktfmt, which <file> sets up".
- Spotless with ktlint: see above. What rasp cannot do in ktlint's place is named in a note
  (`licenseHeaderFile`, `customRuleSets`).
- ktlint-gradle and kotlinter: they read `.editorconfig`, as rasp does. A `filter { exclude ... }` is only
  noted: almost all of them are code (`exclude { it.file... }`) for generated files.
- detekt: a linter; rasp formats as ktlint and does not run detekt's own rules.

## Speed

Four times the input takes at most 5.7 times the time for every rule and shape tried (one long
line, many functions, classes, `when` branches, comments, suppressions, imports, properties).
Known and bounded: thousands of operators chained in ONE expression are quadratic, and the parser
stops at a depth of 2,000. New shapes are in `tests/hard_inputs`, so CI watches them:
`backing_properties`, `calls_one_line`, `functions`, `kept_directives`, `lambdas_one_line`, `unsorted_imports`.

| Input | Before | After |
| --- | --- | --- |
| ColumnType.kt of Exposed (this machine, best of three) | 1.7 s | 0.26 s |
| Backing properties | 1.6 s | 0.07 s |
| Unsorted imports | 0.92 s | 0.14 s |
| Imports with old ktlint comments | 1.2 s | 0.29 s |

## Compiled before and after

Byte code compared with `javap`, without line numbers.

| Project | Files formatted | Classes | Different |
| --- | --- | --- | --- |
| Ninja-Squad/springmockk (with its tests, Gradle 8.14.9) | 114 | 388 | 0 |
| kscripting/kscript (with its tests, Gradle 8.14.9) | 107 | 155 | 9: a build time, source text that Kotlin stores for its null checks, `nop` |
| ReactiveX/RxKotlin (main sources) | 25 | 106 | 2: null check, see below |
| cbeust/klaxon (main sources) | 100 | 62 | 6: null check and unused stack values |
| line/kotlin-jdsl (query model and DSL) | 47 | 274 | 0 |
| libktx/ktx (18 modules) | 215 | 307 | 1: null check |

"Null check": ktlint puts braces around the branches of `if` and `when`, and the compiler then writes
`checkNotNull` in place of `checkNotNullExpressionValue`. Both throw the same exception for the same value.
The last four were compiled with a small build file of my own (Kotlin 2.2.21), because their builds need
servers that no longer exist or a JDK that is not in this container. In klaxon three functions that
Kotlin 2.2 no longer has were renamed first, in both copies.

## Known differences

All are in `crates/rasp-kotlin/PARITY.md`; 36 and 37 are new.

- The careful mode of the program keeps 426 of 43,283 compared files (0.98 %) different from ktlint, for safety:
  the indent of raw strings with values, the order of annotations and comments, `;` that ktlint
  removes or leaves so that the code no longer compiles, expression bodies without a known type.
- korge 28 files: ktlint leaves `var x = 1;` before an accessor, rasp removes the `;`.
- okio `Util.kt`: ktlint turns an old `ktlint-disable` into `@file:Suppress`, rasp keeps the comment and its region.
- Refused with a message, ktlint formats them: kotlinx-io `util.kt`, okio `Utf8.kt` and `Buffer.kt`
  ("would change what this file suppresses"), two korge files where ktlint's `when-entry-bracing` crashes as well.
- Files with a NUL byte or that are not UTF-8 are left alone with a message, as in every language.
- JetBrains/kotlin: 23,776 files of compiler test data are not valid Kotlin and are named as such; three files make
  `multiline-if-else` crash in ktlint as well (no. 23). Folders called `external` count as third-party code and are listed in `leftOut`.
- Files that git ignores are not checked, though ktlint takes them (metro, sqldelight: tracked, but in `.gitignore`).
- Notes only: `additionalEditorconfig`, `customRuleSets`, `filter { exclude }` and `android` of ktlint-gradle.

## Changed test

`tests/other_setups.rs`: one row expected that `target 'src/**/*.kt'` of Spotless is noted as not followed. It is
followed now, so the row expects only the override with the unknown style `google`; a new row covers what still
cannot be read. The comparison stays exact.

## Decisions

- Maven's own default folders of Spotless (`src/main/kotlin`, `src/test/kotlin`) are not used as a target, so other
  Kotlin files are formatted too, as for Java.
- For JetBrains/kotlin, metro, Compose Multiplatform and DuckDuckGo only lint was compared for the sample: ktlint's
  own format had not ended after 7 to 35 minutes for 1,200 files.

## Checks

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `cargo check --all-targets --target
  x86_64-pc-windows-msvc` (with empty programs in place of the Microsoft C compiler): pass. macOS and Windows were not run.
- `rasp --deny-warnings` and `rasp fmt --check` on the repository: pass.
- `cargo test --workspace --no-fail-fast`: 9,663 passed, 100 failed, none of them from this branch. 28 need knip or
  vulture and 61 need oxlint, which are not in the container. `grep_parity` (4), `ruff_parity` (3), `rustfmt_parity` (1: `body/mod.rs` of ureq) and
  `fmt_js_unformatted` (1) fail in the same way with the program of the base (other versions of `rg` and `ruff` here). `atomic_writes`
  (1) failed because the tests were started from a program that ignores SIGXFSZ; it passes when started normally. `few_open_files` (1) is described below.
- Every new test fails without its fix: `jvm_kotlin_spotless` (8 of 8), the new rows of `jvm_project_formatter` and
  `other_setups`, two in `meaning`, two in `engine.rs` (68 runs where 30 are allowed, 1,009 lookups where none is needed), and the growth of `backing_properties`, `calls_one_line`, `lambdas_one_line` and `unsorted_imports`.
  `functions` and `kept_directives` pass before too; they only guard. The growth test now also fails when the first step is steep.
- `jvm_kotlin_spotless`, `jvm_project_formatter`, `other_setups` and `meaning`: 30 times with 8 processes on 4 cores, no failure.
- `scripts/bench.py count`, built as in the CI job: at most +0.3 % instructions (`files`), limit 3 %. Hard inputs: pass.
- As a user that is not root: `honest_files`, `kotlin_files`, `fmt_unchecked`, `hard_links`, `scoped_files`, `hostile_trees`,
  `unsaved_fixes`, `java_closed_files`, `java_format_parity`, `ruby_built_in`, `sql_safety`, `sql_dialects`, `ci_linters`,
  `fmt_python_search`, `audit_fix`: pass. `ci_import`: 95 of 96, one needs cargo, which that user does not have.

## Seen outside this area, not touched

- `rasp lint --quiet` with at most 9 open files (`few_open_files`): in debug builds on a crowded machine it often ends with 2 and says
  only "no problems". The program of the base did so in 185 of 325 runs, this branch in 196 of 325. Without `--quiet` it says
  "Too many open files" while it walks the folders. The missing reason with `--quiet` deserves a look.
- `fmt_js_unformatted::only_a_blank_line_after_a_node_stays_a_blank_line` fails with the program of the base too.

## Merging

`land-58-next` was deleted from the remote during this work, and #982 went into main without the Kotlin support. This branch still starts
at 1332cd030. It merges without a conflict into `wip-land-63` (9cb9726b6), which holds that base. Straight into main the base itself has 18
conflicts; this branch adds none. `wip-java-wide` changes `src/tools/project_formatter.rs` too and conflicts there.

FIX READY fe878973abb284b1c060fcfac8eeb25d4b8b4396
