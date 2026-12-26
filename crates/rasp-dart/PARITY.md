# Dart parity

Updated: 2026-12-23

The reference is `dart format` and `dart analyze` from Dart SDK 3.14.4, which contains dart_style 3.1.14.

## Formatter

Complete, and used by `rasp fmt`. The Dart SDK is no longer needed to format.

|                              |                                     |
| ---------------------------- | ----------------------------------- |
| Files compared               | 32,872                              |
| Identical                    | 32,849                              |
| Different                    | 1 (bug of the reference, see below) |
| Left unchanged by both tools | 22                                  |

The files are the Flutter repository at commit `fd84ba6db81a704a5cc59ea539c3ecc244c930b3` (release 3.50.4) and 287 packages from pub.dev at pinned versions. Each file is formatted with the `analysis_options.yaml` of its own project and with the language version of its own package. The packages come from the pub.dev archives, not from GitHub, because the test machine cannot clone other repositories. An archive is the published source of one version, so it is pinned.

Every output is also formatted a second time. All 32,849 files stay as they are.

A second comparison can be repeated with two scripts. The 1,000 packages that pub.dev lists first in its search data, and 21 packages of lint rules, are pinned by version and SHA-256 in `compare/packages.tsv`.

```sh
cargo build --release -p rasp-dart --examples
python3 crates/rasp-dart/compare/corpus.py crates/rasp-dart/compare/packages.tsv /tmp/packages
python3 crates/rasp-dart/compare/format.py /tmp/packages /tmp/compared --dart path/to/dart
```

The `Dart corpus` workflow runs the same steps on request and puts the result in its job summary.

| Files                             | After `pub get` | Before `pub get` |
| --------------------------------- | --------------- | ---------------- |
| Compared                          | 52,657          | 52,657           |
| Identical, stable in a second run | 52,648          | 52,629           |
| Syntax errors for both tools      | 6               | 6                |
| Different                         | 3               | 22               |

The three different files are the SDK bug and the two `// ignore:` comments below. "Before `pub get`" is a fresh clone: rasp formats it without `package_config.json` and is compared with `dart format` after `pub get`. The 19 other files are not errors of rasp. Their packages (`multi_dropdown`, `flutter_secure_storage`, `pub_updater`, `formz`) ask for `very_good_analysis` 10, and rasp takes its `trailing_commas` setting, while the comparison installs version 11.1 for every package.

The 5,411 inputs of the dart_style test suite are compared as well, at five settings: language version 2.19 with width 40, 3.6 with width 80, 3.7 with width 40, 3.10 with width 60 and preserved trailing commas, and 3.14 with width 40. `tests/dart_parity.rs` runs this comparison.

### Differences

| Files | Cause                                                                                                                                                                       |
| ----- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1     | The SDK binary indents a comment wrongly when it is before a cascade section that contains `!`. dart_style 3.1.14 from pub.dev gives the same output as rasp.               |
| 2     | Tests of `dart_code_linter` where rasp refuses to move a trailing `// ignore:` comment to another line, see below.                                                          |
| 7     | Syntax errors. Both tools report them and leave the file alone.                                                                                                             |
| 15    | Templates in jaspr_cli whose `analysis_options.yaml` is not valid YAML. `dart format` stops with an exception. rasp names the invalid file and leaves the Dart files alone. |

The file of the SDK bug is `test/sentry_client_test.dart` of sentry 10.9.0. An example of the input:

```dart
f() => event
  ..tags!.addAll({'theme': 'material'})
  // comment
  ..extra!['host'] = '0.0.0.1'
  ..modules!.addAll({'core': '1.0'});
```

### Where rasp differs on purpose

- `dart format` is not stable on some of the dart_style test inputs: a second run changes its own output. rasp repeats the formatting until nothing changes and writes that result. The comparison on the test inputs repeats `dart format` in the same way.
- In the short style (language version 3.6 and earlier) `dart format` moves code into a comment for `(int value, // comment` followed by a line break and `String label) x;`. The code is lost. rasp leaves the file as it was and reports it.
- `dart format` moves a trailing comment after an opening bracket to the next line. For a `// ignore:` or `// coverage:ignore-line` comment, as in `class A { // ignore: y`, the comment is then about another line. rasp leaves the file as it was and reports it.
- `dart format` can run for minutes on very deeply nested code. rasp stops at the time limit from `[limits]`, leaves the file as it was and reports it.
- The search for the best line breaks of a file may hold at most 256 MB of memory. A file that needs more is left as it was and reported. Deep nesting can reach the limit, and so can one call with more than about 5,000 arguments in the short style.
- `[limits] memory` applies to each file. rasp estimates what formatting needs from the number of bytes, tokens and comments and from how much indentation the output can get, and reports a file that needs more than the limit without formatting it.
- Without a `package_config.json`, `dart format` uses the newest style. rasp takes the language version from the SDK constraint in `pubspec.yaml`, which is the version `dart pub get` writes.
- When `package_config.json` is damaged or does not list the package, `dart format` uses the newest style. rasp takes the version from `pubspec.yaml` and names a damaged file. If `pubspec.yaml` has no SDK constraint, rasp reports the damaged file and leaves the Dart files alone.
- When a `package:` include in `analysis_options.yaml` cannot be resolved, `dart format` ignores the whole file. rasp keeps its other settings and names the include once. If that package itself sets `page_width` or `trailing_commas`, as `flame_lint` does, the output still changes after `dart pub get`.
- Code with more than 4,000 levels of nesting is left as it was and reported.
- `dart format` writes `a as int? ..b()` as `a as int?..b()`, which is a different program. rasp leaves the file as it was and reports it.
- A `// @dart=` comment with a version newer than 3.14 is reported. `dart format` uses the newest style for it.
- Before rasp writes a file it compares every comment: its exact text and its place between the same tokens, and for a comment with `ignore:` or `coverage:ignore-` also its line.
- `dart format` writes code that no longer compiles for a `// dart format off` comment before a trailing comma, and in some files with lone `\r` line endings it moves code into a comment. rasp leaves such a file as it was and reports it.
- A language version above 3.14 in `package_config.json` or `pubspec.yaml` is read with the rules of 3.14, and rasp says so once in each run.
- A folder given as a symbolic link into another package is formatted with the settings of the package that holds the files. `dart format` uses the settings of the package that holds the link.
- A few programs that no compiler accepts are read differently: a label named `await`, a guard that is a function, `<operator>` as a type parameter, two `!` or `?` in a row after a dot shorthand, and `await` outside an `async` function behind `? [x] :`.
- When `analysis_options.yaml` is not valid YAML, rasp reports that and leaves the Dart files alone. It does not guess the style.

A byte order mark is handled as in `dart format`: a file that is already formatted keeps it, and a file that changes loses it. `// dart format off` and `// dart format on` work from language version 3.7 on, as in dart_style. Older packages use the short style, where dart_style treats them as ordinary comments.

After each run rasp parses its output again and compares the tokens, the syntax tree and the comments with the input. For a comment it compares the text, the tokens around it without the commas and the other punctuation that formatting moves, and for a comment with `ignore:` or `coverage:ignore-` also its line. If one of them differs, the file is left as it was.

### Speed

```sh
cargo build --release
python3 crates/rasp-dart/compare/speed.py path/to/flutter --dart path/to/dart --rasp target/release/rasp
```

Wall time of `dart format --output=none` and `rasp fmt --check` on the Flutter commit above, 6,559 files with 90.9 MB. The machine has 4 cores and no other work, and each number is the median of 5 runs. Both tools format the same Dart files and find the same 3 files to change. "Cold" is without a cache. "Warm" is a repeated run, where rasp reads the results of files that did not change from its cache.

