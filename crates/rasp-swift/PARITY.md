# Parity with swift-format and SwiftLint

Updated: 2026-12-23

## Reference tools

| Tool         | Version | Where the binary comes from                                                         |
| ------------ | ------- | ----------------------------------------------------------------------------------- |
| swift-format | 6.4.4   | the official `swift:6.4.4-noble` container image                                    |
| SwiftLint    | 0.65.1  | `swiftlint` and `swiftlint-static` of the `swiftlint_linux_amd64.zip` release asset |

The Rust code is a port of the `swift-6.4.2-RELEASE` source of swift-format and swift-syntax. The 6.4.4 binary is the judge.

## Test files

154 public GitHub repositories at the commits of [corpus.txt](tests/corpus.txt), 94,172 Swift files, each with the `.swift-format` and `.swiftlint.yml` files of its repository.

## Results

**Formatter.** One run of swift-format 6.4.4 against one run of this crate, each file with the `.swift-format` that applies to it:

| Result                                                                                                   | Files  |
| -------------------------------------------------------------------------------------------------------- | ------ |
| Compared                                                                                                 | 94,172 |
| Different after one run of swift-format                                                                  | 427    |
| Still different when swift-format runs until nothing changes, with the rule that drops labels turned off | 53     |
| Refused here, although swift-format writes something                                                     | 4      |
| Not explained                                                                                            | 0      |

The 53 files are the bugs 1, 3, 4, 5, 6, 7, 10, 11, 12 and 16 of the list below. In more than 15 of them the text of swift-format does not parse any more.

**Linter.** SwiftLint 0.65.1, started in the root of each repository as its users start it, against this crate. Three repositories (SwiftGen, woocommerce-ios, WordPress-iOS) ask for another version of SwiftLint, and both tools refuse them.

| Result                                     | Findings |
| ------------------------------------------ | -------- |
| Equal                                      | 852,937  |
| Missing here, in files that are not Swift  | 35       |
| On another line, SwiftLint's bug with CRLF | 2        |
| Extra here                                 | 0        |

A file that is not valid Swift gives one `swiftlint/syntax_error` instead of findings: 9 files, such as unfinished steps of tutorials and fixtures that must not compile.

**Rules that ask for SourceKit.** The static binary cannot run `statement_position`, `custom_rules`, `indentation_width`, `literal_expression_end_indentation`, `multiline_function_chains`, `multiline_parameters_brackets`, `vertical_whitespace_closing_braces` and `vertical_whitespace_opening_braces`. The full `swiftlint` binary can. They are part of the table of all rules below, which the full binary made. `match_kinds` and `excluded_match_kinds` of custom rules follow the syntax map of SourceKit, except for text inside bare regular expressions, `@section` and `nonisolated(nonsending)`.

**Repeat it.** Both examples of this crate read the paths of files from the standard input. In the root of a repository, `git ls-files '*.swift' | cargo run --release --manifest-path RASP/crates/rasp-swift/Cargo.toml --example lint -- --root .` prints the findings, and `--example fmt -- --out FOLDER` writes the formatted files. The other side is `swiftlint lint --quiet --no-cache --reporter json` in the same folder and `swift-format format` on each file.

## Formatter

State: complete, and used by `rasp fmt`. Nothing is downloaded and no Swift toolchain is needed. A second run changes nothing in any file that this crate formats: `format` repeats the pass until the text is stable. swift-format itself is not stable on some files; there this crate writes the text on which swift-format settles.

### Bugs of swift-format 6.4.4

This crate differs on purpose in these cases.

| #   | What swift-format does                                                                                                                                                                              | Example                                                                                                                            | What this crate does                                                                                                                                                             |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | Rules delete comments: merged duplicate imports, `fallthrough` cases, parentheses around conditions                                                                                                 | `case 1: // note` followed by `fallthrough`                                                                                        | Skips that rule in the file                                                                                                                                                      |
| 2   | Glues words of attributes and generic clauses together, so the code does not parse any more                                                                                                         | `reversewhere`, `Collectionwhere`, `notEscapingself`                                                                               | Writes a space                                                                                                                                                                   |
| 3   | Writes `A< >` as `A<>`, which is an operator                                                                                                                                                        | `Outer< >.self` becomes `Outer<>.self`                                                                                             | Writes `A< >`                                                                                                                                                                    |
| 4   | Leaves a space between `.` and a comment, so the code does not parse any more                                                                                                                       | `print(a . /*note*/b)` becomes `print(a. /*note*/b)`                                                                               | Leaves the file as it is and says why                                                                                                                                            |
| 5   | Moves lines of a multi-line interpolation left of the string around them, which is an error                                                                                                         | `\(` and `)` on different lines of a `"""` string                                                                                  | Moves the lines with the string                                                                                                                                                  |
| 6   | Removes a semicolon or parentheses that the code needs                                                                                                                                              | `return;` and then `g()` becomes `return` with the value `g()`                                                                     | Keeps them                                                                                                                                                                       |
| 7   | Breaks a line before an operator, which gives the operator another meaning                                                                                                                          | `...x` at the start of a line                                                                                                      | Keeps the operator with its value                                                                                                                                                |
| 8   | Removes blank lines with spaces when `respectsExistingLineBreaks` is off and `indentBlankLines` is on                                                                                               | the second run removes the blank lines of the first run                                                                            | Keeps them                                                                                                                                                                       |
| 9   | Adds one more `\` line to a long string on every run with `reflowMultilineStringLiterals: onlyLinesOverLength`                                                                                      | a line longer than the limit that ends with `\`                                                                                    | Does not add the line                                                                                                                                                            |
| 10  | Joins `#endif` to the attribute after it                                                                                                                                                            | `#endif@available(...)`                                                                                                            | Keeps the line break                                                                                                                                                             |
| 11  | Joins a comment to the `#!` line above it                                                                                                                                                           | `#!/usr/bin/env swift// note`                                                                                                      | Keeps the line break                                                                                                                                                             |
| 12  | Breaks a trailing closure in the condition of an `if`, so the code does not parse any more                                                                                                          | `if a.contains { $0` + newline + `== b }`                                                                                          | Leaves the file as it is and says why                                                                                                                                            |
| 13  | `NoLabelsInCasePatterns` drops the label of `case let .a(b, c: c)`, which then matches other cases                                                                                                  | `case let .meeting(meeting, syncUp: syncUp):`                                                                                      | Keeps the label                                                                                                                                                                  |
| 14  | Reads a `"""` string of a file with CRLF line ends as lines without an end, so the code does not parse any more, and moves comments to another declaration when it sorts the imports of such a file | any `"""` string with CRLF; `import B`, `/// Doc of A.` and `struct A {}` with CRLF                                                | Formats the text with LF line ends                                                                                                                                               |
| 15  | Writes `Optional<P & Q>` as `P & Q?`, which is an error                                                                                                                                             | `var a: Optional<P & Q>`                                                                                                           | Writes `(P & Q)?`                                                                                                                                                                |
| 16  | Moves an assignment out of `return` although its result may be used                                                                                                                                 | `return d += {}` in a function with the result `Int?`; `return a?.b = 1` in a closure, whose result `()?` tells whether `a` is nil | Keeps `return` with any assignment in a body with a result. In a closure without a written result it keeps `return` with a compound assignment such as `+=` or an optional chain |
| 17  | Joins an empty branch of an `#if` around attributes to the lines after it, so the code does not parse any more                                                                                      | `#if A`, `#else`, `@_spi(B)` and `#endif` on lines of their own become one line                                                    | Keeps the line breaks                                                                                                                                                            |
| 18  | Breaks a line before the `?` of an optional chain, so the code does not parse any more                                                                                                              | `(a ?? b)?.c` when only the `?` is over the limit                                                                                  | Leaves the file as it is and says why                                                                                                                                            |
| 19  | Repeats a comment between the shared words of several cases or variables, and a line comment then swallows code                                                                                     | `case /* sides */ a, b = 2` becomes `case /* sides */ a` and `case /* sides */ b = 2`                                              | Keeps the comment in the first declaration only                                                                                                                                  |

