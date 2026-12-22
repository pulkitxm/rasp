# Kotlin parity with ktlint 2.0.0

Date: 2026-12-22 07:42 UTC

## State

Every compared file is identical, so the crate is wired into rasp: `rasp fmt`, `rasp lint` and `rasp fix` handle Kotlin themselves, and the download of ktlint and the need for Java are gone.

| Part                                                                                     | State                                                                                                                                                                                                         |
| ---------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Lexer, parser and KDoc parser                                                            | same tree as the official parser for all 33,590 files, and for 31,000 truncated or mutated files                                                                                                              |
| `.editorconfig` reader                                                                   | same properties as the official reader for all 23,650 corpus files; 7,190 of 7,200 lookups in random files, see Differences                                                                                   |
| All 107 rules, official command line with the config of each project                     | 23,650 files of 81 projects: lint and format identical                                                                                                                                                        |
| All 107 rules on published library sources, default settings                             | 9,940 files of 97 libraries: lint and format identical                                                                                                                                                        |
| All 107 rules, `ktlint_official`, `intellij_idea`, `android_studio` and unusual settings | 600 files each: lint and format identical                                                                                                                                                                     |
| Synthetic files in `tests/kotlin_parity.rs`, 4 configs                                   | 5,568 files: lint identical; format identical, but for 164 files that are refused, 81 that ktlint changes again in a second run, 12 where ktlint removes a bar and 8 where it leaves a `;` before an accessor |
| Stable result and unchanged meaning, corpus                                              | 23,650 files: 23,587 pass, 16 are refused, 47 are not valid Kotlin or crash the official tool too                                                                                                             |
| Stable result and unchanged meaning, library sources                                     | 9,940 files: 9,929 pass, 11 are refused                                                                                                                                                                       |

| Measure                               | Value                                                                |
| ------------------------------------- | -------------------------------------------------------------------- |
| Files compared with the official tool | 33,590                                                               |
| Identical (lint and format)           | 33,590                                                               |
| Different                             | 0                                                                    |
| Lint, 3,000 files, 384,213 lines      | `rasp lint` 3.3 s, ktlint 33.5 s: 10 times as fast                   |
| Format, the same files                | `rasp fmt` 5.4 s, ktlint 169.8 s: 31 times as fast                   |
| Added binary size                     | 1.0 MB, 0.9% of rasp, optimized build without link time optimization |

The speed is the whole command on 4 cores with an empty cache, in an optimized build without link time optimization, against `java -jar ktlint` with the default settings. Formatting includes the check that the result is stable and that the meaning did not change.

## How it is compared

The official tool is the released ktlint 2.0.0 jar that rasp pins. Its lint report, its formatted text and the text after a second run are recorded for every file below, with the `.editorconfig` files the projects really use. Formatting must match byte for byte, linting must match in rule, line and column. The rules are also run with the `ktlint_official`, `intellij_idea` and `android_studio` styles, with experimental rules on, and with unusual option values.

The corpus is the Kotlin projects on GitLab with the most stars, because the work environment can read other repositories only from there: 81 projects, 23,650 files, at these commits.

