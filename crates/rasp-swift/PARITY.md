# Parity with swift-format and SwiftLint

Updated: 2026-12-22

## Reference tools

| Tool         | Version | Where the binary comes from                                                          |
| ------------ | ------- | ------------------------------------------------------------------------------------ |
| swift-format | 6.4.4   | the official `swift:6.4.4-noble` container image                                     |
| SwiftLint    | 0.65.1  | `swiftlint` and `swiftlint-static` of the `swiftlint_linux_amd64.zip` release asset  |

The Rust code is a port of the `swift-6.4.2-RELEASE` source of swift-format and swift-syntax. The 6.4.4 binary is the judge.

## Test files

| Corpus                                                                                     | Swift files |
| ------------------------------------------------------------------------------------------ | ----------- |
| Source release of Swift 6.1.3: 38 swiftlang and apple repositories at their release pins   | 26,968      |
| 269 released npm packages that carry Swift sources, such as Expo, Capacitor and lottie-ios | 5,049       |
| 154 public GitHub repositories at the commits of [corpus.txt](tests/corpus.txt)            | 94,172      |

Files keep the `.swift-format` and `.swiftlint.yml` files that come with them. The tables per rule come from the first two rows, the section about GitHub repositories from the last one.

## The GitHub repositories

**Formatter.** One run of swift-format 6.4.4 against one run of this crate, each file with the `.swift-format` that applies to it:

| Result                                                                                                    | Files  |
| --------------------------------------------------------------------------------------------------------- | ------ |
| Compared                                                                                                  | 94,172 |
| Different after one run of swift-format                                                                   | 424    |
| Still different when swift-format runs until nothing changes, with the rule that drops labels turned off  | 50     |
| Refused here, although swift-format writes something                                                      | 4      |
| Not explained                                                                                             | 0      |

The 50 files are the bugs 1, 3, 4, 5, 6, 7, 10, 11 and 12 of the list below. In more than 15 of them the text of swift-format does not parse any more.

**Linter.** SwiftLint 0.65.1, started in the root of each repository as its users start it, against this crate. Three repositories (SwiftGen, woocommerce-ios, WordPress-iOS) ask for another version of SwiftLint, and both tools refuse them.

| Result                                        | Findings |
| --------------------------------------------- | -------- |
| Equal                                         | 852,937  |
| Missing here, in files that are not Swift     | 35       |
| On another line, SwiftLint's bug with CRLF    | 2        |
| Extra here                                    | 0        |

A file that is not valid Swift gives one `swiftlint/syntax_error` instead of findings: 9 files, such as unfinished steps of tutorials and fixtures that must not compile.

**Rules that ask for SourceKit.** The static binary cannot run `statement_position`, `custom_rules`, `indentation_width`, `literal_expression_end_indentation`, `multiline_function_chains`, `multiline_parameters_brackets`, `vertical_whitespace_closing_braces` and `vertical_whitespace_opening_braces`. The full `swiftlint` binary can. With all options of the seven rules changed, 30 repositories give 83,303 equal findings; the only differences are in templates that are not valid Swift and one CRLF file. `match_kinds` and `excluded_match_kinds` of custom rules follow the syntax map of SourceKit: one custom rule per kind over up to 60 files of 8 repositories agrees except for text inside bare regular expressions, `@section` and `nonisolated(nonsending)`.

## Formatter

State: complete, and used by `rasp fmt`. Nothing is downloaded and no Swift toolchain is needed.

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
| 7   | 3     | Breaks a line before an operator, which gives the operator another meaning                                     | `...x` at the start of a line                                  | Keeps the operator with its value     |
| 8   | 0     | Removes blank lines with spaces when `respectsExistingLineBreaks` is off and `indentBlankLines` is on          | the second run removes the blank lines of the first run        | Keeps them                            |
| 9   | 0     | Adds one more `\` line to a long string on every run with `reflowMultilineStringLiterals: onlyLinesOverLength` | a line longer than the limit that ends with `\`                | Does not add the line                 |
| 10  | 0     | Joins `#endif` to the attribute after it                                                                       | `#endif@available(...)`                                        | Keeps the line break                  |
| 11  | 0     | Joins a comment to the `#!` line above it                                                                      | `#!/usr/bin/env swift// note`                                  | Keeps the line break                  |
| 12  | 0     | Breaks a trailing closure in the condition of an `if`, so the code does not parse any more                     | `if a.contains { $0` + newline + `== b }`                      | Leaves the file as it is and says why |
| 13  | 0     | `NoLabelsInCasePatterns` drops the label of `case let .a(b, c: c)`, which then matches other cases             | `case let .meeting(meeting, syncUp: syncUp):`                  | Keeps the label                       |

The one file left is a test file with a byte order mark that swift-format drops or keeps depending on whether anything else changes; this crate gives the same result over the whole run. The comments and the code of every file are compared before and after, so a case that is not in this list leaves the file as it is too.

### Speed and size

4,971 files with 672,258 lines, on the same machine:

