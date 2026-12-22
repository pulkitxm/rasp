# Parity with swift-format and SwiftLint

Updated: 2026-12-22

## Reference tools

| Tool         | Version | Where the binary comes from                                                          |
| ------------ | ------- | ------------------------------------------------------------------------------------ |
| swift-format | 6.4.4   | the official `swift:6.4.4-noble` container image                                     |
| SwiftLint    | 0.65.1  | nixpkgs binary cache, which repackages the `swiftlint_linux_amd64.zip` release asset |

The Rust code is a port of the `swift-6.4.2-RELEASE` source of swift-format and swift-syntax. The 6.4.4 binary is the judge.

## Test files

| Corpus                                                                                     | Swift files |
| ------------------------------------------------------------------------------------------ | ----------- |
| Source release of Swift 6.1.3: 38 swiftlang and apple repositories at their release pins   | 26,968      |
| 269 released npm packages that carry Swift sources, such as Expo, Capacitor and lottie-ios | 5,049       |

Files keep the `.swift-format` and `.swiftlint.yml` files that come with them. GitHub is not reachable for other repositories from the machine that does this work, so pinned releases from package registries stand in for clones.

## Formatter

State: complete. It is not wired into the commands of rasp yet; that follows once the lint rules are done.

32,016 files, each with the `.swift-format` file that applies to it, one pass of the official tool against one pass of this crate:

| Result                                                 | Files  |
| ------------------------------------------------------ | ------ |
| Compared                                               | 32,016 |
| Byte-identical                                         | 25,037 |
| Refused by both tools (mostly invalid code on purpose) | 6,882  |
| Different, each one a bug of swift-format listed below | 69     |
| Refused here, because swift-format writes broken code  | 28     |
| Not explained                                          | 0      |

The same comparison on 12,606 files (everything except the `swift` repository) with three other configurations that turn on more rules and change the layout options:

| Configuration                                                        | Identical | Refused by both | Bugs of swift-format |
| -------------------------------------------------------------------- | --------- | --------------- | -------------------- |
| 120 columns, 4 spaces, one argument per line                         | 12,572    | 11              | 23                   |
| 80 columns, tabs, existing line breaks ignored, all strings reflowed | 9,794     | 12              | 2,800                |
| 60 columns, 3 spaces, no trailing commas, long strings reflowed      | 12,527    | 11              | 68                   |

2,706 files of the second row differ because swift-format removes their blank lines (bug 8).

A second run changes nothing in any file that this crate formats: `format` repeats the pass until the text is stable. swift-format itself is unstable on 53 files of the first comparison. There this crate writes the stable text, which is the result of the second official run in 47 of them; the other files also have one of the bugs below.

### Bugs of swift-format 6.4.4

This crate differs on purpose in these cases. The counts are files of the first comparison by main cause.

| #   | Files | What swift-format does                                                                                         | Example                                                        | What this crate does                  |
| --- | ----- | -------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------- | ------------------------------------- |
| 1   | 28    | Rules delete comments: merged duplicate imports, `fallthrough` cases, parentheses around conditions            | `case 1: // note` followed by `fallthrough`                    | Skips that rule in the file           |
| 2   | 26    | Glues words of attributes and generic clauses together, so the code does not parse any more                    | `reversewhere`, `Collectionwhere`, `notEscapingself`           | Writes a space                        |
| 3   | 15    | Writes `A< >` as `A<>`, which is an operator                                                                   | `Outer< >.self` becomes `Outer<>.self`                         | Writes `A< >`                         |
| 4   | 15    | Leaves a space between `.` and a comment, so the code does not parse any more                                  | `print(a . /*note*/b)` becomes `print(a. /*note*/b)`           | Leaves the file as it is and says why |
| 5   | 6     | Moves lines of a multi-line interpolation left of the string around them, which is an error                    | `\(` and `)` on different lines of a `"""` string              | Moves the lines with the string       |
| 6   | 3     | Removes a semicolon or parentheses that the code needs                                                         | `return;` and then `g()` becomes `return` with the value `g()` | Keeps them                            |
| 7   | 3     | Breaks a line before an operator, which gives the operator another meaning                                     | `...x` at the start of a line                                  | Leaves the file as it is and says why |
| 8   | 0     | Removes blank lines with spaces when `respectsExistingLineBreaks` is off and `indentBlankLines` is on          | the second run removes the blank lines of the first run        | Keeps them                            |
| 9   | 0     | Adds one more `\` line to a long string on every run with `reflowMultilineStringLiterals: onlyLinesOverLength` | a line longer than the limit that ends with `\`                | Does not add the line                 |
| 10  | 0     | Joins `#if` or `#endif` to the line before or after it when `respectsExistingLineBreaks` is off                | `#endif@available(...)`                                        | Leaves the file as it is and says why |