swift-format writes nothing, neither an error nor the text, for a file with a non-breaking space or a NUL character between its words, and still succeeds. rasp leaves the file as it is too and reports the character as an error. The linter accepts both characters, as the compiler does.

A file is also left as it is when `maximumBlankLines` is 0, `respectsExistingLineBreaks` is off and an ignore comment stands behind blank lines that swift-format cannot keep.

The comments and the code of every file are compared before and after, so a case that is not in this list leaves the file as it is too.

## Rules of swift-format that only report

State: all 18 are finished, and `rasp lint` uses them as `swift-format/<rule>`. `format::lint` finds them with the messages of swift-format, and `// swift-format-ignore` works as in the formatter; for `UseSynthesizedInitializer` and `AmbiguousTrailingClosureOverload` it counts at the finding, where swift-format wants it at the surrounding type. Columns count UTF-16 units, as for the rules of SwiftLint, where swift-format counts bytes. `BeginDocumentationCommentWithOneLineSummary` splits sentences at a period and a space, as swift-format does on Linux; on macOS swift-format asks the system instead. `tests/swift_parity.rs` turns all 18 on, for more than 2,000 examples of SwiftLint and for samples of each rule, and compares rule, place and message with the official binary. One message differs: swift-format writes a blank after the name of some variables, as in `'width '`, and rasp leaves it out.

## Linter

State: all default rules and all opt-in rules are finished, 250 in all. `rasp lint` and `rasp doctor` use them without a download. The engine is finished: configuration files (nested, parent and child), `swiftlint:` comments, reports and fixes. Fixes repeat until a second run changes nothing. A fix that would not parse, or that changes more of the code than its rule may, is left out.

The tables compare every rule that needs no compiler, with its default options (`opt_in_rules: [all]`), on the 82 repositories of the corpus with 60 to 700 Swift files that SwiftLint finishes without a crash: 20,350 files. Findings are compared as a set of file, line, column, severity and message. 2,347,197 official findings, 2,346,984 the same here, 213 only official, 263 only here. Every difference is a bug of SwiftLint listed below. The eleven rules of the next table and `superfluous_disable_command` count as they do when a configuration names them.

### What the formatter writes

Eleven default rules of SwiftLint reject code that swift-format writes. This crate does not report the code of the second column, and `fix` leaves it as it is, unless the configuration names the rule: with options of its own, or in `only_rules` or `opt_in_rules`. Then the rule works as in SwiftLint. Everything else these rules find is always reported.

For `opening_brace`, `closure_parameter_position`, `function_name_whitespace`, `vertical_parameter_alignment`, `attribute_name_spacing` and `statement_position` the formatter itself is asked, with the settings of `[fmt.swift]` or `.swift-format` that count for the file: a finding is left out only where the formatter leaves the line breaks as they are. For `opening_brace` the question is skipped where the length of the line and the breaks in it already settle what the formatter does, and otherwise it is asked about the one declaration or statement around the brace. The formatter also keeps a break after `func` that nothing needs, so the name of a function is put beside `func` first, and the finding is left out only when the formatter moves the name down again.

| Rule                         | What swift-format writes                                                          |
| ---------------------------- | --------------------------------------------------------------------------------- |
| trailing_comma               | A comma after the last element when the closing bracket is on another line        |
| opening_brace                | `{` below a signature or a condition over several lines or as long as the line    |
| closure_parameter_position   | The captures and parameters of a closure on the line below its `{`                |
| function_name_whitespace     | The name of a function on the line below `func`, when both do not fit on one line |
| colon                        | No space after the colon in `let (a:b) = c` and `case let a:B = c`                |
| vertical_parameter_alignment | A parameter on the last line of the wrapped parameter before it                   |
| attribute_name_spacing       | The type of `@escaping` on the next line                                          |
| statement_position           | `else` and `catch` below the `}`, with `lineBreakBeforeControlFlowKeywords`       |
| switch_case_alignment        | `case` deeper than its `switch`, with `indentSwitchCaseLabels`                    |
| trailing_whitespace          | The indentation of an empty line, with `indentBlankLines`                         |
| vertical_whitespace          | As many empty lines as `maximumBlankLines` allows                                 |

`superfluous_disable_command` says nothing about a command for a rule whose findings the formatter repairs, such as `line_length` or `comma`, because a command that was needed before is often not needed after. It reports these too when the configuration names `superfluous_disable_command` itself.

`tests/formatted.rs` formats a sample for each of them and lints the result.

### Default rules: 101

