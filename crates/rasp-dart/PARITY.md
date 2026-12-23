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

| Files                             | After `pub get` | Before `pub get` |
| --------------------------------- | --------------- | ---------------- |
| Compared                          | 52,657          | 52,657           |
| Identical, stable in a second run | 52,650          | 52,631           |
| Syntax errors for both tools      | 6               | 6                |
| Different                         | 1               | 20               |

The one different file is the SDK bug below. "Before `pub get`" is a fresh clone: rasp formats it without `package_config.json` and is compared with `dart format` after `pub get`. The 19 other files are not errors of rasp. Their packages (`multi_dropdown`, `flutter_secure_storage`, `pub_updater`, `formz`) ask for `very_good_analysis` 10, and rasp takes its `trailing_commas` setting, while the comparison installs version 11.1 for every package.

The 5,411 inputs of the dart_style test suite are compared as well, at five settings: language version 2.19 with width 40, 3.6 with width 80, 3.7 with width 40, 3.10 with width 60 and preserved trailing commas, and 3.14 with width 40. `tests/dart_parity.rs` runs this comparison.

### Differences

| Files | Cause                                                                                                                                                                       |
| ----- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1     | The SDK binary indents a comment wrongly when it is before a cascade section that contains `!`. dart_style 3.1.14 from pub.dev gives the same output as rasp.               |
| 7     | Syntax errors. Both tools report them and leave the file alone.                                                                                                             |
| 15    | Templates in jaspr_cli whose `analysis_options.yaml` is not valid YAML. `dart format` stops with an exception. rasp names the invalid file and leaves the Dart files alone. |

The different file is `test/sentry_client_test.dart` of sentry 10.9.0. An example of the input:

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
- `dart format` can run for minutes on very deeply nested code. rasp stops at the time limit from `[limits]`, leaves the file as it was and reports it.
- The search for the best line breaks of a file may hold at most 256 MB of memory. A file that needs more is left as it was and reported. Deep nesting can reach the limit, and so can one call with more than about 5,000 arguments in the short style.
- `[limits] memory` applies to each file. rasp estimates what formatting needs from the number of bytes, tokens and comments and from how much indentation the output can get, and reports a file that needs more than the limit without formatting it.
- Without a `package_config.json`, `dart format` uses the newest style. rasp takes the language version from the SDK constraint in `pubspec.yaml`, which is the version `dart pub get` writes.
- When `package_config.json` is damaged or does not list the package, `dart format` uses the newest style. rasp takes the version from `pubspec.yaml` and names a damaged file. If `pubspec.yaml` has no SDK constraint, rasp reports the damaged file and leaves the Dart files alone.
- When a `package:` include in `analysis_options.yaml` cannot be resolved, `dart format` ignores the whole file. rasp keeps its other settings and names the include once. If that package itself sets `page_width` or `trailing_commas`, as `flame_lint` does, the output still changes after `dart pub get`.
- Code with more than 4,000 levels of nesting is left as it was and reported.
- `dart format` writes `a as int? ..b()` as `a as int?..b()`, which is a different program. rasp leaves the file as it was and reports it.
- A `// @dart=` comment with a version newer than 3.14 is reported. `dart format` uses the newest style for it.
- A folder given as a symbolic link into another package is formatted with the settings of the package that holds the files. `dart format` uses the settings of the package that holds the link.
- A few programs that no compiler accepts are read differently: a label named `await`, a guard that is a function, `<operator>` as a type parameter, two `!` or `?` in a row after a dot shorthand, and `await` outside an `async` function behind `? [x] :`.
- When `analysis_options.yaml` is not valid YAML, rasp reports that and leaves the Dart files alone. It does not guess the style.

A byte order mark is handled as in `dart format`: a file that is already formatted keeps it, and a file that changes loses it. `// dart format off` and `// dart format on` work from language version 3.7 on, as in dart_style. Older packages use the short style, where dart_style treats them as ordinary comments.

After each run rasp parses its output again and compares the tokens, the syntax tree and the comments with the input. If one of them differs, the file is left as it was.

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

`rasp lint` runs `dart analyze` when a Dart SDK is installed, because most of its findings need types. Without an SDK it used to check nothing. Now it runs the 55 rules below, which need only the syntax of a file, and prints a warning that the other rules did not run.