|                           | `dart format` | rasp cold        | rasp warm          |
| ------------------------- | ------------- | ---------------- | ------------------ |
| All files                 | 33.4 s        | 1.95 s, 17 times | 0.096 s, 348 times |
| Small file, 670 bytes     | 18 ms         | 8 ms, 2.4 times  | 8 ms, 2.4 times    |
| Median file, 3,578 bytes  | 21 ms         | 14 ms, 1.5 times | 12 ms, 1.7 times   |
| Large file, 146,044 bytes | 72 ms         | 18 ms, 4.1 times | 7 ms, 9.9 times    |

The target is 100 times the speed of `dart format`. rasp reaches it for a whole repository in a repeated run. It does not reach it in the first run or for a single file, where most of the time is the start of the program. The binary was built without link-time optimization.

### Fuzzing

`examples/fuzz.rs` takes two files of the pinned packages at random, cuts, swaps and repeats tokens, adds pieces of the second file, and runs the formatter and all lint rules on the result. It reports a crash, a run of more than one second, more than 1 GB of memory, and an output that a second run changes. The debug assertions also search for the best line breaks each time the formatter skips that search, and stop when it was wrong.

```sh
cargo build --release -p rasp-dart --example fuzz --config profile.release.debug-assertions=true
target/release/examples/fuzz /tmp/packages /tmp/fuzz 900 101
```

The arguments are the packages, a folder for the inputs with a finding, the seconds and the seed. How many files a run reaches depends on the machine. The last runs, with the seeds 101 and 102, changed 416,927 files. 54,616 of them have no syntax error.

- No crash, no output that a second run changes, and at most 305 MB of memory.
- 33 files needed more than one second. 15 of them reached the limit of 20 seconds that the fuzzer sets, for example 128 assignments in one expression, `a = a = a = ...`. The target of one second is not reached for such code. `dart format` tries the same layouts, and needs more than 50 seconds for the two of them that were compared.
- 12 files were left as they were, because the output would not be the same program. For 9 of them `dart format` writes code that does not parse, for 2 it moves text into a comment or a script line, and once it stops with an internal error.

### Size

The formatter adds 0.95 MB to a stripped release binary that already contains the JSON, YAML, URL and regex crates.

## Lints

`rasp lint` runs `dart analyze` when a Dart SDK is installed, because most of its findings need types. Without an SDK, it runs the 130 rules below, which need only the files of the project, and prints a warning that the other rules did not run.

The rules are compared with `dart analyze` on the 1,021 pinned packages in `compare/packages.tsv`. All 130 rules are turned on, and the options files of the packages are replaced, so no plugin of a package runs. A finding is the same when the rule, the line and the column are the same.

Flutter, `package:test` and other packages outside of that list are not installed on the test machine, so `dart analyze` does not know their types and is wrong in some places. A second comparison takes the `lib` folders of the 190 packages for which every import is known. The commands are:

```sh
python3 crates/rasp-dart/compare/corpus.py crates/rasp-dart/compare/packages.tsv corpus
cargo build --release -p rasp-dart --examples
python3 crates/rasp-dart/compare/lint.py corpus work
python3 crates/rasp-dart/compare/lint.py corpus work-known --installed
```

|                                                            | All packages | Every import known |
| ---------------------------------------------------------- | ------------ | ------------------ |
| Files                                                      | 52,657       | 4,154              |
| Files not compared, because both tools find a syntax error | 6            | 0                  |
| Findings of `dart analyze` for these rules                 | 1,755,915    | 266,804            |
| Missing in rasp, in a file where rasp names the rule       | 54,608       | 9,798              |
| Missing in rasp without a word                             | 10,254       | 6                  |
| Extra in rasp                                              | 150          | 0                  |

The rules are also compared on the dart_style test inputs that have no syntax error, and on examples of every rule in `tests/fixtures/dart_lint`. Both run in `tests/dart_parity.rs`.

### Differences

The 6 missing findings with every import known are in two classes:

- A class that implements both `Set` and `List` inherits two methods `cast` that do not fit together. `dart analyze` then takes its own `cast` for one that overrides nothing. rasp takes it for an override. These are 2 findings.
- A field with `@override` replaces a setter of a superclass that has no getter. `dart analyze` asks for documentation, because the getter is new. rasp trusts the annotation. These are 4 findings.

The differences on all packages come from types that the reference does not know:

- A member with `@override` in a subclass of a class of Flutter or of another package that is not installed counts as a new member in the reference, because the superclass is not known. This gives missing findings of `public_member_api_docs`, `use_to_and_as_if_applicable`, `use_setters_to_change_properties`, `avoid_positional_boolean_parameters`, `one_member_abstracts`, `use_enums` and `avoid_returning_this`.
- `dart analyze` does not know `kDebugMode`, so it reports `if (kDebugMode) print(1);` for `avoid_print`. It does not know `FlutterError.reportError` either, so it reports the `catch` around it for `avoid_catches_without_on_clauses`.
- `dart analyze` does not know that `const Size(1, 2)` or `@TestOn('browser')` is right, so it does not report `prefer_const_declarations` and `library_annotations`. These are the extra findings of rasp. With the types installed, it reports the same lines.

On a Windows network share, and for paths of more than 260 characters or with a name that Windows reserves, rasp can miss `simple_directive_paths` for a part in another folder, and it reports `always_use_package_imports` without a fix in a project that has no package config.

### Rules

"Named" counts the findings of `dart analyze` in files where rasp says once per run that it could not check the rule everywhere. The last four columns are the packages for which every import is known. 9 rules have no finding in these packages. The examples in `tests/fixtures/dart_lint` cover them.