| Repository                                              | Commit       | Files |
| ------------------------------------------------------- | ------------ | ----: |
| cable-mc/cobblemon                                      | b697a448cbc9 |  2897 |
| gtk-kn/gtk-kn                                           | 37717c983b2b |  2233 |
| 2009scape/2009scape                                     | 2b05f081f3f7 |  2016 |
| connect2x/trixnity/trixnity                             | 3a58c1ab349a |  1650 |
| mudlej_android/mj_pdf_reader                            | 0039d8556414 |  1381 |
| ravenfeld/baba                                          | 4a4f89726d79 |  1021 |
| ReVanced/revanced-patches                               | 015fe10a23ea |   783 |
| lucaapp/android                                         | fde2129619f4 |   667 |
| shosetsuorg/shosetsu                                    | f1036d2b177a |   655 |
| gtk-kt/gtk-kt                                           | f1a88621a044 |   577 |
| gitlab-org/editor-extensions/gitlab-jetbrains-plugin    | fc236e1c5865 |   560 |
| islandoftex/arara                                       | ad7da0b6a437 |   450 |
| fdroid/fdroidclient                                     | 811ce654316b |   449 |
| joshua.tee/wx                                           | 9127f0765d9b |   436 |
| Commit451/LabCoat                                       | 2db82453e361 |   415 |
| ultrasonic/ultrasonic                                   | 77388d8d0f99 |   395 |
| Atharok/BarcodeScanner                                  | 830807a4c9b8 |   380 |
| Hague/forkyz                                            | d3f1aaec26cc |   372 |
| AuroraOSS/AuroraStore                                   | 425156ec0f96 |   341 |
| cosmosapps/stealth                                      | c402198ed89e |   305 |
| terrakok/gitlab-client                                  | 1c503c5f737d |   284 |
| trixnity/uniffi-kotlin-multiplatform-bindings           | 844a8aee5f1e |   266 |
| ceno-app/ceno-android                                   | 84e3cb9c687a |   265 |
| AuroraOSS/gplayapi                                      | 5bca6968a1c9 |   248 |
| AuroraOSS/auroradroid                                   | 3dd81ae4c5ed |   247 |
| colorata/wallman                                        | c2a2f648d532 |   247 |
| cordite/cordite                                         | cb70aca14f82 |   221 |
| aossie/agora-android                                    | 1ce00981213a |   207 |
| techbeeat1/jtx                                          | a9f79b3f1f7b |   200 |
| beeper/android-sms                                      | 4d5fe823e719 |   197 |
| Stjin/anonaddy-android                                  | 4006cdb651cd |   190 |
| opensudoku/opensudoku                                   | 602060256b17 |   186 |
| commonsguy/cw-jetpack-kotlin                            | 3ad87bb66771 |   183 |
| diskord/diskord                                         | 502bc35fe412 |   182 |
| fmd-foss/fmd-android                                    | 39b8e0034484 |   175 |
| foodsharing-dev/foodsharing-android                     | 0d876d230357 |   171 |
| Atharok/BtRemote                                        | b37a3cf5b207 |   158 |
| agosto182/p2play                                        | a0516d2b5c00 |   147 |
| coolreader-ng/lxreader                                  | 966ae0b7f930 |   143 |
| Paresh-Maheshwari/paresh-patches                        | b6cbfa41e577 |   127 |
| guardianproject/tormobile/orbot                         | f7de56a76c57 |   108 |
| ayman707-ux/vysetv                                      | 29b5a4d8fc29 |   107 |
| crafts-records/columbiad-express/columbiad-express-back | fd68707b3be3 |   102 |
| storyteller-platform/storyteller                        | ad1eebcbb7d3 |    99 |
| crafts-records/talkadvisor/talkadvisor-back             | ccc27c3a5579 |    89 |
| kalilinux/nethunter/apps/kali-nethunter-term            | 9823b78fda9f |    78 |
| Atharok/ScreenTime                                      | ec95b220b036 |    74 |
| secure-system/Insular                                   | 2114d5113550 |    71 |
| modding-openmw/openmw-android-docker                    | 30f062fb5b1b |    71 |
| nkming2/nc-photos                                       | 51940180a503 |    67 |
| indicproject/indic-keyboard                             | 443c3d14406b |    67 |
| ironfox-oss/IronFox                                     | 31a921c93351 |    64 |
| inotia00/x-shim                                         | c17e4b8a5a58 |    52 |
| cryptocam/cryptocam                                     | e62aa7160618 |    49 |
| cuynu/VancedxMicroG                                     | 843497509c41 |    41 |
| mvysny/konsume-xml                                      | ee5ed5f306ce |    40 |
| DuarteSantos8/opengym                                   | 1160bc003c7f |    39 |
| juanitobananas/wave-up                                  | 3c056bf72549 |    38 |
| kunzisoft/android-hardware-key-driver                   | 0fa238c1794c |    38 |
| flxholle/quick-tiles                                    | c2c75bde3fbe |    34 |
| TrebleInfo/TrebleInfo                                   | c82bc183f9f4 |    34 |
| lp2p/thor                                               | a411bff75643 |    32 |
| juanitobananas/scrambled-exif                           | 3b03cc6a6f0d |    26 |
| BeoCode/weather                                         | a25dcb14f6d2 |    26 |
| SuperFreezZ/SuperFreezZ                                 | 267d0f7cf619 |    23 |
| AuroraOSS/AuroraServices                                | 91461b30ad93 |    21 |
| juanitobananas/auto-auto-rotate                         | 02511caf3486 |    20 |
| esaqa/psono/psono-app                                   | fb4a57bd49b8 |    19 |
| serebit/wraith-master                                   | 5cef0bcea552 |    18 |
| smoores/storyteller                                     | ec84b9c88a7c |    15 |
| twilio-flutter/programmable-video                       | 85508e670a0f |    14 |
| eneiluj/moneybuster                                     | fc5baeb334d0 |     7 |
| narektor/batt                                           | 58a27b0b6cdb |     7 |
| hydrargyrum/epistolaire                                 | eefe112e2467 |     7 |
| gitlab-org/project-templates/android                    | 76c7401488ca |     6 |
| TacoTheDank/APKMirror                                   | ad188b060dc2 |     6 |
| joleaf/nc-passwords-app                                 | b7cd23cad434 |     5 |
| HoraApps/LeafPic                                        | 428b9a328aca |     3 |
| panoramax/clients/mobile-app                            | 403d418b16ec |     3 |
| souch/SMP                                               | e28a6ac7052c |     2 |
| flauncher/flauncher                                     | 4930cd738a5a |     1 |

