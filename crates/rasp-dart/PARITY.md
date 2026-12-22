# Dart parity

Updated: 2026-12-22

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
| Identical, stable in a second run | 52,650          | 51,933           |
| Syntax errors for both tools      | 6               | 6                |
| Different                         | 1               | 718              |

The one different file is the SDK bug below. "Before `pub get`" is a fresh clone: rasp formats it without `package_config.json` and is compared with `dart format` after `pub get`. The 717 other files belong to 11 packages that take `trailing_commas` or `page_width` from a lint package, such as `flame_lint`, which is not there before `pub get`.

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

Wall time on the same files, 4 cores, no other work on the machine. rasp-dart runs on one thread here. `rasp fmt` uses all cores.

| Files                                | `dart format` | rasp-dart |
| ------------------------------------ | ------------- | --------- |
| Flutter framework, 2,899 files       | 34.4 s        | 8.4 s     |
| pub.dev packages p to r, 3,005 files | 31.5 s        | 10.2 s    |

### Size

The formatter adds 0.95 MB to a stripped release binary that already contains the JSON, YAML, URL and regex crates. The lint rules add 0.14 MB.

## Lints

`rasp lint` runs `dart analyze` when a Dart SDK is installed, because most of its findings need types. Without an SDK it used to check nothing. Now it runs the 55 rules below, which need only the syntax of a file, and prints a warning that the other rules did not run.

The files are the same 32,872 files, with all rules of `package:flutter_lints` 6.0.0 and `package:lints` 6.1.0 turned on. A finding is the same when the rule, the line and the column are the same.

|                                                       |        |
| ----------------------------------------------------- | ------ |
| Files compared                                        | 32,855 |
| Findings of `dart analyze` for these rules            | 21,964 |
| Missing in rasp                                       | 70     |
| Extra in rasp                                         | 0      |
| Files not compared (syntax errors or invalid options) | 17     |

The rules are also compared on the dart_style test inputs that have no syntax error, and on examples of every rule in `tests/fixtures/dart_lint`. Both run in `tests/dart_parity.rs`.

### Second set of packages

After the work on the first set was complete, both parts were compared on 117 other pub.dev packages with 10,375 files that had not been used before.

| Check            | Result                                                                                  |
| ---------------- | --------------------------------------------------------------------------------------- |
| Formatter        | 10,311 files identical, 64 files with syntax errors that both tools reject, 0 different |
| Lints, first run | 23 missing and 20 extra findings besides the causes below                               |
| Lints now        | 16,766 findings, 31 missing (causes below), 0 extra                                     |

Three causes were real errors and are fixed, each with an example in `tests/fixtures/dart_lint`: `file_names` judges a part file by the name of its library (22), `unnecessary_getters_setters` accepts a setter whose parameter is `_` (1), and `unintended_html_in_doc_comment` reports `<input/range>` (1). The other extra findings came from the comparison program, which ignored rules that a project turns off.

### Missing findings

The first number is for the first set, the second number for the second set.

| Findings | Rule                | Cause                                                                                                                                                                                        |
| -------- | ------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 25 / 22  | `unnecessary_this`  | The member comes from a superclass or an extended type. An import can hide such a name, so rasp reports only members that the class itself declares, and those of `Object`.                  |
| 21 / 4   | `type_init_formals` | The type is that of a parameter in a superclass in another file.                                                                                                                             |
| 17 / 5   | `type_init_formals` | Wrong in the reference. Flutter and some other packages are not installed on the test machine, so `dart analyze` does not know the types and takes `Widget` and `Widget?` for the same type. |
| 7 / 0    | `avoid_print`       | Same cause: `dart analyze` does not know `kDebugMode` without Flutter. With a `package:flutter` that contains it, both tools accept `if (kDebugMode) print(1);`.                             |

### Rules