| Rule                                             | Findings | Missing | Extra | Named  | Known: findings | Missing | Extra | Named |
| ------------------------------------------------ | -------- | ------- | ----- | ------ | --------------- | ------- | ----- | ----- |
| `public_member_api_docs`                         | 411,365  | 10,033  | 0     | 47,181 | 23,808          | 5       | 0     | 8,988 |
| `prefer_single_quotes`                           | 394,768  | 0       | 0     | 0      | 190,048         | 0       | 0     | 0     |
| `lines_longer_than_80_chars`                     | 200,145  | 0       | 0     | 0      | 7,690           | 0       | 0     | 0     |
| `require_trailing_commas`                        | 190,584  | 0       | 0     | 0      | 11,928          | 0       | 0     | 0     |
| `constant_identifier_names`                      | 122,141  | 0       | 0     | 0      | 1,383           | 0       | 0     | 0     |
| `sort_constructors_first`                        | 118,247  | 0       | 0     | 0      | 2,898           | 0       | 0     | 0     |
| `always_use_package_imports`                     | 57,212   | 0       | 0     | 0      | 6,730           | 0       | 0     | 0     |
| `prefer_final_locals`                            | 44,480   | 0       | 0     | 0      | 4,759           | 0       | 0     | 0     |
| `unnecessary_const`                              | 34,132   | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `unnecessary_raw_strings`                        | 30,078   | 0       | 0     | 0      | 7,142           | 0       | 0     | 0     |
| `prefer_final_in_for_each`                       | 17,965   | 0       | 0     | 0      | 621             | 0       | 0     | 0     |
| `document_ignores`                               | 9,213    | 0       | 0     | 0      | 996             | 0       | 0     | 0     |
| `always_put_required_named_parameters_first`     | 9,019    | 1       | 0     | 538    | 648             | 0       | 0     | 1     |
| `unnecessary_type_name_in_constructor`           | 8,870    | 0       | 0     | 0      | 1,035           | 0       | 0     | 0     |
| `avoid_print`                                    | 8,181    | 107     | 0     | 1,398  | 28              | 0       | 0     | 0     |
| `missing_whitespace_between_adjacent_strings`    | 7,901    | 0       | 0     | 0      | 32              | 0       | 0     | 0     |
| `type_annotate_public_apis`                      | 7,836    | 0       | 0     | 8      | 225             | 0       | 0     | 0     |
| `prefer_constructors_over_static_methods`        | 6,880    | 0       | 0     | 5      | 102             | 0       | 0     | 1     |
| `unnecessary_breaks`                             | 6,167    | 0       | 0     | 0      | 897             | 0       | 0     | 0     |
| `avoid_catches_without_on_clauses`               | 6,139    | 31      | 0     | 2,597  | 1,047           | 0       | 0     | 444   |
| `directives_ordering`                            | 5,990    | 0       | 0     | 0      | 274             | 0       | 0     | 0     |
| `prefer_asserts_with_message`                    | 5,903    | 0       | 0     | 0      | 349             | 0       | 0     | 0     |
| `flutter_style_todos`                            | 5,462    | 0       | 0     | 0      | 146             | 0       | 0     | 0     |
| `parameter_assignments`                          | 4,617    | 0       | 0     | 0      | 705             | 0       | 0     | 0     |
| `unnecessary_new`                                | 4,011    | 0       | 0     | 0      | 5               | 0       | 0     | 0     |
| `no_literal_bool_comparisons`                    | 2,874    | 0       | 0     | 914    | 52              | 0       | 0     | 9     |
| `prefer_const_declarations`                      | 2,720    | 29      | 91    | 216    | 62              | 0       | 0     | 18    |
| `avoid_escaping_inner_quotes`                    | 2,138    | 0       | 0     | 0      | 60              | 0       | 0     | 0     |
| `avoid_final_parameters`                         | 1,990    | 0       | 0     | 0      | 364             | 0       | 0     | 0     |
| `use_raw_strings`                                | 1,957    | 0       | 0     | 0      | 137             | 0       | 0     | 0     |
| `unnecessary_parenthesis`                        | 1,956    | 0       | 0     | 339    | 311             | 0       | 0     | 39    |
| `avoid_multiple_declarations_per_line`           | 1,908    | 0       | 0     | 0      | 123             | 0       | 0     | 0     |
| `deprecated_consistency`                         | 1,460    | 0       | 0     | 0      | 17              | 0       | 0     | 0     |
| `missing_code_block_language_in_doc_comment`     | 1,152    | 0       | 0     | 0      | 72              | 0       | 0     | 0     |
| `leading_newlines_in_multiline_strings`          | 1,034    | 0       | 0     | 0      | 2               | 0       | 0     | 0     |
| `unintended_html_in_doc_comment`                 | 1,012    | 0       | 0     | 0      | 11              | 0       | 0     | 0     |
| `non_constant_identifier_names`                  | 1,004    | 0       | 0     | 0      | 439             | 0       | 0     | 0     |
| `combinators_ordering`                           | 883      | 0       | 0     | 0      | 93              | 0       | 0     | 0     |
| `avoid_js_rounded_ints`                          | 786      | 0       | 0     | 0      | 120             | 0       | 0     | 0     |
| `simple_directive_paths`                         | 686      | 0       | 0     | 0      | 62              | 0       | 0     | 0     |
| `no_leading_underscores_for_local_identifiers`   | 677      | 0       | 0     | 0      | 32              | 0       | 0     | 0     |
| `avoid_setters_without_getters`                  | 656      | 0       | 0     | 330    | 49              | 0       | 0     | 3     |
| `always_declare_return_types`                    | 655      | 0       | 0     | 0      | 4               | 0       | 0     | 0     |
| `avoid_void_async`                               | 630      | 0       | 0     | 0      | 14              | 0       | 0     | 0     |
| `library_private_types_in_public_api`            | 605      | 0       | 0     | 3      | 27              | 0       | 0     | 0     |
| `one_member_abstracts`                           | 588      | 2       | 0     | 0      | 24              | 0       | 0     | 0     |
| `unnecessary_brace_in_string_interps`            | 583      | 0       | 0     | 0      | 2               | 0       | 0     | 0     |
| `no_adjacent_strings_in_list`                    | 582      | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `avoid_catching_errors`                          | 546      | 0       | 0     | 144    | 22              | 0       | 0     | 4     |
| `unnecessary_this`                               | 539      | 0       | 0     | 99     | 99              | 0       | 0     | 73    |
| `sort_unnamed_constructors_first`                | 524      | 0       | 0     | 0      | 61              | 0       | 0     | 0     |
| `unnecessary_library_directive`                  | 508      | 0       | 0     | 0      | 106             | 0       | 0     | 0     |
| `curly_braces_in_flow_control_structures`        | 495      | 0       | 0     | 0      | 104             | 0       | 0     | 0     |
| `prefer_if_elements_to_conditional_expressions`  | 402      | 0       | 0     | 0      | 7               | 0       | 0     | 0     |
| `avoid_unused_constructor_parameters`            | 395      | 0       | 0     | 0      | 4               | 0       | 0     | 0     |
| `join_return_with_assignment`                    | 395      | 1       | 0     | 6      | 33              | 0       | 0     | 0     |
| `prefer_initializing_formals`                    | 385      | 0       | 0     | 1      | 4               | 0       | 0     | 0     |
| `avoid_returning_this`                           | 375      | 2       | 0     | 198    | 209             | 0       | 0     | 165   |
| `avoid_positional_boolean_parameters`            | 354      | 5       | 0     | 138    | 40              | 0       | 0     | 13    |
| `no_leading_underscores_for_library_prefixes`    | 313      | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `no_wildcard_variable_uses`                      | 309      | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `empty_container_bodies`                         | 305      | 0       | 0     | 0      | 44              | 0       | 0     | 0     |
| `unnecessary_library_name`                       | 299      | 0       | 0     | 0      | 58              | 0       | 0     | 0     |
| `prefer_null_aware_method_calls`                 | 281      | 0       | 0     | 0      | 25              | 0       | 0     | 0     |
| `avoid_private_typedef_functions`                | 257      | 0       | 0     | 83     | 5               | 0       | 0     | 0     |
| `prefer_interpolation_to_compose_strings`        | 238      | 0       | 0     | 28     | 12              | 0       | 0     | 1     |
| `use_null_aware_elements`                        | 237      | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `use_setters_to_change_properties`               | 230      | 9       | 0     | 73     | 14              | 0       | 0     | 6     |
| `avoid_field_initializers_in_const_classes`      | 190      | 0       | 0     | 0      | 21              | 0       | 0     | 0     |
| `use_string_buffers`                             | 185      | 0       | 0     | 9      | 39              | 0       | 0     | 4     |
| `avoid_bool_literals_in_conditional_expressions` | 177      | 0       | 0     | 63     | 24              | 0       | 0     | 10    |
| `use_is_even_rather_than_modulo`                 | 169      | 0       | 0     | 80     | 12              | 0       | 0     | 3     |
| `depend_on_referenced_packages`                  | 154      | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `unnecessary_underscores`                        | 151      | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `prefer_function_declarations_over_variables`    | 140      | 0       | 0     | 0      | 3               | 0       | 0     | 0     |
| `dangling_library_doc_comments`                  | 136      | 0       | 0     | 0      | 7               | 0       | 0     | 0     |
| `use_string_in_part_of_directives`               | 129      | 0       | 0     | 0      | 36              | 0       | 0     | 0     |
| `unnecessary_const_in_enum_constructor`          | 116      | 0       | 0     | 0      | 2               | 0       | 0     | 0     |
| `unnecessary_string_escapes`                     | 96       | 0       | 0     | 0      | 8               | 0       | 0     | 0     |
| `use_to_and_as_if_applicable`                    | 90       | 31      | 0     | 22     | 16              | 1       | 0     | 5     |
| `unnecessary_getters_setters`                    | 87       | 0       | 0     | 0      | 64              | 0       | 0     | 0     |
| `type_init_formals`                              | 78       | 0       | 0     | 78     | 0               | 0       | 0     | 0     |
| `file_names`                                     | 76       | 0       | 0     | 0      | 46              | 0       | 0     | 0     |
| `hash_and_equals`                                | 73       | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `prefer_asserts_in_initializer_lists`            | 66       | 0       | 0     | 35     | 9               | 0       | 0     | 4     |
| `avoid_init_to_null`                             | 64       | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `camel_case_types`                               | 62       | 0       | 0     | 0      | 43              | 0       | 0     | 0     |
| `eol_at_end_of_file`                             | 56       | 0       | 0     | 0      | 12              | 0       | 0     | 0     |
| `use_enums`                                      | 49       | 3       | 0     | 8      | 8               | 0       | 0     | 0     |
| `prefer_void_to_null`                            | 37       | 0       | 0     | 1      | 3               | 0       | 0     | 0     |
| `prefer_if_null_operators`                       | 32       | 0       | 0     | 0      | 2               | 0       | 0     | 0     |
| `no_self_assignments`                            | 30       | 0       | 0     | 0      | 2               | 0       | 0     | 0     |
| `prefer_conditional_assignment`                  | 27       | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `prefer_adjacent_string_concatenation`           | 25       | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `prefer_generic_function_type_aliases`           | 25       | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `prefer_typing_uninitialized_variables`          | 24       | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `literal_only_boolean_expressions`               | 20       | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `slash_for_doc_comments`                         | 19       | 0       | 0     | 0      | 15              | 0       | 0     | 0     |
| `avoid_relative_lib_imports`                     | 13       | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `use_function_type_syntax_for_parameters`        | 13       | 0       | 0     | 0      | 1               | 0       | 0     | 0     |
| `avoid_single_cascade_in_expression_statements`  | 8        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `avoid_types_as_parameter_names`                 | 8        | 0       | 0     | 7      | 7               | 0       | 0     | 7     |
| `library_prefixes`                               | 8        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `avoid_shadowing_type_parameters`                | 5        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `camel_case_extensions`                          | 5        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `conditional_uri_does_not_exist`                 | 5        | 0       | 0     | 2      | 0               | 0       | 0     | 0     |
| `test_types_in_equals`                           | 5        | 0       | 0     | 0      | 1               | 0       | 0     | 0     |
| `unnecessary_overrides`                          | 5        | 0       | 0     | 4      | 0               | 0       | 0     | 0     |
| `avoid_return_types_on_setters`                  | 4        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `prefer_is_not_operator`                         | 4        | 0       | 0     | 0      | 1               | 0       | 0     | 0     |
| `throw_in_finally`                               | 3        | 0       | 0     | 0      | 2               | 0       | 0     | 0     |
| `unnecessary_late`                               | 3        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `empty_constructor_bodies`                       | 2        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `empty_statements`                               | 2        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `provide_deprecation_message`                    | 2        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `unnecessary_null_in_if_null_operators`          | 2        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `use_rethrow_when_possible`                      | 2        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `control_flow_in_finally`                        | 1        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `empty_catches`                                  | 1        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `prefer_spread_collections`                      | 1        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `unnecessary_primary_constructor_body`           | 1        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `avoid_empty_else`                               | 0        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `implementation_imports`                         | 0        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `library_annotations`                            | 0        | 0       | 59    | 0      | 0               | 0       | 0     | 0     |
| `library_names`                                  | 0        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `prefer_for_elements_to_map_fromiterable`        | 0        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `prefer_inlined_adds`                            | 0        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `recursive_getters`                              | 0        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `unnecessary_constructor_name`                   | 0        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |
| `valid_regexps`                                  | 0        | 0       | 0     | 0      | 0               | 0       | 0     | 0     |