| Tool                                 | Time   |
| ------------------------------------ | ------ |
| swift-format 6.4.4, one thread       | 59.9 s |
| swift-format 6.4.4 with 4 threads    | 18.7 s |
| This crate, one thread, one pass     | 13.5 s |
| This crate, one thread, until stable | 22.1 s |

A small program with only the formatter is 1.2 MB; an empty Rust program is 0.3 MB. So the formatter adds about 0.9 MB. A program with the formatter and the linter is 4.3 MB; one with only the regex crate, which rasp already has, is 1.7 MB. So both together add at most 2.6 MB.

## Linter

State: all default rules and all opt-in rules are finished, 250 in all. `rasp lint` and `rasp doctor` use them without a download. The engine is finished: configuration files (nested, parent and child), `swiftlint:` comments, reports and fixes. Fixes repeat until a second run changes nothing, checked on 13,092 files with the default rules and with all rules at the same time. A fix that would not parse is left out.

Four whole projects with their own `.swiftlint.yml` (Yams, lottie-react-native, react-native-video, expo-iap) give the same findings; the two rules of expo-iap that need SourceKit add three.

Speed with the default rules on 13,092 files with 3.06 million lines, on a machine with 4 cores:

| Tool                    | Time    |
| ----------------------- | ------- |
| SwiftLint 0.65.1        | 148.3 s |
| This crate, one thread  | 11.8 s  |
| This crate, 4 processes | 3.7 s   |

Findings are compared as a set of rule, line, column, severity and message, with the default options of every rule, on 13,082 files (the packages and the projects without the `swift` repository) and on 12,037 files of the `swift` repository. Files that the parser here refuses are left out: they do not compile. Fixes are compared byte for byte on the files with findings of the first set.

2,747,941 official findings, 2,747,734 the same here, 207 only official, 99 only here. Every difference is a bug of SwiftLint listed below.

### Default rules: 102 of 102