| Rule                                    | Official findings | Same here | Only official | Only here |
| --------------------------------------- | ----------------: | --------: | ------------: | --------: |
| line_length                             |            65,374 |    65,374 |             0 |         0 |
| trailing_whitespace                     |            56,775 |    56,775 |             0 |         0 |
| identifier_name                         |            45,183 |    45,183 |             0 |         0 |
| trailing_comma                          |            15,113 |    15,113 |             0 |         0 |
| colon                                   |            13,115 |    13,115 |             0 |         0 |
| comment_spacing                         |            11,204 |    11,204 |             0 |         0 |
| opening_brace                           |             7,585 |     7,585 |             0 |         0 |
| function_body_length                    |             5,118 |     5,118 |             0 |         0 |
| nesting                                 |             4,337 |     4,337 |             0 |         0 |
| force_try                               |             3,845 |     3,845 |             0 |         0 |
| force_cast                              |             3,632 |     3,632 |             0 |         0 |
| comma                                   |             3,263 |     3,263 |             0 |         0 |
| todo                                    |             2,868 |     2,868 |             0 |         0 |
| file_length                             |             2,551 |     2,551 |             0 |         0 |
| type_name                               |             2,464 |     2,464 |             0 |         0 |
| cyclomatic_complexity                   |             2,217 |     2,217 |             0 |         0 |
| switch_case_alignment                   |             1,990 |     1,990 |             0 |         0 |
| type_body_length                        |             1,927 |     1,927 |             0 |         0 |
| unused_closure_parameter                |             1,903 |     1,903 |             0 |         0 |
| syntactic_sugar                         |             1,638 |     1,638 |             0 |         0 |
| implicit_optional_initialization        |             1,554 |     1,554 |             0 |         0 |
| vertical_whitespace                     |             1,438 |     1,438 |             0 |         0 |
| closure_parameter_position              |             1,276 |     1,276 |             0 |         0 |
| large_tuple                             |             1,129 |     1,129 |             0 |         0 |
| optional_data_string_conversion         |               847 |       847 |             0 |         0 |
| function_parameter_count                |               767 |       767 |             0 |         0 |
| non_optional_string_data_conversion     |               732 |       732 |             0 |         0 |
| blanket_disable_command                 |               692 |       692 |             0 |         0 |
| orphaned_doc_comment                    |               617 |       617 |             0 |         0 |
| function_name_whitespace                |               580 |       580 |             0 |         0 |
| private_over_fileprivate                |               530 |       530 |             0 |         0 |
| xctfail_message                         |               471 |       471 |             0 |         0 |
| for_where                               |               451 |       451 |             0 |         0 |
| redundant_discardable_let               |               438 |       438 |             0 |         0 |
| void_return                             |               414 |       414 |             0 |         0 |
| statement_position                      |               409 |       409 |             0 |         0 |
| multiple_closures_with_trailing_closure |               368 |       368 |             0 |         0 |
| redundant_void_return                   |               303 |       302 |             1 |         0 |
| no_fallthrough_only                     |               301 |       301 |             0 |         0 |
| deployment_target                       |               296 |       296 |             0 |         0 |
| empty_enum_arguments                    |               282 |       282 |             0 |         0 |
| trailing_newline                        |               271 |       271 |             0 |         0 |
| control_statement                       |               250 |       250 |             0 |         0 |
| vertical_parameter_alignment            |               250 |       250 |             0 |         0 |
| mark                                    |               239 |       239 |             0 |         0 |
| unneeded_override                       |               215 |       215 |             0 |         0 |
| implicit_getter                         |               209 |       209 |             0 |         0 |
| shorthand_operator                      |               203 |       203 |             0 |         0 |
| trailing_semicolon                      |               172 |       172 |             0 |         0 |
| empty_parentheses_with_trailing_closure |               162 |       162 |             0 |         0 |
| unused_optional_binding                 |               155 |       155 |             0 |         0 |
| duplicate_imports                       |               135 |       135 |             0 |         0 |
| duplicated_key_in_dictionary_literal    |               128 |       128 |             0 |         0 |
| redundant_string_enum_value             |               126 |       126 |             0 |         0 |
| superfluous_disable_command             |               121 |       121 |             0 |         0 |
| static_over_final_class                 |               118 |       118 |             0 |         0 |
| return_arrow_whitespace                 |               117 |       117 |             0 |         0 |
| unneeded_synthesized_initializer        |               117 |       117 |             0 |         0 |
| computed_accessors_order                |               107 |       107 |             0 |         0 |
| unneeded_break_in_switch                |                97 |        97 |             0 |         0 |
| legacy_constructor                      |                91 |        91 |             0 |         0 |
| unused_setter_value                     |                86 |        86 |             0 |         0 |
| legacy_random                           |                74 |        74 |             0 |         0 |
| generic_type_name                       |                60 |        60 |             0 |         0 |
| inclusive_language                      |                59 |        59 |             0 |         0 |
| legacy_swiftui_aspect_ratio             |                55 |        55 |             0 |         0 |
| redundant_objc_attribute                |                42 |        42 |             0 |         0 |
| no_space_in_method_call                 |                41 |        41 |             0 |         0 |
| prefer_type_checking                    |                38 |        38 |             0 |         0 |
| compiler_protocol_init                  |                29 |        29 |             0 |         0 |
| closing_brace                           |                26 |        26 |             0 |         0 |
| reduce_boolean                          |                26 |        26 |             0 |         0 |
| class_delegate_protocol                 |                25 |        25 |             0 |         0 |
| block_based_kvo                         |                23 |        23 |             0 |         0 |
| redundant_sendable                      |                18 |        18 |             0 |         0 |
| void_function_in_ternary                |                17 |        17 |             0 |         0 |
| is_disjoint                             |                14 |        14 |             0 |         0 |
| leading_whitespace                      |                14 |        14 |             0 |         0 |
| duplicate_conditions                    |                13 |        13 |             0 |         0 |
| legacy_hashing                          |                13 |        13 |             0 |         0 |
| unavailable_condition                   |                13 |        13 |             0 |         0 |
| legacy_nsgeometry_functions             |                 9 |         9 |             0 |         0 |
| unused_enumerated                       |                 8 |         8 |             0 |         0 |
| unused_control_flow_label               |                 7 |         7 |             0 |         0 |
| discouraged_direct_init                 |                 3 |         3 |             0 |         0 |
| legacy_constant                         |                 3 |         3 |             0 |         0 |
| private_unit_test                       |                 3 |         3 |             0 |         0 |
| nsobject_prefer_isequal                 |                 2 |         2 |             0 |         0 |
| attribute_name_spacing                  |                 1 |         1 |             0 |         0 |
| legacy_cggeometry_functions             |                 1 |         1 |             0 |         0 |
| protocol_property_accessors_order       |                 1 |         1 |             0 |         0 |