The files are those of the 1,021 pinned packages in `compare/packages.tsv`, with all 55 rules turned on and the options files of the packages themselves replaced, so no plugin of a package runs. A finding is the same when the rule, the line and the column are the same. The commands are:

```sh
python3 crates/rasp-dart/compare/corpus.py crates/rasp-dart/compare/packages.tsv corpus
cargo build --release -p rasp-dart --examples
python3 crates/rasp-dart/compare/lint.py corpus work
```

|                                                            |         |
| ---------------------------------------------------------- | ------- |
| Files                                                      | 52,657  |
| Files not compared, because both tools find a syntax error | 6       |
| Findings of `dart analyze` for these rules                 | 176,243 |
| Missing in rasp, in a file where rasp names the rule       | 1,576   |
| Missing in rasp without a word                             | 110     |
| Extra in rasp                                              | 0       |

The rules are also compared on the dart_style test inputs that have no syntax error, and on examples of every rule in `tests/fixtures/dart_lint`. Both run in `tests/dart_parity.rs`.

### Missing findings

| Findings | Rule          | Cause                                                                                                                                                                                                         |
| -------- | ------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 110      | `avoid_print` | Wrong in the reference. Flutter is not installed on the test machine, so `dart analyze` does not know `kDebugMode`. With a `package:flutter` that contains it, both tools accept `if (kDebugMode) print(1);`. |

rasp names a rule once per run when it meets a place that it cannot decide and that no `// ignore:` covers:

| Findings | Rule                                  | Cause                                                                                                             |
| -------- | ------------------------------------- | ----------------------------------------------------------------------------------------------------------------- |
| 1,395    | `avoid_print`                         | The file imports a package that is not installed, and that package can contain a `print` of its own.              |
| 99       | `unnecessary_this`                    | The member comes from a superclass or an extended type. An import can hide such a name.                           |
| 78       | `type_init_formals`                   | One of the two types comes from another file, or the type is that of a parameter of a superclass in another file. |
| 3        | `library_private_types_in_public_api` | The type is that of a parameter of a superclass in another part of the library.                                   |
| 1        | `prefer_initializing_formals`         | The type of the parameter comes from another file and can be `dynamic`.                                           |

### Rules