| Rule                                    | Official findings | Same here | Only official | Only here | Files fixed | Fixed differently |
| --------------------------------------- | ----------------: | --------: | ------------: | --------: | ----------: | ----------------: |
| identifier_name                         |           138,850 |   138,822 |            28 |        28 |             |                   |
| line_length                             |           108,146 |   108,146 |             0 |         0 |             |                   |
| trailing_whitespace                     |            50,958 |    50,958 |             0 |         0 |             |                   |
| comma                                   |            46,335 |    46,335 |             0 |         0 |             |                   |
| colon                                   |            26,866 |    26,866 |             0 |         0 |             |                   |
| trailing_comma                          |            20,935 |    20,935 |             0 |         0 |             |                   |
| type_name                               |            20,828 |    20,828 |             0 |         0 |             |                   |
| comment_spacing                         |            16,502 |    16,502 |             0 |         0 |             |                   |
| switch_case_alignment                   |             8,223 |     8,223 |             0 |         0 |             |                   |
| implicit_optional_initialization        |             7,638 |     7,638 |             0 |         0 |             |                   |
| vertical_whitespace                     |             7,283 |     7,277 |             6 |         6 |             |                   |
| trailing_semicolon                      |             5,463 |     5,463 |             0 |         0 |             |                   |
| todo                                    |             5,427 |     5,427 |             0 |         0 |             |                   |
| function_name_whitespace                |             5,191 |     5,191 |             0 |         0 |             |                   |
| nesting                                 |             4,827 |     4,827 |             0 |         0 |             |                   |
| syntactic_sugar                         |             4,603 |     4,603 |             0 |         0 |             |                   |
| opening_brace                           |             4,579 |     4,579 |             0 |         0 |             |                   |
| function_body_length                    |             3,878 |     3,878 |             0 |         0 |             |                   |
| force_cast                              |             3,372 |     3,372 |             0 |         0 |             |                   |
| redundant_discardable_let               |             3,072 |     3,072 |             0 |         0 |             |                   |
| unneeded_synthesized_initializer        |             2,523 |     2,523 |             0 |         0 |             |                   |
| force_try                               |             2,274 |     2,274 |             0 |         0 |             |                   |
| cyclomatic_complexity                   |             2,239 |     2,239 |             0 |         0 |             |                   |
| void_return                             |             2,151 |     2,151 |             0 |         0 |             |                   |
| file_length                             |             2,112 |     2,112 |             0 |         0 |             |                   |
| trailing_newline                        |             2,034 |     2,034 |             0 |         0 |             |                   |
| control_statement                       |             2,014 |     2,014 |             0 |         0 |             |                   |
| large_tuple                             |             1,865 |     1,865 |             0 |         0 |             |                   |
| unused_closure_parameter                |             1,650 |     1,649 |             1 |         0 |         268 |                 1 |
| private_over_fileprivate                |             1,522 |     1,522 |             0 |         0 |             |                   |
| redundant_void_return                   |             1,505 |     1,385 |           120 |         0 |             |                   |
| orphaned_doc_comment                    |             1,272 |     1,272 |             0 |         0 |             |                   |
| unused_setter_value                     |             1,152 |     1,152 |             0 |         0 |             |                   |
| type_body_length                        |             1,122 |     1,122 |             0 |         0 |             |                   |
| closure_parameter_position              |             1,072 |     1,072 |             0 |         0 |             |                   |
| implicit_getter                         |               877 |       877 |             0 |         0 |             |                   |
| function_parameter_count                |               762 |       762 |             0 |         0 |             |                   |
| duplicate_imports                       |               524 |       524 |             0 |         0 |             |                   |
| deployment_target                       |               436 |       436 |             0 |         0 |             |                   |
| vertical_parameter_alignment            |               399 |       399 |             0 |         0 |             |                   |
| for_where                               |               397 |       397 |             0 |         0 |             |                   |
| non_optional_string_data_conversion     |               387 |       387 |             0 |         0 |             |                   |
| leading_whitespace                      |               378 |       378 |             0 |         0 |             |                   |
| empty_enum_arguments                    |               372 |       372 |             0 |         0 |             |                   |
| no_fallthrough_only                     |               341 |       341 |             0 |         0 |             |                   |
| return_arrow_whitespace                 |               336 |       336 |             0 |         0 |             |                   |
| shorthand_operator                      |               326 |       326 |             0 |         0 |             |                   |
| static_over_final_class                 |               314 |       314 |             0 |         0 |             |                   |
| xctfail_message                         |               298 |       298 |             0 |         0 |             |                   |
| optional_data_string_conversion         |               289 |       289 |             0 |         0 |             |                   |
| duplicate_conditions                    |               249 |       249 |             0 |         0 |             |                   |
| unneeded_break_in_switch                |               200 |       200 |             0 |         0 |             |                   |
| empty_parentheses_with_trailing_closure |               199 |       199 |             0 |         0 |             |                   |
| unused_optional_binding                 |               182 |       182 |             0 |         0 |             |                   |
| duplicated_key_in_dictionary_literal    |               161 |       161 |             0 |         0 |             |                   |
| multiple_closures_with_trailing_closure |               159 |       159 |             0 |         0 |             |                   |
| legacy_constructor                      |               126 |       126 |             0 |         0 |             |                   |
| redundant_objc_attribute                |               112 |       112 |             0 |         0 |             |                   |
| redundant_string_enum_value             |               104 |       104 |             0 |         0 |             |                   |
| closing_brace                           |               103 |       103 |             0 |         0 |             |                   |
| compiler_protocol_init                  |               103 |       103 |             0 |         0 |             |                   |
| no_space_in_method_call                 |               102 |       102 |             0 |         0 |             |                   |
| generic_type_name                       |                93 |        93 |             0 |         0 |             |                   |
| mark                                    |                89 |        89 |             0 |         0 |             |                   |
| attribute_name_spacing                  |                84 |        84 |             0 |         0 |             |                   |
| unneeded_override                       |                78 |        78 |             0 |         0 |             |                   |
| legacy_nsgeometry_functions             |                65 |        65 |             0 |         0 |             |                   |
| legacy_hashing                          |                60 |        60 |             0 |         0 |             |                   |
| unavailable_condition                   |                60 |        60 |             0 |         0 |             |                   |
| superfluous_disable_command             |                56 |        56 |             0 |         0 |             |                   |
| class_delegate_protocol                 |                37 |        37 |             0 |         2 |             |                   |
| computed_accessors_order                |                37 |        37 |             0 |         0 |             |                   |
| legacy_constant                         |                36 |        36 |             0 |         0 |             |                   |
| redundant_set_access_control            |                31 |        31 |             0 |         0 |             |                   |
| blanket_disable_command                 |                29 |        29 |             0 |         0 |             |                   |
| unused_enumerated                       |                28 |        28 |             0 |         0 |             |                   |
| is_disjoint                             |                23 |        23 |             0 |         0 |             |                   |
| inclusive_language                      |                19 |        19 |             0 |         0 |             |                   |
| duplicate_enum_cases                    |                15 |        15 |             0 |         0 |             |                   |
| reduce_boolean                          |                14 |        14 |             0 |         0 |             |                   |
| void_function_in_ternary                |                 9 |         9 |             0 |         0 |             |                   |
| block_based_kvo                         |                 8 |         8 |             0 |         0 |             |                   |
| prefer_type_checking                    |                 8 |         8 |             0 |         0 |             |                   |
| private_unit_test                       |                 7 |         7 |             0 |         0 |             |                   |
| unused_control_flow_label               |                 7 |         7 |             0 |         0 |             |                   |
| discouraged_direct_init                 |                 6 |         6 |             0 |         0 |             |                   |
| invisible_character                     |                 6 |         6 |             0 |         0 |             |                   |
| legacy_random                           |                 6 |         6 |             0 |         0 |             |                   |
| empty_parameters                        |                 3 |         3 |             0 |         0 |             |                   |
| legacy_swiftui_aspect_ratio             |                 3 |         3 |             0 |         0 |             |                   |
| protocol_property_accessors_order       |                 3 |         3 |             0 |         0 |             |                   |
| notification_center_detachment          |                 2 |         2 |             0 |         0 |             |                   |
| nsobject_prefer_isequal                 |                 2 |         2 |             0 |         0 |             |                   |
| redundant_sendable                      |                 2 |         2 |             0 |         0 |             |                   |
| valid_ibinspectable                     |                 1 |         1 |             0 |         0 |             |                   |
| dynamic_inline                          |                 0 |         0 |             0 |         0 |             |                   |
| invalid_swiftlint_command               |                 0 |         0 |             0 |         0 |             |                   |
| legacy_cggeometry_functions             |                 0 |         0 |             0 |         0 |             |                   |
| ns_number_init_as_function_reference    |                 0 |         0 |             0 |         0 |             |                   |
| self_in_property_initialization         |                 0 |         0 |             0 |         0 |             |                   |