No finding in these repositories: `duplicate_enum_cases`, `dynamic_inline`, `empty_parameters`, `invalid_swiftlint_command`, `invisible_character`, `notification_center_detachment`, `ns_number_init_as_function_reference`, `redundant_set_access_control`, `self_in_property_initialization`, `valid_ibinspectable`.

### Opt-in rules: 149

| Rule                                     | Official findings | Same here | Only official | Only here |
| ---------------------------------------- | ----------------: | --------: | ------------: | --------: |
| contrasted_opening_brace                 |           602,192 |   602,192 |             0 |         0 |
| explicit_type_interface                  |           293,319 |   293,319 |             0 |         0 |
| explicit_acl                             |           181,690 |   181,690 |             0 |         0 |
| indentation_width                        |           177,819 |   177,819 |             0 |         0 |
| no_magic_numbers                         |           142,516 |   142,516 |             0 |         0 |
| prefer_nimble                            |            82,987 |    82,987 |             0 |         0 |
| type_contents_order                      |            55,319 |    55,319 |             0 |         0 |
| multiline_arguments_brackets             |            34,478 |    34,478 |             0 |         0 |
| vertical_whitespace_between_cases        |            30,522 |    30,522 |             0 |         0 |
| number_separator                         |            26,264 |    26,264 |             0 |         0 |
| attributes                               |            22,527 |    22,527 |             0 |         0 |
| force_unwrapping                         |            21,873 |    21,873 |             0 |         0 |
| explicit_top_level_acl                   |            20,982 |    20,982 |             0 |         0 |
| multiline_arguments                      |            18,355 |    18,355 |             0 |         0 |
| switch_case_on_newline                   |            18,038 |    18,038 |             0 |         0 |
| missing_docs                             |            16,310 |    16,310 |             0 |         0 |
| unused_parameter                         |            15,884 |    15,869 |            15 |        30 |
| conditional_returns_on_newline           |            14,908 |    14,908 |             0 |         0 |
| anonymous_argument_in_multiline_closure  |            13,975 |    13,975 |             0 |         0 |
| implicit_return                          |            13,954 |    13,954 |             0 |         0 |
| one_declaration_per_file                 |            13,424 |    13,424 |             0 |         0 |
| prefer_self_in_static_references         |            13,213 |    13,213 |             0 |         0 |
| required_deinit                          |            12,007 |    12,007 |             0 |         0 |
| file_header                              |            11,301 |    11,301 |             0 |         0 |
| sorted_enum_cases                        |            10,734 |    10,734 |             0 |         0 |
| variable_shadowing                       |            10,205 |    10,205 |             0 |         0 |
| discouraged_default_parameter            |             9,637 |     9,637 |             0 |         0 |
| file_types_order                         |             8,699 |     8,699 |             0 |         0 |
| multiline_call_arguments                 |             8,557 |     8,557 |             0 |         0 |
| no_grouping_extension                    |             7,906 |     7,906 |             0 |         0 |
| vertical_whitespace_opening_braces       |             7,666 |     7,666 |             0 |         0 |
| explicit_enum_raw_value                  |             7,552 |     7,552 |             0 |         0 |
| trailing_closure                         |             6,836 |     6,836 |             0 |         0 |
| unneeded_throws_rethrows                 |             5,782 |     5,782 |             0 |         0 |
| no_empty_block                           |             5,748 |     5,748 |             0 |         0 |
| pattern_matching_keywords                |             5,741 |     5,741 |             0 |         0 |
| sorted_imports                           |             5,667 |     5,667 |             0 |         0 |
| extension_access_modifier                |             5,515 |     5,515 |             0 |         0 |
| multiline_parameters_brackets            |             4,876 |     4,876 |             0 |         0 |
| superfluous_else                         |             4,786 |     4,786 |             0 |         0 |
| file_name                                |             4,692 |     4,692 |             0 |         0 |
| strict_fileprivate                       |             4,449 |     4,449 |             0 |         0 |
| legacy_objc_type                         |             4,211 |     4,211 |             0 |         0 |
| prefixed_toplevel_constant               |             3,958 |     3,958 |             0 |         0 |
| prefer_condition_list                    |             3,857 |     3,855 |             2 |         2 |
| discouraged_optional_collection          |             3,797 |     3,797 |             0 |         0 |
| closure_body_length                      |             3,685 |     3,685 |             0 |         0 |
| shorthand_optional_binding               |             3,595 |     3,595 |             0 |         0 |
| let_var_whitespace                       |             3,319 |     3,319 |             0 |         0 |
| redundant_self                           |             3,236 |     3,236 |             0 |         0 |
| nimble_operator                          |             3,085 |     3,085 |             0 |         0 |
| prefer_key_path                          |             2,939 |     2,939 |             0 |         0 |
| vertical_whitespace_closing_braces       |             2,802 |     2,802 |             0 |         0 |
| multiline_function_chains                |             2,716 |     2,716 |             0 |         0 |
| implicitly_unwrapped_optional            |             2,563 |     2,563 |             0 |         0 |
| xct_specific_matcher                     |             2,554 |     2,554 |             0 |         0 |
| nslocalizedstring_require_bundle         |             2,527 |     2,527 |             0 |         0 |
| vertical_parameter_alignment_on_call     |             2,511 |     2,511 |             0 |         0 |
| lower_acl_than_parent                    |             2,493 |     2,493 |             0 |         0 |
| modifier_order                           |             2,436 |     2,436 |             0 |         0 |
| redundant_type_annotation                |             2,432 |     2,432 |             0 |         0 |
| function_default_parameter_at_end        |             2,091 |     2,091 |             0 |         0 |
| operator_usage_whitespace                |             2,045 |     2,045 |             0 |         0 |
| async_without_await                      |             1,919 |     1,919 |             0 |         0 |
| unneeded_parentheses_in_closure_argument |             1,892 |     1,892 |             0 |         0 |
| multiline_literal_brackets               |             1,845 |     1,845 |             0 |         0 |
| no_extension_access_modifier             |             1,561 |     1,561 |             0 |         0 |
| discouraged_optional_boolean             |             1,543 |     1,543 |             0 |         0 |
| test_case_accessibility                  |             1,539 |     1,539 |             0 |         0 |
| period_spacing                           |             1,511 |     1,323 |           188 |       188 |
| multiline_parameters                     |             1,303 |     1,303 |             0 |         0 |
| empty_count                              |             1,220 |     1,219 |             1 |         0 |
| prohibited_interface_builder             |             1,203 |     1,203 |             0 |         0 |
| unavailable_function                     |             1,125 |     1,125 |             0 |         0 |
| direct_return                            |             1,039 |     1,039 |             0 |         0 |
| incompatible_concurrency_annotation      |             1,003 |     1,003 |             0 |         0 |
| return_value_from_void_function          |               994 |       993 |             1 |         0 |
| private_outlet                           |               860 |       860 |             0 |         0 |
| final_test_case                          |               787 |       787 |             0 |         0 |
| fatal_error_message                      |               744 |       744 |             0 |         0 |
| closure_end_indentation                  |               694 |       694 |             0 |         0 |
| strong_iboutlet                          |               685 |       685 |             0 |         0 |
| accessibility_label_for_image            |               667 |       662 |             5 |        43 |
| convenience_type                         |               582 |       582 |             0 |         0 |
| closure_spacing                          |               580 |       580 |             0 |         0 |
| static_operator                          |               510 |       510 |             0 |         0 |
| empty_string                             |               476 |       476 |             0 |         0 |
| unneeded_escaping                        |               473 |       473 |             0 |         0 |
| collection_alignment                     |               462 |       462 |             0 |         0 |
| fallthrough                              |               446 |       446 |             0 |         0 |
| empty_collection_literal                 |               442 |       442 |             0 |         0 |
| discouraged_none_name                    |               417 |       417 |             0 |         0 |
| local_doc_comment                        |               409 |       409 |             0 |         0 |
| literal_expression_end_indentation       |               401 |       401 |             0 |         0 |
| untyped_error_in_catch                   |               364 |       364 |             0 |         0 |
| object_literal                           |               317 |       317 |             0 |         0 |
| explicit_init                            |               284 |       284 |             0 |         0 |
| private_action                           |               284 |       284 |             0 |         0 |
| single_test_class                        |               275 |       275 |             0 |         0 |
| private_swiftui_state                    |               272 |       272 |             0 |         0 |
| unowned_variable_capture                 |               258 |       258 |             0 |         0 |
| override_in_extension                    |               256 |       256 |             0 |         0 |
| optional_enum_case_matching              |               253 |       253 |             0 |         0 |
| identical_operands                       |               246 |       246 |             0 |         0 |
| legacy_multiple                          |               244 |       244 |             0 |         0 |
| first_where                              |               184 |       184 |             0 |         0 |
| nslocalizedstring_key                    |               170 |       170 |             0 |         0 |
| balanced_xctest_lifecycle                |               147 |       147 |             0 |         0 |
| quick_discouraged_call                   |               147 |       147 |             0 |         0 |
| shorthand_argument                       |               147 |       147 |             0 |         0 |
| prefer_asset_symbols                     |               140 |       140 |             0 |         0 |
| accessibility_trait_for_button           |               134 |       134 |             0 |         0 |
| non_overridable_class_declaration        |               120 |       120 |             0 |         0 |
| array_init                               |               113 |       113 |             0 |         0 |
| redundant_nil_coalescing                 |               108 |       108 |             0 |         0 |
| raw_value_for_camel_cased_codable_enum   |               105 |       105 |             0 |         0 |
| comma_inheritance                        |               104 |       104 |             0 |         0 |
| unhandled_throwing_task                  |                96 |        96 |             0 |         0 |
| weak_delegate                            |                87 |        87 |             0 |         0 |
| toggle_bool                              |                85 |        85 |             0 |         0 |
| discarded_notification_center_observer   |                84 |        84 |             0 |         0 |
| private_subject                          |                75 |        75 |             0 |         0 |
| contains_over_first_not_nil              |                73 |        73 |             0 |         0 |
| empty_xctest_method                      |                72 |        72 |             0 |         0 |
| yoda_condition                           |                70 |        70 |             0 |         0 |
| discouraged_assert                       |                69 |        69 |             0 |         0 |
| reduce_into                              |                69 |        69 |             0 |         0 |
| legacy_uigraphics_function               |                62 |        62 |             0 |         0 |
| enum_case_associated_values_count        |                60 |        60 |             0 |         0 |
| prefer_zero_over_explicit_init           |                59 |        59 |             0 |         0 |
| joined_default_parameter                 |                50 |        50 |             0 |         0 |
| self_binding                             |                49 |        49 |             0 |         0 |
| prefer_self_type_over_type_of_self       |                46 |        46 |             0 |         0 |
| overridden_super_call                    |                44 |        44 |             0 |         0 |
| contains_over_range_nil_comparison       |                38 |        38 |             0 |         0 |
| discouraged_object_literal               |                36 |        36 |             0 |         0 |
| contains_over_filter_is_empty            |                34 |        34 |             0 |         0 |
| redundant_final                          |                24 |        24 |             0 |         0 |
| sorted_first_last                        |                24 |        24 |             0 |         0 |
| quick_discouraged_pending_test           |                23 |        23 |             0 |         0 |
| last_where                               |                20 |        20 |             0 |         0 |
| ibinspectable_in_extension               |                19 |        19 |             0 |         0 |
| prohibited_super_call                    |                18 |        18 |             0 |         0 |
| quick_discouraged_focused_test           |                17 |        17 |             0 |         0 |
| contains_over_filter_count               |                13 |        13 |             0 |         0 |
| file_name_no_space                       |                13 |        13 |             0 |         0 |
| flatmap_over_map_reduce                  |                 3 |         3 |             0 |         0 |