- rasp names `public_member_api_docs` when a public member without documentation and without `@override` is in a class with a supertype of another file. The member can override one of that type.
- rasp names `unnecessary_parenthesis` when a value in parentheses can have a record type, can be a constructor, or can be null and has a member of an extension.
- `dart analyze` accepts `f((3))` when the parameter of `f` is the record `(int,)`. That program does not compile. rasp reports the parentheses.
- rasp names `valid_regexps` for flags of a group such as `(?i:a)`, for names of groups with characters outside of ASCII or that appear twice, and for less common names in `\p{...}`. For 18,000 generated patterns rasp and `dart analyze` agree on all others.
- `missing_whitespace_between_adjacent_strings` skips an argument of `RegExp`. rasp does not see that a name from another file is an alias of `RegExp`.
- `depend_on_referenced_packages`, `implementation_imports`, `public_member_api_docs` and `always_use_package_imports` use the nearest `pubspec.yaml`. `dart analyze` checks the first three only after `dart pub get`. rasp gives the same findings before and after it, and names `implementation_imports` when it does not know a package.

### Rules of the recommended set that rasp does not check itself

They need the types or values of expressions, the members of a superclass in another file, or all files of a library. The rules: `annotate_overrides`, `avoid_function_literals_in_foreach_calls`, `avoid_renaming_method_parameters`, `avoid_returning_null_for_void`, `avoid_unnecessary_containers`, `avoid_web_libraries_in_flutter`, `await_only_futures`, `collection_methods_unrelated_type`, `exhaustive_cases`, `implicit_call_tearoffs`, `invalid_runtime_check_with_js_interop_types`, `no_duplicate_case_values`, `no_logic_in_create_state`, `null_check_on_nullable_type_parameter`, `null_closures`, `overridden_fields`, `package_names`, `prefer_collection_literals`, `prefer_const_constructors_in_immutables`, `prefer_contains`, `prefer_final_fields`, `prefer_is_empty`, `prefer_is_not_empty`, `prefer_iterable_wheretype`, `prefer_null_aware_operators`, `secure_pubspec_urls`, `sized_box_for_whitespace`, `sort_child_properties_last`, `strict_top_level_inference`, `type_literal_in_constant_pattern`, `unnecessary_null_aware_assignments`, `unnecessary_nullable_for_final_variable_declarations`, `unnecessary_string_interpolations`, `unnecessary_to_list_in_spreads`, `unrelated_type_equality_checks`, `use_build_context_synchronously`, `use_full_hex_values_for_flutter_colors`, `use_key_in_widget_constructors`, `use_super_parameters`, `void_checks`.

Two rules that lint sets often turn on are left out, because rasp would name them in most projects. The counts come from a text search. `unnecessary_string_interpolations` needs the type of `x` in `'$x'`. 122 of the 240 packages contain about 1,460 such strings. `dart analyze` reports 7 of them, and for about 1,100 the type is not written in the file. `comment_references` needs every name that the imports of a file bring in. 191 of the 214 packages whose comments contain references name a type that the file does not declare.

### Decisions