The one file left is a test file with a byte order mark that swift-format drops or keeps depending on whether anything else changes; this crate gives the same result over the whole run. The comments and the code of every file are compared before and after, so a case that is not in this list leaves the file as it is too.

### Speed and size

4,971 files with 672,258 lines, on the same machine:

| Tool                                 | Time   |
| ------------------------------------ | ------ |
| swift-format 6.4.4, one thread       | 59.9 s |
| swift-format 6.4.4 with 4 threads    | 18.7 s |
| This crate, one thread, one pass     | 13.5 s |
| This crate, one thread, until stable | 22.1 s |

A small program with only the formatter is 1.2 MB; an empty Rust program is 0.3 MB. So the formatter adds about 0.9 MB.

## Linter

State: all default rules are finished. The engine is finished: configuration files (nested, parent and child), `swiftlint:` comments, reports and fixes. The opt-in rules follow in three groups at the same time. Fixes repeat until a second run changes nothing.

Findings are compared as a set of rule, line, column, severity and message, with the default options of every rule, on 13,082 files (the packages and the projects without the `swift` repository) and on 12,037 files of the `swift` repository. Files that the parser here refuses are left out: they do not compile. Fixes are compared byte for byte on the files with findings of the first set.

562,474 official findings, 562,318 the same here, 156 only official, 37 only here. Every difference is a bug of SwiftLint listed below.

### Default rules: 102 of 102