No finding in these repositories: `expiring_todo`, `required_enum_case`.

The examples of the documentation of each finished rule, with the result of the official binary, are in `tests/lint` and run with the tests of the crate.

### Bugs of SwiftLint 0.65.1

**Findings that this crate does not copy**

| Rule                                                          | What SwiftLint does                                                                                                                                                              | What this crate does             |
| ------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------- |
| all rules                                                     | On Linux every line of a file with CRLF line ends counts twice                                                                                                                   | Reports the real line            |
| class_delegate_protocol                                       | Misses protocols inside a type: `enum A { protocol BDelegate {} }`                                                                                                               | Reports them                     |
| empty_count                                                   | Treats a local `count` inside `#if` or `#else` as local or not depending on other functions of the file (1 finding)                                                              | Does not report a local `count`  |
| identifier_name, others                                       | Tests characters outside the basic plane by their low 16 bits: `𝛁x` passes as a letter, real letters such as U+10000 do not                                                      | Uses the Unicode categories      |
| implicit_optional_initialization                              | With `style: never`, reports `var a: Int? = 1`, which has a value                                                                                                                | Does not report it               |
| file_length                                                   | Reports nothing for an empty file with a limit of 0                                                                                                                              | Reports it                       |
| function_name_whitespace                                      | Reports `func a // foo` before a parameter list on the next line; each fix adds one more space to the comment                                                                    | Does not report it               |
| line_length                                                   | `ignores_urls` gives up on `"ph://\(aaaaaaaaaaaaaaaaaa)"` after exponential backtracking                                                                                         | Finds the URL in linear time     |
| line_length                                                   | Crashes on an invalid pattern in `excluded_lines_patterns`                                                                                                                       | Skips the pattern                |
| redundant_void_return                                         | Reports `subscript(i: Int) -> Void`, where the type is mandatory                                                                                                                 | Does not report it               |
| static_operator                                               | Reports a static function in code that does not parse as a type                                                                                                                  | Does not report it               |
| todo                                                          | `only: []` matches at every word                                                                                                                                                 | Reports nothing                  |
| unused_closure_parameter                                      | Reports `{ a in if let a { } }`, where `a` is used                                                                                                                               | Does not report it               |
| unused_enumerated                                             | Misses the second call of `a.enumerated().map { $0.offset }.enumerated().map { $1 }`                                                                                             | Reports both                     |
| vertical_whitespace                                           | Counts one line too many when the file starts with an empty line                                                                                                                 | Reports the real line and count  |
| accessibility_label_for_image, accessibility_trait_for_button | Give up after about 20 levels of syntax and after a nested type; the first crashes on 60 nested stacks                                                                           | Look at every level              |
| expiring_todo                                                 | Wrong column for a date on a following comment line and after characters outside ASCII; crashes on empty delimiters                                                              | Reports the place of the date    |
| file_name                                                     | Crashes on an invalid `prefix_pattern` or `suffix_pattern`                                                                                                                       | Ignores the pattern              |
| local_doc_comment                                             | Reports the same comment twice in nested functions                                                                                                                               | Reports it once                  |
| operator_usage_whitespace                                     | Crashes with `lines_look_around: 0`                                                                                                                                              | Accepts it                       |
| period_spacing                                                | Counts bytes instead of characters: wrong column after characters outside ASCII                                                                                                  | Reports the real column          |
| prefer_condition_list                                         | Wrong column for one of the operators of a nested condition (1 finding)                                                                                                          | Reports the real column          |
| return_value_from_void_function                               | Reports `return 1` in a subscript or accessor of a type inside a function without a result                                                                                       | Does not report it               |
| sorted_imports                                                | Crashes on `import B; import A`                                                                                                                                                  | Reports it                       |
| unneeded_escaping                                             | Looks only at the getter of a subscript                                                                                                                                          | Looks at every accessor          |
| unused_parameter                                              | Counts a parameter as used when a local name shadows it and is read twice                                                                                                        | Reports the parameter            |
| unused_parameter, unused_closure_parameter                    | Report `func f(@W a: Int) { $a }`, `{ $a in a }` and `{ (@W a: Int) in _a }`, where the parameter is used through another name of its property wrapper. The fix removes the name | Do not report them               |
| vertical_whitespace_between_cases                             | With `separation: never`, also reports empty lines before the `switch`, and some lines twice                                                                                     | Reports lines between cases once |