| Rule                                            | Findings | Missing | Named as not checked |
| ----------------------------------------------- | -------- | ------- | -------------------- |
| `constant_identifier_names`                     | 122,141  | 0       | 0                    |
| `unnecessary_const`                             | 34,132   | 0       | 0                    |
| `avoid_print`                                   | 8,181    | 110     | 1,395                |
| `unnecessary_new`                               | 4,011    | 0       | 0                    |
| `unintended_html_in_doc_comment`                | 1,012    | 0       | 0                    |
| `non_constant_identifier_names`                 | 1,004    | 0       | 0                    |
| `no_leading_underscores_for_local_identifiers`  | 677      | 0       | 0                    |
| `library_private_types_in_public_api`           | 605      | 0       | 3                    |
| `unnecessary_brace_in_string_interps`           | 583      | 0       | 0                    |
| `unnecessary_this`                              | 539      | 0       | 99                   |
| `curly_braces_in_flow_control_structures`       | 495      | 0       | 0                    |
| `prefer_initializing_formals`                   | 385      | 0       | 1                    |
| `no_leading_underscores_for_library_prefixes`   | 313      | 0       | 0                    |
| `no_wildcard_variable_uses`                     | 309      | 0       | 0                    |
| `unnecessary_library_name`                      | 299      | 0       | 0                    |
| `use_null_aware_elements`                       | 237      | 0       | 0                    |
| `unnecessary_underscores`                       | 151      | 0       | 0                    |
| `prefer_function_declarations_over_variables`   | 140      | 0       | 0                    |
| `dangling_library_doc_comments`                 | 136      | 0       | 0                    |
| `use_string_in_part_of_directives`              | 129      | 0       | 0                    |
| `unnecessary_string_escapes`                    | 96       | 0       | 0                    |
| `unnecessary_getters_setters`                   | 87       | 0       | 0                    |
| `type_init_formals`                             | 78       | 0       | 78                   |
| `file_names`                                    | 76       | 0       | 0                    |
| `hash_and_equals`                               | 73       | 0       | 0                    |
| `avoid_init_to_null`                            | 64       | 0       | 0                    |
| `camel_case_types`                              | 62       | 0       | 0                    |
| `prefer_if_null_operators`                      | 32       | 0       | 0                    |
| `prefer_conditional_assignment`                 | 27       | 0       | 0                    |
| `prefer_adjacent_string_concatenation`          | 25       | 0       | 0                    |
| `prefer_generic_function_type_aliases`          | 25       | 0       | 0                    |
| `prefer_typing_uninitialized_variables`         | 24       | 0       | 0                    |
| `slash_for_doc_comments`                        | 19       | 0       | 0                    |
| `avoid_relative_lib_imports`                    | 13       | 0       | 0                    |
| `use_function_type_syntax_for_parameters`       | 13       | 0       | 0                    |
| `avoid_single_cascade_in_expression_statements` | 8        | 0       | 0                    |
| `library_prefixes`                              | 8        | 0       | 0                    |
| `avoid_shadowing_type_parameters`               | 5        | 0       | 0                    |
| `camel_case_extensions`                         | 5        | 0       | 0                    |
| `avoid_return_types_on_setters`                 | 4        | 0       | 0                    |
| `prefer_is_not_operator`                        | 4        | 0       | 0                    |
| `unnecessary_late`                              | 3        | 0       | 0                    |
| `empty_constructor_bodies`                      | 2        | 0       | 0                    |
| `empty_statements`                              | 2        | 0       | 0                    |
| `provide_deprecation_message`                   | 2        | 0       | 0                    |
| `unnecessary_null_in_if_null_operators`         | 2        | 0       | 0                    |
| `use_rethrow_when_possible`                     | 2        | 0       | 0                    |
| `control_flow_in_finally`                       | 1        | 0       | 0                    |
| `empty_catches`                                 | 1        | 0       | 0                    |
| `prefer_spread_collections`                     | 1        | 0       | 0                    |
| `avoid_empty_else`                              | 0        | 0       | 0                    |
| `prefer_for_elements_to_map_fromiterable`       | 0        | 0       | 0                    |
| `prefer_inlined_adds`                           | 0        | 0       | 0                    |
| `recursive_getters`                             | 0        | 0       | 0                    |
| `unnecessary_constructor_name`                  | 0        | 0       | 0                    |

### Rules of the recommended set that rasp does not check itself

They need the types or values of expressions, the members of a superclass, `pubspec.yaml`, or all files of a library. `valid_regexps` needs a parser for the regular expressions of Dart. The rules: `annotate_overrides`, `avoid_function_literals_in_foreach_calls`, `avoid_renaming_method_parameters`, `avoid_returning_null_for_void`, `avoid_types_as_parameter_names`, `avoid_unnecessary_containers`, `avoid_web_libraries_in_flutter`, `await_only_futures`, `collection_methods_unrelated_type`, `depend_on_referenced_packages`, `exhaustive_cases`, `implementation_imports`, `implicit_call_tearoffs`, `invalid_runtime_check_with_js_interop_types`, `library_annotations`, `no_duplicate_case_values`, `no_logic_in_create_state`, `null_check_on_nullable_type_parameter`, `null_closures`, `overridden_fields`, `package_names`, `prefer_collection_literals`, `prefer_const_constructors_in_immutables`, `prefer_contains`, `prefer_final_fields`, `prefer_interpolation_to_compose_strings`, `prefer_is_empty`, `prefer_is_not_empty`, `prefer_iterable_wheretype`, `prefer_null_aware_operators`, `secure_pubspec_urls`, `sized_box_for_whitespace`, `sort_child_properties_last`, `strict_top_level_inference`, `type_literal_in_constant_pattern`, `unnecessary_null_aware_assignments`, `unnecessary_nullable_for_final_variable_declarations`, `unnecessary_overrides`, `unnecessary_string_interpolations`, `unnecessary_to_list_in_spreads`, `unrelated_type_equality_checks`, `use_build_context_synchronously`, `use_full_hex_values_for_flutter_colors`, `use_key_in_widget_constructors`, `use_super_parameters`, `valid_regexps`, `void_checks`.

### Decisions