| Rule                                    | Official findings | Same here | Only official | Only here | Files fixed | Fixed differently |
| --------------------------------------- | ----------------: | --------: | ------------: | --------: | ----------: | ----------------: |
| identifier_name                         |           138,850 |   138,822 |            28 |        28 |             |                   |
| line_length                             |           108,146 |   108,146 |             0 |         0 |             |                   |
| trailing_whitespace                     |            50,958 |    50,958 |             0 |         0 |       3,030 |                 0 |
| comma                                   |            46,335 |    46,335 |             0 |         0 |         402 |                 1 |
| colon                                   |            26,866 |    26,866 |             0 |         0 |       1,224 |                 0 |
| trailing_comma                          |            20,935 |    20,935 |             0 |         0 |       1,897 |                 0 |
| type_name                               |            20,828 |    20,828 |             0 |         0 |             |                   |
| comment_spacing                         |            16,502 |    16,502 |             0 |         0 |       4,593 |                 0 |
| switch_case_alignment                   |             8,223 |     8,223 |             0 |         0 |             |                   |
| implicit_optional_initialization        |             7,638 |     7,638 |             0 |         0 |         767 |                 1 |
| vertical_whitespace                     |             7,283 |     7,277 |             6 |         6 |       1,197 |                 0 |
| trailing_semicolon                      |             5,463 |     5,463 |             0 |         0 |         296 |                 0 |
| todo                                    |             5,427 |     5,427 |             0 |         0 |             |                   |
| function_name_whitespace                |             5,191 |     5,191 |             0 |         0 |         482 |                 0 |
| nesting                                 |             4,827 |     4,827 |             0 |         0 |             |                   |
| syntactic_sugar                         |             4,603 |     4,603 |             0 |         0 |         316 |                 9 |
| opening_brace                           |             4,579 |     4,579 |             0 |         0 |       1,013 |                 0 |
| function_body_length                    |             3,878 |     3,878 |             0 |         0 |             |                   |
| force_cast                              |             3,372 |     3,372 |             0 |         0 |             |                   |
| redundant_discardable_let               |             3,072 |     3,072 |             0 |         0 |         111 |                 0 |
| unneeded_synthesized_initializer        |             2,523 |     2,523 |             0 |         0 |         162 |                35 |
| force_try                               |             2,274 |     2,274 |             0 |         0 |             |                   |
| cyclomatic_complexity                   |             2,239 |     2,239 |             0 |         0 |             |                   |
| void_return                             |             2,151 |     2,151 |             0 |         0 |         143 |                 0 |
| file_length                             |             2,112 |     2,112 |             0 |         0 |             |                   |
| trailing_newline                        |             2,034 |     2,034 |             0 |         0 |         476 |                 0 |
| control_statement                       |             2,014 |     2,014 |             0 |         0 |         306 |                 3 |
| large_tuple                             |             1,865 |     1,865 |             0 |         0 |             |                   |
| unused_closure_parameter                |             1,650 |     1,649 |             1 |         0 |         268 |                 1 |
| private_over_fileprivate                |             1,522 |     1,522 |             0 |         0 |         553 |                 1 |
| redundant_void_return                   |             1,505 |     1,385 |           120 |         0 |         417 |                 1 |
| orphaned_doc_comment                    |             1,272 |     1,272 |             0 |         0 |             |                   |
| unused_setter_value                     |             1,152 |     1,152 |             0 |         0 |             |                   |
| type_body_length                        |             1,122 |     1,122 |             0 |         0 |             |                   |
| closure_parameter_position              |             1,072 |     1,072 |             0 |         0 |             |                   |
| implicit_getter                         |               877 |       877 |             0 |         0 |             |                   |
| function_parameter_count                |               762 |       762 |             0 |         0 |             |                   |
| duplicate_imports                       |               524 |       524 |             0 |         0 |          82 |                29 |
| deployment_target                       |               436 |       436 |             0 |         0 |             |                   |
| vertical_parameter_alignment            |               399 |       399 |             0 |         0 |             |                   |
| for_where                               |               397 |       397 |             0 |         0 |             |                   |
| non_optional_string_data_conversion     |               387 |       387 |             0 |         0 |             |                   |
| leading_whitespace                      |               378 |       378 |             0 |         0 |          39 |                 0 |
| empty_enum_arguments                    |               372 |       372 |             0 |         0 |         106 |                 1 |
| no_fallthrough_only                     |               341 |       341 |             0 |         0 |             |                   |
| return_arrow_whitespace                 |               336 |       336 |             0 |         0 |          38 |                 0 |
| shorthand_operator                      |               326 |       326 |             0 |         0 |             |                   |
| static_over_final_class                 |               314 |       314 |             0 |         0 |             |                   |
| xctfail_message                         |               298 |       298 |             0 |         0 |             |                   |
| optional_data_string_conversion         |               289 |       289 |             0 |         0 |             |                   |
| duplicate_conditions                    |               249 |       249 |             0 |         0 |             |                   |
| unneeded_break_in_switch                |               200 |       200 |             0 |         0 |          42 |                37 |
| empty_parentheses_with_trailing_closure |               199 |       199 |             0 |         0 |          48 |                 0 |
| unused_optional_binding                 |               182 |       182 |             0 |         0 |             |                   |
| duplicated_key_in_dictionary_literal    |               161 |       161 |             0 |         0 |             |                   |
| multiple_closures_with_trailing_closure |               159 |       159 |             0 |         0 |             |                   |
| legacy_constructor                      |               126 |       126 |             0 |         0 |          14 |                 0 |
| redundant_objc_attribute                |               112 |       112 |             0 |         0 |           7 |                 0 |
| redundant_string_enum_value             |               104 |       104 |             0 |         0 |             |                   |
| closing_brace                           |               103 |       103 |             0 |         0 |          17 |                 0 |
| compiler_protocol_init                  |               103 |       103 |             0 |         0 |             |                   |
| no_space_in_method_call                 |               102 |       102 |             0 |         0 |          31 |                 0 |
| generic_type_name                       |                93 |        93 |             0 |         0 |             |                   |
| mark                                    |                89 |        89 |             0 |         0 |          33 |                 0 |
| attribute_name_spacing                  |                84 |        84 |             0 |         0 |           1 |                 0 |
| unneeded_override                       |                78 |        78 |             0 |         0 |           8 |                 4 |
| legacy_nsgeometry_functions             |                65 |        65 |             0 |         0 |           2 |                 1 |
| legacy_hashing                          |                60 |        60 |             0 |         0 |             |                   |
| unavailable_condition                   |                60 |        60 |             0 |         0 |             |                   |
| superfluous_disable_command             |                53 |        53 |             0 |         0 |             |                   |
| class_delegate_protocol                 |                37 |        37 |             0 |         2 |             |                   |
| computed_accessors_order                |                37 |        37 |             0 |         0 |             |                   |
| legacy_constant                         |                36 |        36 |             0 |         0 |           1 |                 0 |
| redundant_set_access_control            |                31 |        31 |             0 |         0 |             |                   |
| blanket_disable_command                 |                29 |        29 |             0 |         0 |             |                   |
| unused_enumerated                       |                28 |        28 |             0 |         0 |             |                   |
| is_disjoint                             |                23 |        23 |             0 |         0 |             |                   |
| inclusive_language                      |                19 |        19 |             0 |         0 |             |                   |
| duplicate_enum_cases                    |                15 |        15 |             0 |         0 |             |                   |
| reduce_boolean                          |                14 |        14 |             0 |         0 |             |                   |
| void_function_in_ternary                |                 9 |         9 |             0 |         0 |             |                   |
| block_based_kvo                         |                 8 |         8 |             0 |         0 |             |                   |
| prefer_type_checking                    |                 8 |         8 |             0 |         0 |           4 |                 0 |
| private_unit_test                       |                 7 |         7 |             0 |         0 |           1 |                 0 |
| unused_control_flow_label               |                 7 |         7 |             0 |         0 |           4 |                 0 |
| discouraged_direct_init                 |                 6 |         6 |             0 |         0 |             |                   |
| invisible_character                     |                 6 |         6 |             0 |         0 |           2 |                 0 |
| legacy_random                           |                 6 |         6 |             0 |         0 |             |                   |
| empty_parameters                        |                 3 |         3 |             0 |         0 |           0 |                 0 |
| legacy_swiftui_aspect_ratio             |                 3 |         3 |             0 |         0 |           2 |                 0 |
| protocol_property_accessors_order       |                 3 |         3 |             0 |         0 |           1 |                 0 |
| notification_center_detachment          |                 2 |         2 |             0 |         0 |             |                   |
| nsobject_prefer_isequal                 |                 2 |         2 |             0 |         0 |             |                   |
| redundant_sendable                      |                 2 |         2 |             0 |         0 |           1 |                 0 |
| valid_ibinspectable                     |                 1 |         1 |             0 |         0 |             |                   |
| dynamic_inline                          |                 0 |         0 |             0 |         0 |             |                   |
| invalid_swiftlint_command               |                 0 |         0 |             0 |         0 |             |                   |
| legacy_cggeometry_functions             |                 0 |         0 |             0 |         0 |           0 |                 0 |
| ns_number_init_as_function_reference    |                 0 |         0 |             0 |         0 |             |                   |
| self_in_property_initialization         |                 0 |         0 |             0 |         0 |             |                   |