- `linter: rules:`, `analyzer: errors:`, `analyzer: exclude:`, `include:`, `// ignore:` and `// ignore_for_file:` work as in `dart analyze`.
- An `include:` of a well-known lint package works before `pub get`. `compare/lint_sets.py` reads every stable version of `dart_flutter_team_lints`, `effective_dart`, `flame_lint`, `flint`, `flutter_lints`, `leancode_lint`, `lint`, `lints`, `pedantic`, `pedantic_mono`, `serverpod_lints`, `supabase_lints` and `very_good_analysis` from pub.dev and writes the rules that rasp has with their severities, the excluded files, the includes and the formatter options to `src/lint/sets.json`. A set whose version is newer than that list is not found, and the run says so. The version comes from `pubspec.lock` when that file fits `pubspec.yaml`, `pubspec_overrides.yaml`, the members of a pub workspace and the `path` dependencies. Like pub, rasp looks only at the project that the file belongs to and not at a `pubspec.yaml` further up. A set that this project does not need is not found. One case cannot be seen: a lock file does not say that only a member of a workspace listed a package, so a set that such a member no longer lists counts until the next `pub get`. The version of a set that a lock file took from the mirror `pub.flutter-io.cn` counts as not known, because `pub get` can choose another one when `PUB_HOSTED_URL` does not name that mirror. Without such a lock file, rasp tries every version that the constraint allows, also of the sets that a set includes, and uses one version of a package for the whole project, as pub does. A rule on which these versions differ is not checked, and the run names it once. The same holds for a file that only some versions exclude. After 256 combinations rasp stops and names every rule that these sets can turn on. The list has the files in `lib` itself, without `analysis_options.<n>.yaml` of `pedantic` 1.8.0 and without the files in folders below `lib`. An include that no allowed version has is named and left out. If the versions give a rule different severities, rasp takes the lowest one.
- The included files of other packages need `pub get`, unless the package has a `path` in `pubspec.yaml`. The run names them once and says whether to run `dart pub get` or to add the package to `pubspec.yaml` first. After `pub get`, a set that is not a dependency is not found, as in `dart analyze`.
- A nested package without its own `analysis_options.yaml` uses the one of a parent folder. If its own packages do not contain the lint sets of that file, rasp takes them from the project of that folder, as `dart analyze` does when it starts there. If both have a different version, `dart analyze` gives different findings in the two folders. rasp does not check the rules on which the versions differ, and names them once.
- A package with a `package_config.json` in a parent folder that does not list it uses the language version of that folder, as in `dart format`. Run `dart pub get` in the package itself.
- A file with a syntax error gives one `dart/syntax_error` finding. `dart analyze` often gives several.
- In `Name x = null` a `Name` from another file can be a `typedef` of a type that takes `null`. rasp does not report such a place for `avoid_init_to_null` and names the rule once.
- `avoid_print` accepts a `print` of the library or of a library that it imports, through any number of exports and parts, also in packages. When an imported package is not installed, rasp looks it up in a list of 949 packages that export no `print` (made from one version of each package). If the package is not on it, or comes from git, a folder or another host, rasp does not report the call and says once that the rule was not checked everywhere. `cargo run --release -p rasp-dart --example without_print corpus` prints the list, with the names of `dart:core` that a package declares itself.
- In an extension, `this.name` can mean a member of the extended type that has the same name as a member of the extension. rasp knows the members of the types of `dart:core` and of classes in the same file (`compare/core_members.dart` writes the list). For other types, and when an import declares a type with the name of one of `dart:core`, it does not report the place and names the rule once. This holds for `unnecessary_this` and `recursive_getters`.
- A library or one of its imports can declare a name of `dart:core` itself, such as `bool`, `Null`, `List` or `deprecated`, or hide it with `hide`. rasp then does not take the name for the one of `dart:core` and does not report the place, also when an imported library exports the hidden name of `dart:core` again. It names the rule when it has to know what the other type is.
- `print` called with the prefix of a library that exports `dart:core` gives no `avoid_print` finding.
- A parameter `super.name` without a type gives no `library_private_types_in_public_api` finding when the superclass is in another library. The constructor of the superclass takes the private type itself, so `dart analyze` and rasp report it there. rasp does not name the rule for these places, because every Flutter widget has one.
- `type_init_formals`, `unnecessary_getters_setters` and `prefer_initializing_formals` compare two types. A name from another file can be a `typedef`, so rasp cannot know whether two different names mean the same type. It does not report such a place and names the rule once. It follows the type definitions of the same file, also with type arguments. `prefer_initializing_formals` also names the rule for a value that Dart may turn into a function when it is assigned: an instance of a class with a `call` method, and a generic function.
- A constructor of a type with `@internal` can take private types, as in `dart analyze`. `public_member_api_docs` skips such a type too. rasp looks up where the name comes from. Like `dart analyze`, it takes the name for the annotation of `package:meta` when the library that declares it is named `meta`, also when a part of that library declares it. It also does so when the name comes from an import that is not installed.
- 41 rules ask at some places what a superclass, a value, a function or an import in another file is, or whether a package is there. When the files do not say it, rasp does not report such a place, and the run names the rule once: `always_put_required_named_parameters_first`, `avoid_bool_literals_in_conditional_expressions`, `avoid_catches_without_on_clauses`, `avoid_catching_errors`, `avoid_init_to_null`, `avoid_positional_boolean_parameters`, `avoid_print`, `avoid_private_typedef_functions`, `avoid_returning_this`, `avoid_setters_without_getters`, `avoid_types_as_parameter_names`, `avoid_void_async`, `conditional_uri_does_not_exist`, `depend_on_referenced_packages`, `implementation_imports`, `join_return_with_assignment`, `library_annotations`, `library_private_types_in_public_api`, `literal_only_boolean_expressions`, `no_literal_bool_comparisons`, `prefer_asserts_in_initializer_lists`, `prefer_const_declarations`, `prefer_constructors_over_static_methods`, `prefer_initializing_formals`, `prefer_interpolation_to_compose_strings`, `prefer_void_to_null`, `public_member_api_docs`, `recursive_getters`, `simple_directive_paths`, `type_annotate_public_apis`, `type_init_formals`, `unnecessary_getters_setters`, `unnecessary_overrides`, `unnecessary_parenthesis`, `unnecessary_this`, `use_enums`, `use_is_even_rather_than_modulo`, `use_setters_to_change_properties`, `use_string_buffers`, `use_to_and_as_if_applicable` and `valid_regexps`. `tests/names.txt` has examples.
- `avoid_types_as_parameter_names` looks for a type with the name of a type parameter, such as `T`, in every imported library. For a name with more than one letter it only knows the types of the same file and of `dart:core`, and names the rule. In a closure or a `catch`, a name in lower case counts as no type when it is not in the same file or in `dart:core`.
- `unnecessary_overrides` takes a type that an override leaves out from the superclass only when all supertypes that declare the member give it the same types. Otherwise it does not report the place and names the rule once.
- When a superclass is in another file, rasp trusts `@override`, also with a prefix such as `@core.override`. An annotated member that overrides nothing then counts as one that does.
- A `typedef` of another file for `void` or `Null` is not followed in `prefer_void_to_null`, and the rule is not named. `avoid_void_async` is named for an `async` function whose return type is not in the file. For `bool`, `avoid_positional_boolean_parameters` is named when the name of the type contains `bool`.
- Four rules are left out. `avoid_types_on_closure_parameters` and `omit_local_variable_types` need the type that the surrounding code expects or that the value has, almost at every place. `no_duplicate_case_values` needs the values of constants of other files and only works in files with a language version below 3.0. `unnecessary_this_alias` needs an experiment that Dart 3.14 does not turn on, so it never reports anything.

## Fixes

`rasp lint --fix` runs the fixes of `dart fix` when a Dart SDK is installed. Without an SDK it fixes the findings of 60 of the rules above itself, with the same edits. Only the fixes that `dart fix --apply` applies to many files at once are in it. The run works in rounds: a fix that overlaps another one, or lies between its edits, waits for the next round. The edits of `prefer_initializing_formals` are checked one by one, so other fixes may lie between them. Names are renamed when no other fix is left, and several names in one round. When a file still changes after 100 rounds, rasp names the file, writes nothing and leaves all its findings.