**Fixes that this crate does not copy**, because they lose code or comments or do not compile. The finding stays; the fix is corrected or left out.

| Rule                                                     | What SwiftLint writes                                                                                                                                                                              |
| -------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| many rules                                               | Deletes comments inside the replaced code; after `// swiftlint:disable:this` it often fixes nothing in the rest of the file                                                                        |
| colon                                                    | `let a` + newline + `:Int` becomes `let a:  :Int`                                                                                                                                                  |
| comment_spacing                                          | `//` before a combining accent becomes `/ /`, which is no comment                                                                                                                                  |
| control_statement                                        | `catch (a) where b` becomes `catch awhere b`; `guard(a)else{}` becomes `guard aelse{}`                                                                                                             |
| duplicate_imports                                        | Removes `@testable` and `@_exported` imports next to a plain one, and imports that are otherwise only inside `#if`                                                                                 |
| empty_count                                              | `count < 0` becomes `!isEmpty`, `count >= 0` becomes `isEmpty`, `x?.count == 0` becomes `x?.isEmpty`; `var isEmpty: Bool { count == 0 }` becomes `var isEmpty: Bool { isEmpty }`, which never ends |
| empty_parameters                                         | `(Void) -> Int` becomes `() -> Int`, which stops `{ _ in 1 }` and `f(())` from compiling                                                                                                           |
| implicit_optional_initialization                         | With `style: never`, `var x: Int? = 1` loses its value                                                                                                                                             |
| explicit_init                                            | `{ Type in Type.init(1) }` becomes `{ Type in Type(1) }`, where `Type` is a variable                                                                                                               |
| leading_whitespace                                       | Drops the byte order mark                                                                                                                                                                          |
| legacy_constant                                          | `x.CGRectZero` becomes `x.CGRect.zero`                                                                                                                                                             |
| legacy_cggeometry_functions, legacy_nsgeometry_functions | `NSWidth(a + b)` becomes `a + b.width`                                                                                                                                                             |
| legacy_constructor                                       | `CGPointMake(1, // a` + newline + `2)` moves the label into the comment                                                                                                                            |
| legacy_swiftui_aspect_ratio                              | `.aspectRatio(contentMode: .fit)` without a base loses its period                                                                                                                                  |
| mark                                                     | `// MARKETPLACE is` becomes `// MARK: TPLACE is`                                                                                                                                                   |
| opening_brace                                            | `if a // x` + newline + `{ b }` becomes `if a { // x b }`                                                                                                                                          |
| private_over_fileprivate                                 | `internal fileprivate(set) var x` loses `(set)`                                                                                                                                                    |
| private_swiftui_state                                    | `@State` at the end of a line becomes `@Stateprivate`                                                                                                                                              |
| private_unit_test                                        | Removes `private` from test functions in classes that are no tests                                                                                                                                 |
| protocol_property_accessors_order                        | `{set get}` becomes `{getset }`                                                                                                                                                                    |
| redundant_discardable_let                                | `struct A { let _ = f() }` becomes `_ = f()`; inside a result builder `_ = f()` does not compile                                                                                                   |
| redundant_sendable                                       | `actor S<T>: Sendable // d` becomes `actor S // d<T>`                                                                                                                                              |
| redundant_void_return                                    | `{ a->Void in }` becomes `{ ain }`                                                                                                                                                                 |
| syntactic_sugar                                          | `Optional<() -> Void>` becomes `() -> Void?`; `Array<Int,>` becomes `[Int,]`; `case Optional<Int>.some(let v)` becomes `case Int?.some(let v)`, which does not compile                             |
| trailing_semicolon                                       | `foo;` + newline + `{ b }` becomes one call with a closure                                                                                                                                         |
| unneeded_break_in_switch                                 | Formats the whole case again; here only the `break` goes                                                                                                                                           |
| unneeded_override                                        | `override func a() { super.a() }; func b() {}` becomes `; func b() {}`                                                                                                                             |
| unneeded_synthesized_initializer                         | Removes initializers that the lint does not report, and deletes documentation comments                                                                                                             |
| untyped_error_in_catch                                   | `catch let e { print(e) }` becomes `catch { print(e) }`                                                                                                                                            |
| vertical_whitespace                                      | Also changes regions that a comment disables                                                                                                                                                       |
| trailing_whitespace                                      | Also removes the blanks at the end of a line of a `"""` string or a `#/` regular expression, which changes what it means                                                                           |
| async_without_await, unneeded_throws_rethrows            | `func f()throws{ }` becomes `func f({ }`; the type of a stored value loses its effect                                                                                                              |
| closure_spacing                                          | Adds a third space to two spaces                                                                                                                                                                   |
| contrasted_opening_brace                                 | Puts a line break into a string of one line: `"\(a.map { b })"`                                                                                                                                    |
| direct_return                                            | `case 1: let b = 1; return b; default:` becomes `return 1default:`                                                                                                                                 |
| final_test_case, strong_iboutlet                         | `private` + newline + `class A` becomes `privatefinal` + newline + `class A`; `@IBOutlet` + newline + `weak var` becomes `@IBOutletvar`                                                            |
| implicit_return                                          | `return(1)` becomes `1)`                                                                                                                                                                           |
| modifier_order                                           | `final distributed public func` loses `distributed`; `override` + newline + `public static` becomes `overridepublic static`                                                                        |
| nimble_operator                                          | `expect(a).to(equal(b == c))` becomes `expect(a) == b == c`                                                                                                                                        |
| optional_enum_case_matching                              | `.a?where b` becomes `.awhere b`                                                                                                                                                                   |
| period_spacing                                           | Deletes the wrong characters after characters outside ASCII                                                                                                                                        |
| prefer_condition_list                                    | `if(a && b)` becomes `ifa, b`; removes parentheses that the lint does not report; hangs on `if a && (b, c) {}`                                                                                     |
| prefer_key_path                                          | `.map { $0.provideScope(for:testCase:performing:) }` becomes `.map(\.provideScope)`                                                                                                                |
| prefer_self_in_static_references                         | Replaces names that a local type shadows, also when it is declared later or inside `#if`                                                                                                           |
| redundant_self                                           | `#selector(self.a(_:))` becomes `#selector(a)`; `b(self.a(c:))` becomes `b(a)`; `self.a` becomes `a` beside a local `a` that takes its place, also inside the accessors of `a`                     |
| return_value_from_void_function                          | `get { return nil }` in a type inside a function becomes `get { nil` + newline + `return }`; repeats the comment behind `return`                                                                   |
| self_binding                                             | Renames the new name but not its uses                                                                                                                                                              |
| sorted_imports                                           | Joins a comment and an import into one line; moves `swiftlint:` comments                                                                                                                           |
| superfluous_else                                         | `if a { return } else { b() }` becomes `if a { return }b()`                                                                                                                                        |
| test_case_accessibility                                  | `public func a()` becomes `private public func a()`; `@objc func a()` becomes `private @objc func a()`, which does not parse                                                                       |
| trailing_closure                                         | `a(b, c: { d }) // e` becomes `a(b) // e { d }`; `a({ c }) ?? d` becomes `a { c }?? d`                                                                                                             |
| unneeded_escaping                                        | Removes `@escaping` from a closure that is passed on through a cast: `g(c as Any)`, or stored in a variable with a type, and from a method that overrides another one                              |
| unneeded_parentheses_in_closure_argument                 | `{ (b c) in }` loses a name; `{ (self, a) in }` becomes `{ self, a in }`, which does not parse                                                                                                     |
| unused_parameter                                         | `{ a in }` becomes `{ a _ in }`; `subscript(a: Int)` gets a label; `func == (a: A, b: A)` becomes `func == (a _: A, b _: A)`, which is an error                                                    |
| comma, empty_enum_arguments                              | `a /* b */, c` and `.a( /* b */_)` lose the comment                                                                                                                                                |
| unused_closure_parameter                                 | `{ a in if let a { } }` becomes `{ _ in if let a { } }`                                                                                                                                            |