### Opt-in rules: 23 of 149

| Rule                               | Official findings | Same here | Only official | Only here | Files fixed | Fixed differently |
| ---------------------------------- | ----------------: | --------: | ------------: | --------: | ----------: | ----------------: |
| force_unwrapping                   |            16,533 |    16,533 |             0 |         0 |             |                   |
| strict_fileprivate                 |             7,017 |     7,017 |             0 |         0 |             |                   |
| shorthand_optional_binding         |             3,461 |     3,461 |             0 |         0 |         985 |                 0 |
| fatal_error_message                |             2,451 |     2,451 |             0 |         0 |             |                   |
| implicitly_unwrapped_optional      |             1,446 |     1,446 |             0 |         0 |             |                   |
| untyped_error_in_catch             |               952 |       952 |             0 |         0 |         186 |               139 |
| empty_count                        |               795 |       795 |             0 |         1 |         339 |                 6 |
| static_operator                    |               544 |       543 |             1 |         0 |             |                   |
| empty_string                       |               112 |       112 |             0 |         0 |             |                   |
| discouraged_assert                 |                88 |        88 |             0 |         0 |             |                   |
| yoda_condition                     |                78 |        78 |             0 |         0 |             |                   |
| empty_collection_literal           |                72 |        72 |             0 |         0 |             |                   |
| unowned_variable_capture           |                70 |        70 |             0 |         0 |             |                   |
| first_where                        |                53 |        53 |             0 |         0 |             |                   |
| redundant_nil_coalescing           |                51 |        51 |             0 |         0 |          27 |                 0 |
| contains_over_filter_is_empty      |                31 |        31 |             0 |         0 |             |                   |
| sorted_first_last                  |                28 |        28 |             0 |         0 |             |                   |
| contains_over_first_not_nil        |                25 |        25 |             0 |         0 |             |                   |
| contains_over_range_nil_comparison |                12 |        12 |             0 |         0 |             |                   |
| private_swiftui_state              |                 8 |         8 |             0 |         0 |           0 |                 0 |
| contains_over_filter_count         |                 2 |         2 |             0 |         0 |             |                   |
| flatmap_over_map_reduce            |                 2 |         2 |             0 |         0 |             |                   |
| last_where                         |                 0 |         0 |             0 |         0 |             |                   |