An edit that would split or join a line that a comment with `ignore:` covers is never made. Before rasp writes a file it reads the new text again. The text must parse, every comment must still be there, a comment with `ignore:` must still stand alone or behind code as before, and no fixed rule may report at the same place. Otherwise rasp looks for the edits that are wrong and leaves them out, so the other findings are still fixed. It reads a text at most 100 times for this, and leaves the findings that it could not check by then. A file with a syntax error stays as it is, and so does a file that `dart fix` takes for a generated one, such as `*.g.dart`. The byte order mark and the line endings stay.

The comparison runs `dart fix --apply --code=<rule>` and rasp on copies of the same package, for every rule and every package with a finding of that rule, then compares the files, and once more after `dart format`. For a package with a difference it also looks for errors that `dart analyze` did not report before.

```sh
cargo build --release -p rasp-dart --examples
python3 crates/rasp-dart/compare/fix.py corpus work
```

The corpus has 1,021 packages. For `constant_identifier_names` and `unnecessary_library_name` the 40 packages with the most findings were compared, and for these rules the 4 packages with the most findings: `always_put_required_named_parameters_first`, `always_use_package_imports`, `avoid_escaping_inner_quotes`, `avoid_final_parameters`, `avoid_multiple_declarations_per_line`, `combinators_ordering`, `directives_ordering`, `empty_container_bodies`, `leading_newlines_in_multiline_strings`, `prefer_const_declarations`, `prefer_final_in_for_each`, `prefer_final_locals`, `prefer_single_quotes`, `require_trailing_commas`, `sort_constructors_first`, `sort_unnamed_constructors_first`, `unnecessary_breaks`, `unnecessary_const_in_enum_constructor`, `unnecessary_library_directive`, `unnecessary_parenthesis`, `unnecessary_primary_constructor_body`, `unnecessary_raw_strings`, `unnecessary_type_name_in_constructor`, `use_raw_strings`. The columns count places in the changed files, and one place can hold several findings. "Same" also counts the uses of a renamed name. Both tools leave the names of fields, functions and top-level constants alone, and these are most of the findings of `constant_identifier_names` and `non_constant_identifier_names`.

| Rule                                            | Packages | Findings | Same    | Different | Only `dart fix` | Only rasp | After `dart format` |
| ----------------------------------------------- | -------- | -------- | ------- | --------- | --------------- | --------- | ------------------- |
| `always_put_required_named_parameters_first`    | 4        | 1,496    | 118     | 562       | 182             | 65        | 76                  |
| `always_use_package_imports`                    | 4        | 14,098   | 810     | 175       | 208             | 0         | 383                 |
| `avoid_escaping_inner_quotes`                   | 4        | 983      | 726     | 0         | 0               | 0         | 0                   |
| `avoid_final_parameters`                        | 4        | 1,346    | 914     | 0         | 0               | 2         | 2                   |
| `avoid_init_to_null`                            | 6        | 64       | 43      | 0         | 0               | 0         | 0                   |
| `avoid_multiple_declarations_per_line`          | 4        | 664      | 467     | 0         | 2               | 0         | 2                   |
| `avoid_relative_lib_imports`                    | 10       | 13       | 12      | 0         | 0               | 0         | 0                   |
| `avoid_return_types_on_setters`                 | 1        | 4        | 4       | 0         | 0               | 0         | 0                   |
| `avoid_single_cascade_in_expression_statements` | 5        | 8        | 8       | 0         | 0               | 0         | 0                   |
| `combinators_ordering`                          | 4        | 402      | 932     | 0         | 9               | 0         | 9                   |
| `constant_identifier_names`                     | 40       | 121,976  | 280     | 0         | 0               | 0         | 0                   |
| `curly_braces_in_flow_control_structures`       | 44       | 495      | 605     | 8         | 27              | 10        | 44                  |
| `dangling_library_doc_comments`                 | 14       | 136      | 34      | 0         | 0               | 0         | 0                   |
| `directives_ordering`                           | 4        | 1,318    | 1,587   | 6         | 378             | 0         | 384                 |
| `empty_constructor_bodies`                      | 2        | 2        | 2       | 0         | 0               | 0         | 0                   |
| `empty_container_bodies`                        | 4        | 268      | 268     | 0         | 0               | 0         | 0                   |
| `empty_statements`                              | 1        | 2        | 2       | 0         | 0               | 0         | 0                   |
| `leading_newlines_in_multiline_strings`         | 4        | 614      | 605     | 0         | 0               | 0         | 0                   |
| `no_leading_underscores_for_library_prefixes`   | 2        | 313      | 23,407  | 0         | 0               | 0         | 0                   |
| `no_leading_underscores_for_local_identifiers`  | 87       | 677      | 1,470   | 0         | 25              | 27        | 52                  |
| `non_constant_identifier_names`                 | 22       | 1,004    | 60      | 0         | 0               | 0         | 0                   |
| `prefer_adjacent_string_concatenation`          | 5        | 25       | 17      | 8         | 0               | 0         | 8                   |
| `prefer_conditional_assignment`                 | 11       | 27       | 43      | 0         | 1               | 0         | 1                   |
| `prefer_const_declarations`                     | 4        | 716      | 414     | 6         | 36              | 0         | 42                  |
| `prefer_final_in_for_each`                      | 3        | 1,820    | 1,795   | 0         | 0               | 0         | 0                   |
| `prefer_final_locals`                           | 4        | 9,668    | 7,922   | 2         | 13              | 0         | 15                  |
| `prefer_generic_function_type_aliases`          | 8        | 25       | 25      | 0         | 0               | 0         | 0                   |
| `prefer_if_null_operators`                      | 11       | 32       | 4       | 1         | 26              | 0         | 26                  |
| `prefer_initializing_formals`                   | 25       | 384      | 151     | 2         | 32              | 0         | 34                  |
| `prefer_is_not_operator`                        | 4        | 4        | 4       | 0         | 0               | 0         | 0                   |
| `prefer_single_quotes`                          | 4        | 308,928  | 5,931   | 0         | 0               | 0         | 0                   |
| `prefer_spread_collections`                     | 1        | 1        | 1       | 0         | 0               | 0         | 0                   |
| `require_trailing_commas`                       | 4        | 117,239  | 115,355 | 0         | 0               | 0         | 0                   |
| `slash_for_doc_comments`                        | 4        | 19       | 19      | 0         | 0               | 0         | 0                   |
| `sort_constructors_first`                       | 3        | 47,550   | 52,773  | 0         | 2               | 0         | 2                   |
| `sort_unnamed_constructors_first`               | 4        | 178      | 76      | 92        | 4               | 4         | 51                  |
| `unnecessary_brace_in_string_interps`           | 17       | 583      | 358     | 0         | 0               | 0         | 0                   |
| `unnecessary_breaks`                            | 4        | 2,447    | 2,443   | 0         | 4               | 0         | 4                   |
| `unnecessary_const`                             | 31       | 84       | 76      | 0         | 0               | 0         | 0                   |
| `unnecessary_const_in_enum_constructor`         | 4        | 84       | 84      | 0         | 0               | 0         | 0                   |
| `unnecessary_late`                              | 3        | 3        | 3       | 0         | 0               | 0         | 0                   |
| `unnecessary_library_directive`                 | 4        | 137      | 136     | 0         | 1               | 0         | 1                   |
| `unnecessary_library_name`                      | 40       | 204      | 198     | 0         | 6               | 0         | 6                   |
| `unnecessary_new`                               | 30       | 4,011    | 1,998   | 0         | 0               | 0         | 0                   |
| `unnecessary_null_in_if_null_operators`         | 1        | 2        | 1       | 0         | 0               | 0         | 0                   |
| `unnecessary_parenthesis`                       | 4        | 568      | 454     | 3         | 15              | 0         | 19                  |
| `unnecessary_primary_constructor_body`          | 1        | 1        | 1       | 0         | 0               | 0         | 0                   |
| `unnecessary_raw_strings`                       | 4        | 21,665   | 16,042  | 0         | 0               | 0         | 0                   |
| `unnecessary_string_escapes`                    | 11       | 96       | 49      | 0         | 0               | 0         | 0                   |
| `unnecessary_this`                              | 46       | 440      | 311     | 2         | 76              | 2         | 77                  |
| `unnecessary_type_name_in_constructor`          | 4        | 3,294    | 3,167   | 0         | 0               | 0         | 0                   |
| `unnecessary_underscores`                       | 26       | 151      | 116     | 0         | 1               | 0         | 1                   |
| `use_function_type_syntax_for_parameters`       | 6        | 13       | 9       | 0         | 0               | 0         | 0                   |
| `use_null_aware_elements`                       | 24       | 237      | 142     | 1         | 3               | 0         | 4                   |
| `use_raw_strings`                               | 4        | 632      | 443     | 0         | 0               | 0         | 0                   |
| `use_rethrow_when_possible`                     | 1        | 2        | 2       | 0         | 0               | 0         | 0                   |