**Fixes that differ because SwiftLint's can change a program.** Neither tool knows the types. SwiftLint rewrites anyway; rasp keeps the finding and rewrites only where the result means the same without them.

No fix at all:

| Rule                             | Why                                                                                                                                                            |
| -------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| async_without_await              | A subclass may override the method, a synchronous function may have the same name, and a `nonisolated` function moves to the caller                            |
| empty_count                      | A type may have a `count` and no `isEmpty`                                                                                                                     |
| final_test_case                  | Another file, or the same one, may subclass the class                                                                                                          |
| invisible_character              | Removing the character changes the value of the string                                                                                                         |
| joined_default_parameter         | A type may have its own default separator, and a nested array gets another result type                                                                         |
| legacy_nsgeometry_functions      | `NSWidth` and its relatives differ from the members on rectangles with a negative size, on disjoint or empty rectangles, and `==` is not there or is ambiguous |
| legacy_swiftui_aspect_ratio      | A type that is no view may have its own `aspectRatio(contentMode:)`                                                                                            |
| prefer_key_path                  | A key path does not convert like a closure, cannot name a method, and can pick another overload                                                                |
| private_swiftui_state            | Callers may set the property through the memberwise initializer                                                                                                |
| private_unit_test                | A method of the class may use a private type, and another file may have a class of the same name                                                               |
| redundant_nil_coalescing         | `x ?? nil` on a double optional removes one level                                                                                                              |
| return_value_from_void_function  | The call may need the return type to be inferred, and a closure on the next line becomes a trailing closure                                                    |
| self_binding                     | Code after the binding may use members without `self.`                                                                                                         |
| strong_iboutlet                  | Removing `weak` changes how long the object lives                                                                                                              |
| test_case_accessibility          | Another file or a protocol may need the member                                                                                                                 |
| trailing_closure                 | Without its label the closure can bind to another parameter                                                                                                    |
| unneeded_escaping                | A local function or variable that uses the closure may escape                                                                                                  |
| unneeded_override                | The override may widen the access of the base method, or keep an initializer                                                                                   |
| unneeded_synthesized_initializer | A property wrapper, an extension or a `private init()` can make the synthesized initializer differ                                                             |
| unneeded_throws_rethrows         | A subclass may override with `throws`, and the type of the function takes part in inference                                                                    |