### Opt-in rules: 143 of 149

| Rule                                     | Official findings | Same here | Only official | Only here | Files fixed | Fixed differently |
| ---------------------------------------- | ----------------: | --------: | ------------: | --------: | ----------: | ----------------: |
| contrasted_opening_brace                 |           654,429 |   654,429 |             0 |         0 |             |                   |
| explicit_acl                             |           258,600 |   258,600 |             0 |         0 |             |                   |
| no_magic_numbers                         |           225,805 |   225,805 |             0 |         0 |             |                   |
| explicit_type_interface                  |           184,341 |   184,341 |             0 |         0 |             |                   |
| type_contents_order                      |            89,183 |    89,183 |             0 |         0 |             |                   |
| prefer_nimble                            |            77,697 |    77,697 |             0 |         0 |             |                   |
| explicit_top_level_acl                   |            64,498 |    64,498 |             0 |         0 |             |                   |
| implicit_return                          |            57,127 |    57,127 |             0 |         0 |             |                   |
| switch_case_on_newline                   |            48,092 |    48,092 |             0 |         0 |             |                   |
| missing_docs                             |            43,295 |    43,295 |             0 |         0 |             |                   |
| vertical_whitespace_between_cases        |            36,630 |    36,630 |             0 |         0 |             |                   |
| one_declaration_per_file                 |            34,786 |    34,786 |             0 |         0 |             |                   |
| multiline_arguments_brackets             |            28,844 |    28,844 |             0 |         0 |             |                   |
| conditional_returns_on_newline           |            27,530 |    27,530 |             0 |         0 |             |                   |
| no_empty_block                           |            27,012 |    27,012 |             0 |         0 |             |                   |
| unused_parameter                         |            25,347 |    25,347 |             0 |        31 |             |                   |
| number_separator                         |            22,503 |    22,503 |             0 |         0 |             |                   |
| required_deinit                          |            17,136 |    17,136 |             0 |         0 |             |                   |
| force_unwrapping                         |            16,533 |    16,533 |             0 |         0 |             |                   |
| attributes                               |            14,940 |    14,940 |             0 |         0 |             |                   |
| no_grouping_extension                    |            14,872 |    14,872 |             0 |         0 |             |                   |
| prefer_self_in_static_references         |            14,646 |    14,646 |             0 |         0 |             |                   |
| sorted_enum_cases                        |            12,812 |    12,812 |             0 |         0 |             |                   |
| file_types_order                         |            11,795 |    11,795 |             0 |         0 |             |                   |
| anonymous_argument_in_multiline_closure  |            11,772 |    11,772 |             0 |         0 |             |                   |
| redundant_self                           |            10,651 |    10,651 |             0 |         0 |             |                   |
| file_name                                |            10,035 |    10,035 |             0 |         0 |             |                   |
| legacy_objc_type                         |             9,537 |     9,537 |             0 |         0 |             |                   |
| file_header                              |             8,948 |     8,948 |             0 |         0 |             |                   |
| prefixed_toplevel_constant               |             7,618 |     7,618 |             0 |         0 |             |                   |
| strict_fileprivate                       |             7,017 |     7,017 |             0 |         0 |             |                   |
| collection_alignment                     |             6,562 |     6,562 |             0 |         0 |             |                   |
| closure_end_indentation                  |             6,387 |     6,387 |             0 |         0 |             |                   |
| variable_shadowing                       |             6,344 |     6,344 |             0 |         0 |             |                   |
| let_var_whitespace                       |             6,223 |     6,223 |             0 |         0 |             |                   |
| multiline_arguments                      |             6,206 |     6,206 |             0 |         0 |             |                   |
| explicit_enum_raw_value                  |             6,204 |     6,204 |             0 |         0 |             |                   |
| trailing_closure                         |             5,843 |     5,843 |             0 |         0 |             |                   |
| discouraged_default_parameter            |             5,730 |     5,730 |             0 |         0 |             |                   |
| extension_access_modifier                |             5,322 |     5,322 |             0 |         0 |             |                   |
| unneeded_throws_rethrows                 |             4,962 |     4,962 |             0 |         0 |             |                   |
| superfluous_else                         |             4,873 |     4,873 |             0 |         0 |             |                   |
| pattern_matching_keywords                |             3,979 |     3,979 |             0 |         0 |             |                   |
| xct_specific_matcher                     |             3,958 |     3,958 |             0 |         0 |             |                   |
| sorted_imports                           |             3,806 |     3,806 |             0 |         0 |             |                   |
| multiline_call_arguments                 |             3,733 |     3,733 |             0 |         0 |             |                   |
| shorthand_optional_binding               |             3,461 |     3,461 |             0 |         0 |             |                   |
| discouraged_optional_collection          |             3,204 |     3,204 |             0 |         0 |             |                   |
| modifier_order                           |             3,107 |     3,107 |             0 |         0 |             |                   |
| vertical_parameter_alignment_on_call     |             2,907 |     2,907 |             0 |         0 |             |                   |
| prefer_condition_list                    |             2,895 |     2,894 |             1 |         1 |             |                   |
| operator_usage_whitespace                |             2,792 |     2,792 |             0 |         0 |             |                   |
| function_default_parameter_at_end        |             2,634 |     2,634 |             0 |         0 |             |                   |
| fatal_error_message                      |             2,451 |     2,451 |             0 |         0 |             |                   |
| redundant_type_annotation                |             2,351 |     2,351 |             0 |         0 |             |                   |
| period_spacing                           |             2,318 |     2,288 |            30 |        30 |             |                   |
| no_extension_access_modifier             |             2,080 |     2,080 |             0 |         0 |             |                   |
| closure_spacing                          |             2,041 |     2,041 |             0 |         0 |             |                   |
| lower_acl_than_parent                    |             1,997 |     1,997 |             0 |         0 |             |                   |
| prefer_key_path                          |             1,971 |     1,971 |             0 |         0 |             |                   |
| multiline_literal_brackets               |             1,935 |     1,935 |             0 |         0 |             |                   |
| unavailable_function                     |             1,931 |     1,931 |             0 |         0 |             |                   |
| convenience_type                         |             1,828 |     1,828 |             0 |         0 |             |                   |
| async_without_await                      |             1,751 |     1,751 |             0 |         0 |             |                   |
| closure_body_length                      |             1,569 |     1,569 |             0 |         0 |             |                   |
| unneeded_parentheses_in_closure_argument |             1,568 |     1,568 |             0 |         0 |             |                   |
| discouraged_optional_boolean             |             1,551 |     1,551 |             0 |         0 |             |                   |
| implicitly_unwrapped_optional            |             1,446 |     1,446 |             0 |         0 |             |                   |
| unneeded_escaping                        |             1,309 |     1,309 |             0 |         0 |             |                   |
| test_case_accessibility                  |             1,147 |     1,147 |             0 |         0 |             |                   |
| optional_enum_case_matching              |             1,039 |     1,039 |             0 |         0 |             |                   |
| multiline_parameters                     |               977 |       977 |             0 |         0 |             |                   |
| return_value_from_void_function          |               962 |       942 |            20 |         0 |             |                   |
| direct_return                            |               952 |       952 |             0 |         0 |             |                   |
| untyped_error_in_catch                   |               952 |       952 |             0 |         0 |             |                   |
| final_test_case                          |               863 |       863 |             0 |         0 |             |                   |
| empty_count                              |               795 |       795 |             0 |         1 |             |                   |
| explicit_init                            |               647 |       647 |             0 |         0 |             |                   |
| static_operator                          |               544 |       543 |             1 |         0 |             |                   |
| fallthrough                              |               476 |       476 |             0 |         0 |             |                   |
| incompatible_concurrency_annotation      |               337 |       337 |             0 |         0 |             |                   |
| non_overridable_class_declaration        |               333 |       333 |             0 |         0 |             |                   |
| local_doc_comment                        |               306 |       306 |             0 |         0 |             |                   |
| discouraged_none_name                    |               296 |       296 |             0 |         0 |             |                   |
| legacy_multiple                          |               217 |       217 |             0 |         0 |             |                   |
| nslocalizedstring_require_bundle         |               211 |       211 |             0 |         0 |             |                   |
| shorthand_argument                       |               210 |       210 |             0 |         0 |             |                   |
| raw_value_for_camel_cased_codable_enum   |               204 |       204 |             0 |         0 |             |                   |
| identical_operands                       |               185 |       185 |             0 |         0 |             |                   |
| enum_case_associated_values_count        |               176 |       176 |             0 |         0 |             |                   |
| array_init                               |               158 |       158 |             0 |         0 |             |                   |
| empty_xctest_method                      |               144 |       144 |             0 |         0 |             |                   |
| single_test_class                        |               140 |       140 |             0 |         0 |             |                   |
| prohibited_interface_builder             |               130 |       130 |             0 |         0 |             |                   |
| comma_inheritance                        |               127 |       127 |             0 |         0 |             |                   |
| empty_string                             |               112 |       112 |             0 |         0 |             |                   |
| file_name_no_space                       |                98 |        98 |             0 |         0 |             |                   |
| weak_delegate                            |                98 |        98 |             0 |         0 |             |                   |
| discouraged_assert                       |                88 |        88 |             0 |         0 |             |                   |
| yoda_condition                           |                78 |        78 |             0 |         0 |             |                   |
| empty_collection_literal                 |                72 |        72 |             0 |         0 |             |                   |
| redundant_final                          |                72 |        72 |             0 |         0 |             |                   |
| unowned_variable_capture                 |                70 |        70 |             0 |         0 |             |                   |
| private_outlet                           |                68 |        68 |             0 |         0 |             |                   |
| private_action                           |                61 |        61 |             0 |         0 |             |                   |
| reduce_into                              |                61 |        61 |             0 |         0 |             |                   |
| accessibility_label_for_image            |                58 |        58 |             0 |         0 |             |                   |
| first_where                              |                53 |        53 |             0 |         0 |             |                   |
| balanced_xctest_lifecycle                |                52 |        52 |             0 |         0 |             |                   |
| redundant_nil_coalescing                 |                51 |        51 |             0 |         0 |             |                   |
| self_binding                             |                50 |        50 |             0 |         0 |             |                   |
| joined_default_parameter                 |                35 |        35 |             0 |         0 |             |                   |
| unhandled_throwing_task                  |                35 |        35 |             0 |         0 |             |                   |
| contains_over_filter_is_empty            |                31 |        31 |             0 |         0 |             |                   |
| toggle_bool                              |                31 |        31 |             0 |         0 |             |                   |
| discouraged_object_literal               |                30 |        30 |             0 |         0 |             |                   |
| sorted_first_last                        |                28 |        28 |             0 |         0 |             |                   |
| contains_over_first_not_nil              |                25 |        25 |             0 |         0 |             |                   |
| prefer_self_type_over_type_of_self       |                21 |        21 |             0 |         0 |             |                   |
| legacy_uigraphics_function               |                17 |        17 |             0 |         0 |             |                   |
| prefer_zero_over_explicit_init           |                17 |        17 |             0 |         0 |             |                   |
| override_in_extension                    |                14 |        14 |             0 |         0 |             |                   |
| nslocalizedstring_key                    |                13 |        13 |             0 |         0 |             |                   |
| contains_over_range_nil_comparison       |                12 |        12 |             0 |         0 |             |                   |
| object_literal                           |                12 |        12 |             0 |         0 |             |                   |
| discarded_notification_center_observer   |                 9 |         9 |             0 |         0 |             |                   |
| prefer_asset_symbols                     |                 9 |         9 |             0 |         0 |             |                   |
| private_swiftui_state                    |                 8 |         8 |             0 |         0 |             |                   |
| strong_iboutlet                          |                 8 |         8 |             0 |         0 |             |                   |
| accessibility_trait_for_button           |                 4 |         4 |             0 |         0 |             |                   |
| contains_over_filter_count               |                 2 |         2 |             0 |         0 |             |                   |
| flatmap_over_map_reduce                  |                 2 |         2 |             0 |         0 |             |                   |
| overridden_super_call                    |                 2 |         2 |             0 |         0 |             |                   |
| expiring_todo                            |                 0 |         0 |             0 |         0 |             |                   |
| ibinspectable_in_extension               |                 0 |         0 |             0 |         0 |             |                   |
| last_where                               |                 0 |         0 |             0 |         0 |             |                   |
| nimble_operator                          |                 0 |         0 |             0 |         0 |             |                   |
| private_subject                          |                 0 |         0 |             0 |         0 |             |                   |
| prohibited_super_call                    |                 0 |         0 |             0 |         0 |             |                   |
| quick_discouraged_call                   |                 0 |         0 |             0 |         0 |             |                   |
| quick_discouraged_focused_test           |                 0 |         0 |             0 |         0 |             |                   |
| quick_discouraged_pending_test           |                 0 |         0 |             0 |         0 |             |                   |
| required_enum_case                       |                 0 |         0 |             0 |         0 |             |                   |