- `linter: rules:`, `analyzer: errors:`, `analyzer: exclude:`, `include:`, `// ignore:` and `// ignore_for_file:` work as in `dart analyze`.
- An `include:` of a well-known lint package works before `pub get`. `compare/lint_sets.py` reads every stable version of `dart_flutter_team_lints`, `effective_dart`, `flame_lint`, `flint`, `flutter_lints`, `leancode_lint`, `lint`, `lints`, `pedantic`, `pedantic_mono`, `serverpod_lints`, `supabase_lints` and `very_good_analysis` from pub.dev and writes the rules that rasp has with their severities, the excluded files, the includes and the formatter options to `src/lint/sets.json`. A set whose version is newer than that list is not found, and the run says so. The version comes from `pubspec.lock` when that file fits `pubspec.yaml`, `pubspec_overrides.yaml`, the members of a pub workspace and the `path` dependencies. Like pub, rasp looks only at the project that the file belongs to and not at a `pubspec.yaml` further up. A set that this project does not need is not found. One case cannot be seen: a lock file does not say that only a member of a workspace listed a package, so a set that such a member no longer lists counts until the next `pub get`. The version of a set that a lock file took from the mirror `pub.flutter-io.cn` counts as not known, because `pub get` can choose another one when `PUB_HOSTED_URL` does not name that mirror. Without such a lock file, rasp tries every version that the constraint allows, also of the sets that a set includes, and uses one version of a package for the whole project, as pub does. A rule on which these versions differ is not checked, and the run names it once. The same holds for a file that only some versions exclude. After 256 combinations rasp stops and names every rule that these sets can turn on. The list has the files in `lib` itself, without `analysis_options.<n>.yaml` of `pedantic` 1.8.0 and without the files in folders below `lib`. An include that no allowed version has is named and left out. If the versions give a rule different severities, rasp takes the lowest one.
- The included files of other packages need `pub get`, unless the package has a `path` in `pubspec.yaml`. The run names them once and says whether to run `dart pub get` or to add the package to `pubspec.yaml` first. After `pub get`, a set that is not a dependency is not found, as in `dart analyze`.
- A nested package without its own `analysis_options.yaml` uses the one of a parent folder. If its own packages do not contain the lint sets of that file, rasp takes them from the project of that folder, as `dart analyze` does when it starts there. If both have a different version, `dart analyze` gives different findings in the two folders. rasp does not check the rules on which the versions differ, and names them once.
- A package with a `package_config.json` in a parent folder that does not list it uses the language version of that folder, as in `dart format`. Run `dart pub get` in the package itself.
- A file with a syntax error gives one `dart/syntax_error` finding. `dart analyze` often gives several.
- In `Name x = null` a `Name` from another file can be a `typedef` of a type that takes `null`. rasp does not report such a place for `avoid_init_to_null` and names the rule once.
- `avoid_print` accepts a `print` of the library or of a library that it imports, through any number of exports and parts, also in packages. When an imported package is not installed, rasp looks it up in a list of 949 packages that export no `print` (made from one version of each package). If the package is not on it, or comes from git, a folder or another host, rasp does not report the call and says once that the rule was not checked everywhere. `cargo run --release -p rasp-dart --example without_print corpus` prints the list, with the names of `dart:core` that a package declares itself.
- In an extension, `this.name` can mean a member of the extended type that has the same name as a member of the extension. rasp knows the members of the types of `dart:core` and of classes in the same file (`compare/core_members.dart` writes the list). For other types, and when an import declares a type with the name of one of `dart:core`, it does not report the place and names the rule once.
- `print` called with the prefix of a library that exports `dart:core` gives no `avoid_print` finding.
- A parameter `super.name` without a type gives no `library_private_types_in_public_api` finding when the superclass is in another library. The constructor of the superclass takes the private type itself, so `dart analyze` and rasp report it there. rasp does not name the rule for these places, because every Flutter widget has one.
- `type_init_formals`, `unnecessary_getters_setters` and `prefer_initializing_formals` compare two types. A name from another file can be a `typedef`, so rasp cannot know whether two different names mean the same type. It does not report such a place and names the rule once. It follows the type definitions of the same file. `prefer_initializing_formals` also names the rule for a value that Dart may turn into a function when it is assigned: an instance of a class with a `call` method, and a generic function.
- A constructor of a type with `@internal` can take private types, as in `dart analyze`. rasp takes every annotation with that name for the one of `package:meta`, unless the file declares the name itself.

## Next

- Nothing is open for the formatter or for the rules that need only the syntax of a file. The rules listed above need a resolver for names and types.