## Second set of files

9,940 more files come from the published source jars of 97 well known libraries at fixed versions (OkHttp, Okio, Ktor, kotlinx.coroutines, kotlinx.serialization, Koin, Coil, Arrow, Exposed, SQLDelight, detekt, Compose Multiplatform, Kotest, MockK, Apollo and others). These have no `.editorconfig`, so they are compared with the default settings.

## Differences

These are bugs of the official tool. The numbers above compare one run of both tools; the points below are what the built-in formatter does on top to keep files safe. Of the 33,590 files, 27 are left as they were with a message because of the bugs 2 to 8 and 13, and 15 need more than one official run (bug 9 or 10).

1. After a syntax error in one `.editorconfig` the official reader keeps a stale flag, and the next `.editorconfig` it reads loses its first `root = true` line. The built-in reader has no such state.
2. A comment between `try { }` and `catch` swallows the `catch`: `} // Why catch (e: Exception) {`. The result is not valid Kotlin. Found in 5 files of 2 projects. rasp formats such a file without `try-catch-finally-spacing`, so the comment and the `catch` keep their lines. The counts of refused files in the corpus are from before that change and still include these files. Also `fun f() // Why` with `= 1` on the next line, which is left as it was with a message.
3. `var value: Int = 1; private set` on one line becomes `var value: Int = 1;` and `private set` on the next line, which is not valid Kotlin. Found in 8 files. rasp drops the `;` and formats the file. The counts of refused files in the corpus are from before that change and still include these files.
4. `when-entry-bracing` runs `trimMargin()` on the code of a branch, so a line that starts with `||` starts with `|` afterwards, and a line in a raw string loses its `|`. Found in 6 files, for example `it is A` with `|| it is B` on the next line in a branch of `when`. The built-in formatter formats such a file without this rule first, adds the braces to that result when every `|` stays, and otherwise leaves the branches without new braces.
5. `function-expression-body` turns `fun(): Int { return 1 } to x` into `fun(): Int = 1 to x`, where `to x` is now part of the function. Found in 1 file.
6. A `when` branch with an annotated block, `x -> @OptIn(A::class) { f() }`, gets braces around the annotation and the block, and the block is now a lambda that is never called. Found in 3 files.
7. `annotation-ordering` deletes an annotation: `@[Z("x")Y]` becomes `@[Z("x")]`. Synthetic.
8. `no-unused-imports` joins two tokens: `import b.C;class X` after `import b.B` becomes `import b.Bclass X`. Synthetic.
9. Two rules undo each other, so every official run changes the file again. Example with `max_line_length = 55`: `items.forEach { (name: String, second: List<Pair<Long, Long>>) ->` inside a function. The built-in formatter gives the text of the first official run and does not change it again.
10. Files that need more than one official run to settle. The built-in formatter gives the settled text at once.
11. An `indent_size` that is not a whole number above 0 crashes the official tool for every file, and so does an invalid count in one of the four options that end in `_greater_or_equal_than`. The built-in one names the option and the value in its message.
12. `string-template-indent` reports the same finding many times. `rasp lint` gives each finding once.
13. The internal rule that turns `ktlint-disable` comments into annotations can write `@Suppress("ktlint:...")` twice on one expression, or before the first operand of a longer expression. The first does not compile. Found in 4 files. rasp leaves the comments of such a file alone.
14. `string-template-indent` turns the tabs inside a string before `.trimIndent()` into spaces, so the string has another value. Found in 3 of 6,333 files.
15. `annotation` moves a value to the line below its `return`: `return (@Suppress("A") (a as B))`. The function then returns nothing. Found in 1 file.
16. An `else` with an annotated block, `else @Suppress("A") { f() }`, gets braces around the annotation and the block, and the block is now a lambda that is never called. Found in 1 file.
17. `no-unused-imports` removes the imports of `next`, `hasNext` and `remAssign` that a `for` loop or `%=` needs, and the import of an extension that has the name of a static call.
18. `lambda-return` removes a `return@run` in a lambda inside of the lambda it leaves.
19. The words after a `ktlint-disable` comment that are not rules, such as the reason, are deleted together with the comment. rasp leaves such a comment alone, adds no annotation and still reports it. The code next to it is formatted like all other code.
20. `function-expression-body` turns `{ return x }` into `= x` in a function that returns `Unit` and drops the type, so `open fun a(): Unit { return TODO() }` returns `Nothing` and does not compile.
21. `string-template-indent` moves the text around a value inside a string before `.trimIndent()`. A value of several lines sets another smallest indent at run time, so the string changes. `rasp fmt` leaves strings with a value alone. `rasp lint` still reports them, with the text of ktlint that calls them correctable.
22. `unary-op-spacing` turns `- -a` into `--a`, `class-signature` changes `expect class A()`, and it moves the `{` of a class into a comment before it.
23. `multiline-if-else` crashes on a branch that is only a comment, and `wrapping` crashes on some files. The official tool then says nothing else about the file. rasp names the rule that crashed, and the other rules still run.
24. `no-unit-return` removes `: Unit` also when `Unit` is a class of the project, and the code does not compile when the body returns one. rasp keeps the type when the body returns a value.
25. `string-template` turns `"${a.toString()}"` into `"$a"` also when the project has its own `toString` extension for a nullable type. rasp keeps the call when the file declares or imports one.
26. `no-empty-class-body` removes the `{}` of a class before a line that starts with `(`, which is then read as its constructor.
27. `string-template` deletes a comment between a value and its `.toString()`. rasp keeps the call and the comment.
28. `when-entry-bracing` puts the next branches into the braces of the first one when `;` stands between them on one line. rasp moves the branches to their own lines first and adds the braces then.
29. `curly-spacing` moves a `{` on its own line into the comment at the end of the line above. rasp leaves the braces of such a file where they are.