In the packages with a difference, the files of rasp have no error that `dart analyze` did not report before, and a second run of rasp changed nothing. `avoid_empty_else`, `prefer_inlined_adds`, `type_init_formals` and `unnecessary_constructor_name` have no finding in the corpus. `tests/fixes.txt` has examples of them and of all other rules. Some of these examples differ from `dart fix` on purpose, because its result changes a value, does not compile or moves a comment away from its code. `dart fix` stopped with an error in 1 of the 4 packages of `sort_constructors_first` and in 1 of `prefer_final_in_for_each`. `lucide_icons_flutter` is not in the row of `unnecessary_const`: `dart fix` did not finish its 34,048 findings in 36 minutes.

### Rules without a fix

| Rule                                                                                                                                                                                                                                                                                                                                                                                    | Cause                                                                                        |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------- |
| `avoid_print`, `avoid_types_as_parameter_names`, `eol_at_end_of_file`, `hash_and_equals`, `library_annotations`, `unnecessary_getters_setters`, `use_string_in_part_of_directives`                                                                                                                                                                                                      | Their fixes exist only in the editor. `dart fix` does not apply them.                        |
| `empty_catches`                                                                                                                                                                                                                                                                                                                                                                         | The fix of `dart fix` removes the `catch` clause, and an exception then leaves the function. |
| `prefer_for_elements_to_map_fromiterable`                                                                                                                                                                                                                                                                                                                                               | The new map can have another type.                                                           |
| `always_declare_return_types`, `prefer_function_declarations_over_variables`, `prefer_typing_uninitialized_variables`, `type_annotate_public_apis`                                                                                                                                                                                                                                      | The fix writes types that rasp does not know.                                                |
| `avoid_bool_literals_in_conditional_expressions`, `avoid_private_typedef_functions`, `avoid_unused_constructor_parameters`, `avoid_void_async`, `flutter_style_todos`, `no_literal_bool_comparisons`, `prefer_if_elements_to_conditional_expressions`, `prefer_interpolation_to_compose_strings`, `prefer_void_to_null`, `simple_directive_paths`, `unnecessary_overrides`, `use_enums` | `dart fix` has a fix, and rasp does not have it yet.                                         |
| The other rules of the first table                                                                                                                                                                                                                                                                                                                                                      | `dart fix` has no fix.                                                                       |

### Findings that rasp leaves alone and `dart fix` changes