The examples of the documentation of each finished rule, with the result of the official binary, are in `tests/lint` and run with the tests of the crate.

### Bugs of SwiftLint 0.65.1

**Findings that this crate does not copy**

| Rule                                                          | What SwiftLint does                                                                                                         | What this crate does             |
| ------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- | -------------------------------- |
| all rules                                                     | On Linux every line of a file with CRLF line ends counts twice                                                              | Reports the real line            |
| class_delegate_protocol                                       | Misses protocols inside a type: `enum A { protocol BDelegate {} }`                                                          | Reports them                     |
| empty_count                                                   | Treats a local `count` inside `#else` as local or not depending on other functions of the file (1 file)                     | Reports `count > 0` there        |
| identifier_name, others                                       | Tests characters outside the basic plane by their low 16 bits: `𝛁x` passes as a letter, real letters such as U+10000 do not | Uses the Unicode categories      |
| file_length                                                   | Reports nothing for an empty file with a limit of 0                                                                         | Reports it                       |
| function_name_whitespace                                      | Reports `func a // foo` before a parameter list on the next line; each fix adds one more space to the comment               | Does not report it               |
| line_length                                                   | `ignores_urls` gives up on `"ph://\(aaaaaaaaaaaaaaaaaa)"` after exponential backtracking                                    | Finds the URL in linear time     |
| line_length                                                   | Crashes on an invalid pattern in `excluded_lines_patterns`                                                                  | Skips the pattern                |
| redundant_void_return                                         | Reports `subscript(i: Int) -> Void`, where the type is mandatory                                                            | Does not report it               |
| static_operator                                               | Reports a static function in code that does not parse as a type                                                             | Does not report it               |
| todo                                                          | `only: []` matches at every word                                                                                            | Reports nothing                  |
| unused_closure_parameter                                      | Reports `{ a in if let a { } }`, where `a` is used                                                                          | Does not report it               |
| unused_enumerated                                             | Misses the second call of `a.enumerated().map { $0.offset }.enumerated().map { $1 }`                                        | Reports both                     |
| vertical_whitespace                                           | Counts one line too many when the file starts with an empty line                                                            | Reports the real line and count  |
| accessibility_label_for_image, accessibility_trait_for_button | Give up after about 20 levels of syntax and after a nested type; the first crashes on 60 nested stacks                      | Look at every level              |
| expiring_todo                                                 | Wrong column for a date on a following comment line and after characters outside ASCII; crashes on empty delimiters         | Reports the place of the date    |
| file_name                                                     | Crashes on an invalid `prefix_pattern` or `suffix_pattern`                                                                  | Ignores the pattern              |
| local_doc_comment                                             | Reports the same comment twice in nested functions                                                                          | Reports it once                  |
| operator_usage_whitespace                                     | Crashes with `lines_look_around: 0`                                                                                         | Accepts it                       |
| period_spacing                                                | Counts bytes instead of characters: wrong column after characters outside ASCII                                             | Reports the real column          |
| prefer_condition_list                                         | Wrong column for one of the operators of a nested condition (1 finding)                                                     | Reports the real column          |
| return_value_from_void_function                               | Reports `return 1` in a subscript or accessor of a type inside a function without a result                                  | Does not report it               |
| sorted_imports                                                | Crashes on `import B; import A`                                                                                             | Reports it                       |
| unneeded_escaping                                             | Looks only at the getter of a subscript                                                                                     | Looks at every accessor          |
| unused_parameter                                              | Counts a parameter as used when a local name shadows it and is read twice                                                   | Reports the parameter            |
| vertical_whitespace_between_cases                             | With `separation: never`, also reports empty lines before the `switch`, and some lines twice                                | Reports lines between cases once |