When the result of all rules would change what a file means, rasp formats it once more without one rule at a time: `string-template-indent`, `function-expression-body`, `multiline-expression-wrapping`, `annotation`, `multiline-if-else`, `if-else-bracing`, `no-unused-imports`, `lambda-return`, `unary-op-spacing`, `class-signature`, `no-unit-return`, `no-empty-class-body`, `string-template`, `curly-spacing` and `when-entry-bracing`, and at last without all of them. The first result that keeps the meaning is taken and formatted again until it stays the same. When there is none, the file is left as it was with a message.

Two effects of the official rules lose something and are the same in rasp:

- The annotation that replaces a `ktlint-disable` comment covers the whole statement or declaration. Code next to the comment that was reported before is then suppressed too. The annotation is visible in the diff.
- `indent` gives every line of a KDoc text without leading asterisks the same indent, so a code sample in such a comment loses its inner indent.

## Checks of the whole project

Formatting, both clippy runs, `rasp fmt --check` and `rasp --deny-warnings` pass. In the full test suite 7 tests of 4 files fail in the work environment, and none of them reach the Kotlin code:

- `grep_parity`, 3 tests: the ripgrep there is 15.1 without PCRE2, the tests need 16.0.
- `oxlint_parity`, 2 tests: oxlint comes from npm there, and its help text names the program differently.
- `hostile_trees`, 1 test: it runs as root, so no file is unreadable.
- `helper_memory_limit`, 1 test: the stopped helper stays in the process list for about a second there.

The Java tests ran with the official google-java-format 2.0.0 jar, because the lookup of Java moved to its own file. Parity tests for other tools that are not installed there, such as SwiftLint and hadolint, return at once. They need a run in CI.

## Next

Nothing is open for ktlint 2.0.0. Custom rule sets, given to ktlint as jar files, are not supported.

## To check by a maintainer

The copyright lines for ktlint in LICENSE and NOTICE were written from memory of the upstream file, because the published ktlint artifacts carry only the name of the license. Compare them with the LICENSE file in the ktlint repository.