| Rule                                                                                                                                                        | Cause                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Every rule                                                                                                                                                  | `dart fix` deletes a comment inside the code that it replaces, or between `}` and `else`. rasp keeps the comment, and leaves the finding when the comment is inside the replaced code. A comment with `ignore:` covers a line that the fix would split or join, or whose code it would move, as in `while (b) print(1); // ignore: avoid_print`. The hidden message would come back.                                                                                                                                                                                                                                                                                                    |
| Every rule                                                                                                                                                  | `dart fix` joins two words, as in `return!(a is int)`, which becomes `returna is! int`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `always_put_required_named_parameters_first`, `combinators_ordering`                                                                                        | A comment stands before the first name, between two names or behind the last one, and would belong to another one afterwards.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `sort_constructors_first`, `sort_unnamed_constructors_first`                                                                                                | A comment would lose its code: a blank line separates it from the member, a doc comment stands behind other code, as in `int x = 0; /// Makes an A` on the line before the constructor, or it has an `ignore:`. The first part of the class has a comment that opens or closes a region, such as `// dart format off`, `// coverage:ignore-start` or `//#region`: a comment with `#region`, `#docregion`, `coverage:ignore-start`, `editor-fold` or `{{{`, one with a word such as `BEGIN` or `END` in capital letters, one that starts or ends with a word such as `start`, `end`, `begin`, `open` or `close`, or one that ends with `on` or `off`. Several members stand on one line. |
| `always_use_package_imports`                                                                                                                                | The imported file does not exist, or its path starts with `/`. Without `package_config.json` rasp takes the name of the package from its `pubspec.yaml`, but not in a workspace, and not for a file of another package.                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `avoid_empty_else`                                                                                                                                          | Another `else` follows, and would belong to the wrong `if`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `avoid_escaping_inner_quotes`, `prefer_single_quotes`, `unnecessary_raw_strings`, `use_raw_strings`                                                         | The string touches another string or a word, as in `''r'c'` or `return'\\'`, so the two would become something else. A raw string with several lines starts at another place when its first line is empty or has only spaces.                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `avoid_init_to_null`                                                                                                                                        | A `late` declaration has several variables, and another one can need `late`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `avoid_multiple_declarations_per_line`                                                                                                                      | A comment stands before the declaration, between the variables or behind the declaration, as in `double w = 1, h = 2; // in pixels`, and would belong to only one variable. The declaration has metadata, or it is the body of an `if` or a loop without braces.                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `avoid_relative_lib_imports`                                                                                                                                | The imported file does not exist, its path starts with `/`, or `package_config.json` does not list its package. Without `package_config.json` rasp takes the name of the package from its `pubspec.yaml`, but not in a workspace, and not for a file of another package.                                                                                                                                                                                                                                                                                                                                                                                                                |
| `avoid_single_cascade_in_expression_statements`                                                                                                             | The cascade covers an `await`, an operator or a conditional expression. `await a..b()` is not `await a.b()`. The target can be skipped, as in `a?.b..log()`: `a?.b.log()` does not call `log` when `a` is `null`. The target is the name of a type, and `int.toString()` does not compile. The target ends with `++` or `--`: `i++.toString()` does not parse.                                                                                                                                                                                                                                                                                                                          |
| `constant_identifier_names`, `non_constant_identifier_names`, `no_leading_underscores_for_library_prefixes`, `no_leading_underscores_for_local_identifiers` | The new name is a reserved word, not a name, or already used in the same place. The prefix of a library with parts, and the named field of a record type, are used in places that rasp does not see. `dart fix` writes `final int length = length;` and similar code that does not compile. A pattern uses the name as a shorthand, as in `Box(:_size) = box`, where it is also the name of the getter.                                                                                                                                                                                                                                                                                 |
| `directives_ordering`                                                                                                                                       | A comment or metadata belongs to one of the directives, or a directive of another kind stands between them. `dart fix` can delete such a comment.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `empty_container_bodies`, `unnecessary_primary_constructor_body`, `unnecessary_type_name_in_constructor`                                                    | A comment stands inside or directly before the removed code.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `prefer_conditional_assignment`, `prefer_if_null_operators`                                                                                                 | The checked expression runs code, so the number of calls would change. `prefer_if_null_operators` needs a local variable, a parameter, or a field or top-level variable that the same file declares. A getter, a field of another object and an element of a list stay. `prefer_conditional_assignment` also takes a field of such a variable, as in `a.b`, but not of a getter.                                                                                                                                                                                                                                                                                                        |
| `prefer_const_declarations`                                                                                                                                 | The value is not a literal, a name without a prefix or a `const` creation. rasp does not know if it is constant. A name that can be `dynamic` stays when the variable has a written type: `const List y = d;` does not compile when `d` is `5`. `late final` stays, because `late const` does not compile.                                                                                                                                                                                                                                                                                                                                                                              |
| `prefer_final_locals`                                                                                                                                       | The variable is a part of a pattern with `\|\|`. All sides must declare it in the same way, and `dart fix` changes only one. This is also so for cases that share a body, as in `case A(:var x): case B(:var x):`. The written type can be `null`, as in `int? a = 1`: Dart knows that `a` is not `null` afterwards, but not for a `final` variable, so `a.isEven` would not compile. rasp follows a `typedef` through the imports and exports, and leaves the variable when it does not find the type, for example a type of a package that is not installed.                                                                                                                          |
| `prefer_generic_function_type_aliases`, `use_function_type_syntax_for_parameters`                                                                           | A parameter has no type, is itself written in the old syntax, or has a default value or metadata that `dart fix` drops.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `prefer_if_null_operators`                                                                                                                                  | The expression gives a variable without a written type its type, which can change. This is also so for an element of a list, a set or a map, a field of a record, an argument, or the result of a function without a written type around the expression. An expression with a written type around it is fixed.                                                                                                                                                                                                                                                                                                                                                                          |
| `prefer_if_null_operators`                                                                                                                                  | The default can mean something else. In `price == null ? 0 : price` with a `double? price`, the `0` would become `0.0`. An untyped `[]` or `{}` and the result of a call would get another type. rasp fixes it when the default is a string, a boolean, a decimal number, a name or a literal with a written type, when the variable is an `int` or a `num`, or when the place of the whole expression has a written type.                                                                                                                                                                                                                                                              |
| `prefer_initializing_formals`                                                                                                                               | The parameter has a type that rasp cannot compare with the one of the field, code runs before the assignment, or the assignment is not a plain `=`. A comment about the assignment would stay at another one. The body of the constructor sets the field, and the class has a base class or a mixin, or can have subclasses. They could read the field before, or have a setter with the same name. A private or `final` class without subclasses in the file is fixed.                                                                                                                                                                                                                 |
| `prefer_inlined_adds`, `prefer_spread_collections`                                                                                                          | The list has no written type, so the added element can change it. The added list is `dynamic`, and its type is checked before the call. A comment stands between two calls or before the `]`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `slash_for_doc_comments`                                                                                                                                    | Code follows on the same line, and would become a part of the comment. A comment with several lines starts behind other code, and could be separated from its first line later. A line starts with text such as `**b** bold`, and would lose a character. A line without `*` has four more spaces than another one, and would lose them.                                                                                                                                                                                                                                                                                                                                                |
| `unnecessary_library_name`                                                                                                                                  | A part names the library with `part of name;`, and would lose it.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `unnecessary_null_in_if_null_operators`                                                                                                                     | The expression gives a variable, a list or a call its type, as in `[y ?? null]`, and the type could lose its `?`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `unnecessary_parenthesis`                                                                                                                                   | The code would mean something else without them or read badly: `-(-a)`, `(q?.y)?.x`, `(a)is int`, and `(a < b), c > d` in a list of arguments. In `f(i < (n), n > (m))` the code would become a call with type arguments. Before `[`, `(`, `!`, `.`, `?.` and `..` rasp only removes them around a name, a literal, `this`, a creation with `new` or `const`, a call or another access, so `(~v)[0]`, `(#x).hashCode` and `(throw 1).x` stay. Before `(` a field of another object stays too: `(d.foo)()` reads a getter, and `d.foo()` calls a method. Parentheses inside of the removed ones wait or stay.                                                                            |
| `unnecessary_this`                                                                                                                                          | The code would become a call with type arguments, as in `f(a < this.b, this.c > (d))`. The place has no finding in rasp, because the member belongs to an extended type of a library that rasp cannot fully read. The name means another variable without `this.`: `dart analyze` reports `if (o case int y) print(this.y);`, and `dart fix` then prints the other `y`.                                                                                                                                                                                                                                                                                                                 |
| `unnecessary_underscores`                                                                                                                                   | The variable is used. The variable is `late`, and its value would never be read.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `use_null_aware_elements`                                                                                                                                   | The key of a map entry is a getter, a `late` variable, a field that is not `const`, or a name that rasp does not find: `{if (a != null) id: a}` does not read `id` when `a` is `null`, and `{id: ?a}` does. The other side of a map entry uses the variable or can do something, so the order or the type would change. The pattern has a written type, as in `if (o case int z?) z`, which is also a test. The checked value is a getter or an element, which runs twice. A field without `!` in a collection without a written type stays too, because the type of the collection would change.                                                                                       |
| `empty_statements`, `unnecessary_breaks`, `unnecessary_library_directive`, `unnecessary_primary_constructor_body`                                           | A comment stands on the line before the removed code or behind it on the same line, and would then describe the code that follows.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `unnecessary_brace_in_string_interps`                                                                                                                       | A space or a line break stands inside the braces, as in `'${ x }'`. `dart fix` writes it into the text.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `use_rethrow_when_possible`                                                                                                                                 | The variable has a new value, belongs to an outer `catch`, or the `throw` is inside another function.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |

### Findings that rasp fixes in another way or `dart fix` leaves alone

| Rule                                              | Cause                                                                                                                                                                       |
| ------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Every rule                                        | `dart fix` stops after four passes. A long chain of `+` or many nested findings need more.                                                                                  |
| `curly_braces_in_flow_control_structures`         | The body of the statement is another `if`, `for` or `while` without braces. rasp puts braces around both.                                                                   |
| `empty_constructor_bodies`                        | rasp keeps the line break after `{}` and puts `;` at the end of the line before it. `dart fix` joins the next line to the `;`, also when it is a comment with `ignore:`.    |
| `leading_newlines_in_multiline_strings`           | rasp adds one line break. `dart fix` adds one in every pass when the string starts with spaces or an escape.                                                                |
| `no_leading_underscores_for_local_identifiers`    | A member that the class inherits from another file has the new name. rasp does not see the member. The body does not use it, or rasp would have left the name alone.        |
| `prefer_adjacent_string_concatenation`            | rasp writes a space after an empty string, as in `r''+'b'`. `dart fix` writes `r'''b'`, which does not compile.                                                             |
| `prefer_final_in_for_each`, `prefer_final_locals` | rasp writes `final` between metadata and the type. `dart fix` writes it before the metadata, up to four times, which does not compile, and drops it before a function type. |
| `unnecessary_this`                                | Two findings in `flutter_parsed_text`. `dart fix` finds nothing in the whole package.                                                                                       |
| `slash_for_doc_comments`                          | rasp keeps a `*/` at the end of a line inside of the comment. `dart fix` drops it.                                                                                          |
| `unnecessary_breaks`                              | rasp keeps the spaces at the start of the next line. `dart fix` drops them when a comment follows.                                                                          |

## Next

- Nothing is open for the formatter.
- The 41 rules named in the decisions leave out the places that need a type, a value or a member of another file. The rules that rasp does not check itself need the same. Both need a resolver for names and types.