The examples of the documentation of each finished rule, with the result of the official binary, are in `tests/lint` and run with the tests of the crate.

### Bugs of SwiftLint 0.65.1

**Findings that this crate does not copy**

| Rule                     | What SwiftLint does                                                                                                         | What this crate does            |
| ------------------------ | --------------------------------------------------------------------------------------------------------------------------- | ------------------------------- |
| all rules                | On Linux every line of a file with CRLF line ends counts twice                                                              | Reports the real line           |
| class_delegate_protocol  | Misses protocols inside a type: `enum A { protocol BDelegate {} }`                                                          | Reports them                    |
| empty_count              | Treats a local `count` inside `#else` as local or not depending on other functions of the file (1 file)                     | Reports `count > 0` there       |
| identifier_name, others  | Tests characters outside the basic plane by their low 16 bits: `𝛁x` passes as a letter, real letters such as U+10000 do not | Uses the Unicode categories     |
| file_length              | Reports nothing for an empty file with a limit of 0                                                                         | Reports it                      |
| function_name_whitespace | Reports `func a // foo` before a parameter list on the next line; each fix adds one more space to the comment               | Does not report it              |
| line_length              | `ignores_urls` gives up on `"ph://\(aaaaaaaaaaaaaaaaaa)"` after exponential backtracking                                    | Finds the URL in linear time    |
| line_length              | Crashes on an invalid pattern in `excluded_lines_patterns`                                                                  | Skips the pattern               |
| redundant_void_return    | Reports `subscript(i: Int) -> Void`, where the type is mandatory                                                            | Does not report it              |
| static_operator          | Reports a static function in code that does not parse as a type                                                             | Does not report it              |
| todo                     | `only: []` matches at every word                                                                                            | Reports nothing                 |
| unused_closure_parameter | Reports `{ a in if let a { } }`, where `a` is used                                                                          | Does not report it              |
| unused_enumerated        | Misses the second call of `a.enumerated().map { $0.offset }.enumerated().map { $1 }`                                        | Reports both                    |
| vertical_whitespace      | Counts one line too many when the file starts with an empty line                                                            | Reports the real line and count |