**Fixes that this crate does not copy**, because they lose code or comments or do not compile. The finding stays; the fix is corrected or left out.

| Rule                                                     | What SwiftLint writes                                                                                                                   |
| -------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| many rules                                               | Deletes comments inside the replaced code; after `// swiftlint:disable:this` it often fixes nothing in the rest of the file             |
| colon                                                    | `let a` + newline + `:Int` becomes `let a:  :Int`                                                                                       |
| comment_spacing                                          | `//` before a combining accent becomes `/ /`, which is no comment                                                                       |
| control_statement                                        | `catch (a) where b` becomes `catch awhere b`; `guard(a)else{}` becomes `guard aelse{}`                                                  |
| duplicate_imports                                        | Removes `@testable` and `@_exported` imports next to a plain one, and imports that are otherwise only inside `#if`                      |
| empty_count                                              | `count < 0` becomes `!isEmpty`, `count >= 0` becomes `isEmpty`, `x?.count == 0` becomes `x?.isEmpty`                                    |
| empty_parameters                                         | `(Void...) -> Int` becomes `() -> Int`                                                                                                  |
| implicit_optional_initialization                         | With `style: never`, `var x: Int? = 1` loses its value                                                                                  |
| leading_whitespace                                       | Drops the byte order mark                                                                                                               |
| legacy_constant                                          | `x.CGRectZero` becomes `x.CGRect.zero`                                                                                                  |
| legacy_cggeometry_functions, legacy_nsgeometry_functions | `NSWidth(a + b)` becomes `a + b.width`                                                                                                  |
| legacy_constructor                                       | `CGPointMake(1, // a` + newline + `2)` moves the label into the comment                                                                 |
| legacy_swiftui_aspect_ratio                              | `.aspectRatio(contentMode: .fit)` without a base loses its period                                                                       |
| mark                                                     | `// MARKETPLACE is` becomes `// MARK: TPLACE is`                                                                                        |
| opening_brace                                            | `if a // x` + newline + `{ b }` becomes `if a { // x b }`                                                                               |
| private_over_fileprivate                                 | `internal fileprivate(set) var x` loses `(set)`                                                                                         |
| private_swiftui_state                                    | `@State` at the end of a line becomes `@Stateprivate`                                                                                   |
| private_unit_test                                        | Removes `private` from test functions in classes that are no tests                                                                      |
| protocol_property_accessors_order                        | `{set get}` becomes `{getset }`                                                                                                         |
| redundant_discardable_let                                | `struct A { let _ = f() }` becomes `_ = f()`                                                                                            |
| redundant_sendable                                       | `actor S<T>: Sendable // d` becomes `actor S // d<T>`                                                                                   |
| redundant_void_return                                    | `{ a->Void in }` becomes `{ ain }`                                                                                                      |
| syntactic_sugar                                          | `Optional<() -> Void>` becomes `() -> Void?`; `Array<Int,>` becomes `[Int,]`                                                            |
| trailing_semicolon                                       | `foo;` + newline + `{ b }` becomes one call with a closure                                                                              |
| unneeded_break_in_switch                                 | Formats the whole case again; here only the `break` goes                                                                                |
| unneeded_override                                        | `override func a() { super.a() }; func b() {}` becomes `; func b() {}`                                                                  |
| unneeded_synthesized_initializer                         | Removes initializers that the lint does not report, and deletes documentation comments                                                  |
| untyped_error_in_catch                                   | `catch let e { print(e) }` becomes `catch { print(e) }`                                                                                 |
| vertical_whitespace                                      | Also changes regions that a comment disables                                                                                            |
| async_without_await, unneeded_throws_rethrows            | `func f()throws{ }` becomes `func f({ }`; the type of a stored value loses its effect                                                   |
| closure_spacing                                          | Adds a third space to two spaces                                                                                                        |
| contrasted_opening_brace                                 | Puts a line break into a string of one line: `"\(a.map { b })"`                                                                         |
| direct_return                                            | `case 1: let b = 1; return b; default:` becomes `return 1default:`                                                                      |
| final_test_case, strong_iboutlet                         | `private` + newline + `class A` becomes `privatefinal` + newline + `class A`; `@IBOutlet` + newline + `weak var` becomes `@IBOutletvar` |
| implicit_return                                          | `return(1)` becomes `1)`                                                                                                                |
| modifier_order                                           | `final distributed public func` loses `distributed`; `override` + newline + `public static` becomes `overridepublic static`             |
| nimble_operator                                          | `expect(a).to(equal(b == c))` becomes `expect(a) == b == c`                                                                             |
| optional_enum_case_matching                              | `.a?where b` becomes `.awhere b`                                                                                                        |
| period_spacing                                           | Deletes the wrong characters after characters outside ASCII                                                                             |
| prefer_condition_list                                    | `if(a && b)` becomes `ifa, b`; removes parentheses that the lint does not report; hangs on `if a && (b, c) {}`                          |
| prefer_key_path                                          | `.map { $0.provideScope(for:testCase:performing:) }` becomes `.map(\.provideScope)`                                                     |
| prefer_self_in_static_references                         | Replaces names that a local type shadows                                                                                                |
| redundant_self                                           | `#selector(self.a(_:))` becomes `#selector(a)`                                                                                          |
| return_value_from_void_function                          | `get { return nil }` in a type inside a function becomes `get { nil` + newline + `return }`; repeats the comment behind `return`        |
| self_binding                                             | Renames the new name but not its uses                                                                                                   |
| sorted_imports                                           | Joins a comment and an import into one line; moves `swiftlint:` comments                                                                |
| superfluous_else                                         | `if a { return } else { b() }` becomes `if a { return }b()`                                                                             |
| test_case_accessibility                                  | `public func a()` becomes `private public func a()`; `@objc func a()` becomes `private @objc func a()`, which does not parse            |
| trailing_closure                                         | `a(b, c: { d }) // e` becomes `a(b) // e { d }`; `a({ c }) ?? d` becomes `a { c }?? d`                                                  |
| unneeded_escaping                                        | Removes `@escaping` from a closure that is passed on through a cast: `g(c as Any)`                                                      |
| unneeded_parentheses_in_closure_argument                 | `{ (b c) in }` loses a name; `{ (self, a) in }` becomes `{ self, a in }`, which does not parse                                          |
| unused_parameter                                         | `{ a in }` becomes `{ a _ in }`; `subscript(a: Int)` gets a label                                                                       |
| comma, empty_enum_arguments                              | `a /* b */, c` and `.a( /* b */_)` lose the comment                                                                                     |
| unused_closure_parameter                                 | `{ a in if let a { } }` becomes `{ _ in if let a { } }`                                                                                 |

### Not comparable

The five analyzer rules (`capture_variable`, `explicit_self`, `typesafe_array_init`, `unused_declaration`, `unused_import`) need the Swift compiler and only run in `swiftlint analyze`. They are not ported.

### Known small differences of this crate

None of these occur in the files compared above.

- `expiring_todo` compares dates with the current day in UTC, SwiftLint with the day of the local time zone.
- `sorted_enum_cases` and `sorted_imports` may order names with characters outside ASCII in another way.
- A quoted `"yes"` or `"no"` counts as a boolean option; SwiftLint rejects it and uses the default options of the rule.
- In `included`, `?` and `[!x]` match a letter outside ASCII; SwiftLint reads bytes on Linux and does not.
- In a chain of calls on a key path, `multiline_function_chains` may see one call more or less.
- `match_kinds` sees names and numbers inside a bare `/regex/` where SourceKit sees nothing or keywords, and the code of an inactive `#if` like any other code.
- A negative limit, such as `warning: -1`, gives a warning and the default options; SwiftLint accepts it.

## Next

`tests/configurations.rs` holds 90 small projects with their configuration files and what SwiftLint reports for them. `tests/swift_parity.rs` compares `rasp fmt` and `rasp lint` with both official binaries on every documented example of every rule.