A fix only in the safe cases:

| Rule                               | What rasp rewrites, and why no more                                                                                                                                                        |
| ---------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| comma_inheritance                  | Not in a class, whose superclass has to come first                                                                                                                                         |
| direct_return                      | One binding without a type, outside closures, whose value is a literal, a name or a member of a name, because the return type picks among overloads                                        |
| duplicate_imports                  | Only an import that repeats another word for word. A scoped import can decide between two modules                                                                                          |
| empty_enum_arguments               | Not in a file that declares `~=`                                                                                                                                                           |
| explicit_init                      | Only after one capitalized name, and not for a single literal, which `T(x)` reads as a literal of `T`                                                                                      |
| implicit_optional_initialization   | Removes `= nil` only from `T?` without a property wrapper, and adds it only to `T?`                                                                                                        |
| implicit_return                    | Only functions, getters, initializers and subscripts without attributes, not in a type that adopts something, never closures. A result builder reads the body differently without `return` |
| legacy_constant                    | `Float(M_PI)` stays, because `Float.pi` is another number                                                                                                                                  |
| legacy_constructor                 | Only when every argument is a literal, a name or a member of a name                                                                                                                        |
| lower_acl_than_parent              | Not in a `@usableFromInline` type, nor in a type that gets its level from a `package extension`                                                                                            |
| non_overridable_class_declaration  | Only in final classes, because a subclass may override a `private(set)` property                                                                                                           |
| optional_enum_case_matching        | Not for `.none?` and `.some?`, which would match the cases of `Optional`                                                                                                                   |
| prefer_condition_list              | Not in a file that declares `&&`                                                                                                                                                           |
| prefer_self_in_static_references   | Only in structs, enums and final classes, not in extensions                                                                                                                                |
| prefer_self_type_over_type_of_self | Only in actors, classes, structs and enums, because `Self` in a protocol extension is the static type                                                                                      |
| prefer_zero_over_explicit_init     | Not in a file that declares a type of that name                                                                                                                                            |
| redundant_self                     | After `[weak self]` only for Swift 5.8 and later, not in a closure nested in such a closure, and never before `newValue`, `oldValue` or `error` where the language binds them              |
| redundant_sendable                 | Not in a class that also names a superclass or a protocol                                                                                                                                  |
| redundant_type_annotation          | Only for a literal, in a file without a `...LiteralType` alias, and for `T(...)` under the annotation `T`                                                                                  |
| redundant_void_return              | Only in function declarations, because a closure then infers another type                                                                                                                  |
| shorthand_optional_binding         | Only for Swift 5.7 and later                                                                                                                                                               |
| sorted_imports                     | Not when a comment in front of the imports names `swift-tools-version`, which has to stay on the first line                                                                                |
| superfluous_else                   | Only when the `else` declares nothing and has no `defer`, and the `if` is not all of its block                                                                                             |
| syntactic_sugar                    | Not for `Optional` on a `var` without a value, which would get `nil`, nor in a file that declares a type of one of these names                                                             |
| toggle_bool                        | Not in a file that declares `!`                                                                                                                                                            |
| unneeded_break_in_switch           | Not in a `switch` that is all of a closure, which would become its value                                                                                                                   |
| untyped_error_in_catch             | Only when the block mentions neither `error` nor the name                                                                                                                                  |

Two things cannot be seen from one file, and rasp applies the fix anyway, as SwiftLint does. `rasp fmt` also writes `[T]` for `Array<T>`, as swift-format does, even where a declaration gives `Array`, `Optional` or `Dictionary` another meaning. A type or operator that another file declares under a name a fix relies on (`Array`, `Optional`, `Dictionary`, `CGPoint`, `&&`, `~=`, `!`) is not found. And `let x: T = T()` loses its annotation even where that initializer is `init!`, which some Objective-C imports are, so `x` becomes optional.

### Not comparable

The five analyzer rules (`capture_variable`, `explicit_self`, `typesafe_array_init`, `unused_declaration`, `unused_import`) need the Swift compiler and only run in `swiftlint analyze`. They are not ported.

### Known small differences of this crate

None of these occur in the files compared above.

- `expiring_todo` compares dates with the current day in UTC, SwiftLint with the day of the local time zone.
- `sorted_enum_cases` and `sorted_imports` may order names with characters outside ASCII in another way.
- rasp runs some regular expressions of custom rules that SwiftLint cannot read and drops with a warning, such as `{a}`, `x{,3}` and `\K`. It cannot read `\X` and `\N{NAME}`: it names the rule and reports the run as incomplete.
- `rasp fmt` leaves a file with CRLF line ends as it is, and says why, when a `#/` regular expression escapes a line end with `\`, because LF line ends would change what it matches.
- `unneeded_escaping` finds a use of a closure when only one of the names has backticks. SwiftLint does not, and its fix then does not compile.
- When a custom rule matches at the very end of a file, or its `capture_group` takes no part in the match, SwiftLint reports line 1 and column 1. rasp reports the place of the match.
- rasp names every unknown option of a rule; SwiftLint names only some of them.
- In `included`, `?` and `[!x]` match a letter outside ASCII; SwiftLint reads bytes on Linux and does not.
- In a chain of calls on a key path, `multiline_function_chains` may see one call more or less.
- `match_kinds` sees names and numbers inside a bare `/regex/` where SourceKit sees nothing or keywords, and the code of an inactive `#if` like any other code.
- A negative limit, such as `warning: -1`, gives a warning and the default options; SwiftLint accepts it.

## Next

`tests/configurations.rs` holds 90 small projects with their configuration files and what SwiftLint reports for them. `tests/swift_parity.rs` compares `rasp fmt` and `rasp lint` with both official binaries on every documented example of every rule.