**Fixes that this crate does not copy**, because they lose code or comments or do not compile. The finding stays; the fix is corrected or left out.

| Rule                                                     | What SwiftLint writes                                                                                                       |
| -------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| many rules                                               | Deletes comments inside the replaced code; after `// swiftlint:disable:this` it often fixes nothing in the rest of the file |
| colon                                                    | `let a` + newline + `:Int` becomes `let a:  :Int`                                                                           |
| comment_spacing                                          | `//` before a combining accent becomes `/ /`, which is no comment                                                           |
| control_statement                                        | `catch (a) where b` becomes `catch awhere b`; `guard(a)else{}` becomes `guard aelse{}`                                      |
| duplicate_imports                                        | Removes `@testable` and `@_exported` imports next to a plain one, and imports that are otherwise only inside `#if`          |
| empty_count                                              | `count < 0` becomes `!isEmpty`, `count >= 0` becomes `isEmpty`, `x?.count == 0` becomes `x?.isEmpty`                        |
| empty_parameters                                         | `(Void...) -> Int` becomes `() -> Int`                                                                                      |
| implicit_optional_initialization                         | With `style: never`, `var x: Int? = 1` loses its value                                                                      |
| leading_whitespace                                       | Drops the byte order mark                                                                                                   |
| legacy_constant                                          | `x.CGRectZero` becomes `x.CGRect.zero`                                                                                      |
| legacy_cggeometry_functions, legacy_nsgeometry_functions | `NSWidth(a + b)` becomes `a + b.width`                                                                                      |
| legacy_constructor                                       | `CGPointMake(1, // a` + newline + `2)` moves the label into the comment                                                     |
| legacy_swiftui_aspect_ratio                              | `.aspectRatio(contentMode: .fit)` without a base loses its period                                                           |
| mark                                                     | `// MARKETPLACE is` becomes `// MARK: TPLACE is`                                                                            |
| opening_brace                                            | `if a // x` + newline + `{ b }` becomes `if a { // x b }`                                                                   |
| private_over_fileprivate                                 | `internal fileprivate(set) var x` loses `(set)`                                                                             |
| private_swiftui_state                                    | `@State` at the end of a line becomes `@Stateprivate`                                                                       |
| private_unit_test                                        | Removes `private` from test functions in classes that are no tests                                                          |
| protocol_property_accessors_order                        | `{set get}` becomes `{getset }`                                                                                             |
| redundant_discardable_let                                | `struct A { let _ = f() }` becomes `_ = f()`                                                                                |
| redundant_sendable                                       | `actor S<T>: Sendable // d` becomes `actor S // d<T>`                                                                       |
| redundant_void_return                                    | `{ a->Void in }` becomes `{ ain }`                                                                                          |
| syntactic_sugar                                          | `Optional<() -> Void>` becomes `() -> Void?`; `Array<Int,>` becomes `[Int,]`                                                |
| trailing_semicolon                                       | `foo;` + newline + `{ b }` becomes one call with a closure                                                                  |
| unneeded_break_in_switch                                 | Formats the whole case again; here only the `break` goes                                                                    |
| unneeded_override                                        | `override func a() { super.a() }; func b() {}` becomes `; func b() {}`                                                      |
| unneeded_synthesized_initializer                         | Removes initializers that the lint does not report, and deletes documentation comments                                      |
| untyped_error_in_catch                                   | `catch let e { print(e) }` becomes `catch { print(e) }`                                                                     |
| vertical_whitespace                                      | Also changes regions that a comment disables                                                                                |

### Not comparable

The official Linux binary cannot run `statement_position` and `custom_rules`, because both ask for SourceKit there. Both follow the documentation here.

## Next

1. The opt-in rules of SwiftLint, because real configuration files use them.
2. Wire both into rasp, remove the downloads, add parity tests.