| Rule                                            | Findings | Missing |
| ----------------------------------------------- | -------- | ------- |
| `constant_identifier_names`                     | 10374    | 0       |
| `avoid_print`                                   | 3862     | 7       |
| `non_constant_identifier_names`                 | 2053     | 0       |
| `use_null_aware_elements`                       | 750      | 0       |
| `use_function_type_syntax_for_parameters`       | 509      | 0       |
| `prefer_initializing_formals`                   | 425      | 0       |
| `no_leading_underscores_for_local_identifiers`  | 407      | 0       |
| `library_private_types_in_public_api`           | 379      | 0       |
| `unnecessary_new`                               | 377      | 0       |
| `unnecessary_this`                              | 377      | 25      |
| `use_string_in_part_of_directives`              | 355      | 0       |
| `no_wildcard_variable_uses`                     | 313      | 0       |
| `unnecessary_library_name`                      | 289      | 0       |
| `unintended_html_in_doc_comment`                | 212      | 0       |
| `prefer_function_declarations_over_variables`   | 137      | 0       |
| `curly_braces_in_flow_control_structures`       | 114      | 0       |
| `prefer_typing_uninitialized_variables`         | 109      | 0       |
| `library_prefixes`                              | 99       | 0       |
| `camel_case_types`                              | 78       | 0       |
| `unnecessary_underscores`                       | 70       | 0       |
| `prefer_generic_function_type_aliases`          | 63       | 0       |
| `unnecessary_const`                             | 56       | 0       |
| `unnecessary_brace_in_string_interps`           | 48       | 0       |
| `prefer_if_null_operators`                      | 47       | 0       |
| `dangling_library_doc_comments`                 | 46       | 0       |
| `type_init_formals`                             | 41       | 38      |
| `file_names`                                    | 36       | 0       |
| `avoid_init_to_null`                            | 35       | 0       |
| `avoid_single_cascade_in_expression_statements` | 32       | 0       |
| `unnecessary_string_escapes`                    | 32       | 0       |
| `prefer_conditional_assignment`                 | 25       | 0       |
| `avoid_shadowing_type_parameters`               | 24       | 0       |
| `slash_for_doc_comments`                        | 19       | 0       |
| `avoid_return_types_on_setters`                 | 18       | 0       |
| `unnecessary_null_in_if_null_operators`         | 16       | 0       |
| `hash_and_equals`                               | 14       | 0       |
| `no_leading_underscores_for_library_prefixes`   | 13       | 0       |
| `empty_constructor_bodies`                      | 11       | 0       |
| `provide_deprecation_message`                   | 11       | 0       |
| `recursive_getters`                             | 10       | 0       |
| `unnecessary_constructor_name`                  | 9        | 0       |
| `camel_case_extensions`                         | 8        | 0       |
| `prefer_spread_collections`                     | 8        | 0       |
| `prefer_adjacent_string_concatenation`          | 7        | 0       |
| `empty_statements`                              | 6        | 0       |
| `prefer_inlined_adds`                           | 6        | 0       |
| `control_flow_in_finally`                       | 5        | 0       |
| `empty_catches`                                 | 5        | 0       |
| `prefer_for_elements_to_map_fromiterable`       | 5        | 0       |
| `unnecessary_getters_setters`                   | 5        | 0       |
| `unnecessary_late`                              | 5        | 0       |
| `avoid_relative_lib_imports`                    | 3        | 0       |
| `prefer_is_not_operator`                        | 3        | 0       |
| `use_rethrow_when_possible`                     | 2        | 0       |
| `avoid_empty_else`                              | 1        | 0       |

### Rules of the recommended set that rasp does not check itself

They need the types or values of expressions, the members of a superclass, `pubspec.yaml`, or all files of a library. `valid_regexps` needs a parser for the regular expressions of Dart. The rules: `annotate_overrides`, `avoid_function_literals_in_foreach_calls`, `avoid_renaming_method_parameters`, `avoid_returning_null_for_void`, `avoid_types_as_parameter_names`, `avoid_unnecessary_containers`, `avoid_web_libraries_in_flutter`, `await_only_futures`, `collection_methods_unrelated_type`, `depend_on_referenced_packages`, `exhaustive_cases`, `implementation_imports`, `implicit_call_tearoffs`, `invalid_runtime_check_with_js_interop_types`, `library_annotations`, `no_duplicate_case_values`, `no_logic_in_create_state`, `null_check_on_nullable_type_parameter`, `null_closures`, `overridden_fields`, `package_names`, `prefer_collection_literals`, `prefer_const_constructors_in_immutables`, `prefer_contains`, `prefer_final_fields`, `prefer_interpolation_to_compose_strings`, `prefer_is_empty`, `prefer_is_not_empty`, `prefer_iterable_wheretype`, `prefer_null_aware_operators`, `secure_pubspec_urls`, `sized_box_for_whitespace`, `sort_child_properties_last`, `strict_top_level_inference`, `type_literal_in_constant_pattern`, `unnecessary_null_aware_assignments`, `unnecessary_nullable_for_final_variable_declarations`, `unnecessary_overrides`, `unnecessary_string_interpolations`, `unnecessary_to_list_in_spreads`, `unrelated_type_equality_checks`, `use_build_context_synchronously`, `use_full_hex_values_for_flutter_colors`, `use_key_in_widget_constructors`, `use_super_parameters`, `valid_regexps`, `void_checks`.

### Decisions

- `linter: rules:`, `analyzer: errors:`, `analyzer: exclude:`, `include:`, `// ignore:` and `// ignore_for_file:` work as in `dart analyze`.
- An `include:` of a well-known lint package works before `pub get`. rasp knows every stable version of `dart_flutter_team_lints`, `effective_dart`, `flame_lint`, `flint`, `flutter_lints`, `leancode_lint`, `lint`, `lints`, `pedantic`, `pedantic_mono`, `serverpod_lints`, `supabase_lints` and `very_good_analysis`, with their rules and formatter options. It takes the version from `pubspec.lock`, else every version that the constraint in `pubspec.yaml` allows. A rule on which these versions differ is not checked, and the run names it once. The lists are generated by `compare/lint_sets.py`.
- The included files of other packages need `pub get`. The run names them once.
- A file with a syntax error gives one `dart/syntax_error` finding. `dart analyze` often gives several.
- A default value of a wrong type, such as `Unknown x = null` where the type `Unknown` does not exist, gives no `avoid_init_to_null` finding.
- `avoid_print` accepts a `print` of the library or of a library that it imports, through any number of exports and parts, also in packages. When an imported package is not installed and is not on the list of 952 packages without a `print`, rasp does not report the call and says once that the rule was not checked everywhere. The list is generated by the example `without_print`.
- In an extension, `this.name` can mean a member of the extended type that has the same name as a member of the extension. rasp then stays silent.

## Next

- Nothing is open for the formatter or for the rules that need only the syntax of a file. The rules listed above need a resolver for names and types.
