# rustfmt parity

Date: 2026-12-22

`crates/rasp-rustfmt` is a port of rustfmt 1.11.0 and of the Rust 1.100.1 lexer, parser and syntax tree it uses. Both are MIT or Apache-2.0. The port is safe Rust that builds on the stable toolchain. `rasp fmt` uses it for every `.rs` file and no longer runs or looks for an external rustfmt.

## Why a port and not another parser

rustfmt decides its output from the compiler's own syntax tree and its spans, and it gives up on a file as soon as the compiler's parser reports an error. No published parser has the same tree, the same spans and the same set of errors, so the compiler's parser is ported together with the formatter. Error recovery is left out: rustfmt discards every file for which recovery is needed.

## Result against stable rustfmt 1.11.0

Each file is formatted with the `rustfmt.toml` and the edition that apply to it in its project. rustfmt runs again on its own output until nothing changes, and that text is compared byte for byte.

| Measure | Files |
| --- | ---: |
| Compared | 112,209 |
| Identical output | 109,374 |
| Refused by both because of a syntax error | 2,706 |
| Identical, but rustfmt needs more than one run | 47 |
| Left alone by rasp because rustfmt would damage them | 76 |
| Skipped file with Windows line endings | 4 |
| Too complex for rasp | 1 |
| Not UTF-8, refused by both | 1 |
| Any other difference | 0 |

| Source | Files | Identical | Refused by both | More than one run | Left alone |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rust 1.100.1 source tree with rustfmt, cargo, clippy and rust-analyzer, 35 `rustfmt.toml` files | 51,545 | 49,051 | 2,395 | 23 | 71 |
| 55 repositories, from the packages they publish on crates.io | 30,080 | 29,792 | 279 | 5 | 3 |
| 68 Python packages that contain Rust, from PyPI | 15,584 | 15,561 | 23 | 0 | 0 |
| 25 made-up `rustfmt.toml` files that cover every stable option, 600 real files each | 15,000 | 14,970 | 9 | 19 | 2 |

The first two rows also hold the 4 skipped files, the file that is too complex and the file that is not UTF-8. Two more option sets with `hex_literal_case` were compared on 1,200 files: 1,199 identical, 1 refused by both.

## Result against nightly rustfmt 1.11.0

Unstable options were compared with the rustfmt of nightly-2026-09-25: 14 made-up `rustfmt.toml` files that together set the unstable options, on 1,000 real files each.

| Measure | Files |
| --- | ---: |
| Compared | 14,000 |
| Identical output | 13,766 |
| Refused by both | 120 |
| Identical, but rustfmt needs more than one run | 98 |
| Left alone by rasp because rustfmt would damage them | 16 |
| Different | 0 |

rustfmt's own test files, with the options written in them: 1,805 of 1,820 match, 6 are files that rustfmt damages, and 9 test features outside formatting one file, such as options inherited from a parent module. 37 more files test formatting a range of lines, which rasp does not offer for Rust.

## How the files were chosen

The repositories are Rust projects with many stars. Their files come from the packages they publish on crates.io, which record the commit they were built from, and not from a clone, because the machine that ran the comparison could not reach other repositories. A package leaves out the `rustfmt.toml` in the root of its repository, so project configuration is covered by the Rust source tree, by the packages that include their own file and by the made-up files. "-" means that the project was not in the list of the 200 Rust repositories with the most stars that the counts were taken from.

| Repository | Stars | Packages | Commits | Files | Identical | Refused by both | rustfmt needs more runs | Damaged by rustfmt, left alone |
| --- | ---: | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| tauri-apps/tauri | 113,953 | 12 | 347bd45f1, 3bd152710, e8a798648 and 1 more | 295 | 287 | 8 | 0 | 0 |
| denoland/deno | 109,156 | 45 | 093d4e3ac, 6ca7a52a1, 9adfc1019 and 2 more | 541 | 540 | 0 | 1 | 0 |
| BurntSushi/ripgrep | 71,234 | 10 | 669cb4c75 | 104 | 104 | 0 | 0 | 0 |
| alacritty/alacritty | 66,584 | 4 | 12082407d, 94e7c8874 | 88 | 88 | 0 | 0 | 0 |
| sharkdp/bat | 61,920 | 1 | a1a7917e6 | 67 | 65 | 1 | 0 | 0 |
| starship/starship | 61,313 | 2 | 0403b337f, f0551d100 | 318 | 318 | 0 | 0 | 0 |
| typst/typst | 58,015 | 18 | 9dfd3a085, ab9eed7b0 | 384 | 384 | 0 | 0 | 0 |
| FuelLabs/fuel-core | 56,705 | 28 | 01081300c, 62e6ec9c6 | 569 | 565 | 1 | 3 | 0 |
| bevyengine/bevy | 50,699 | 70 | a0577b5c6 | 1,205 | 1,205 | 0 | 0 | 0 |
| sxyazi/yazi | 44,244 | 28 | 2d52c0b8b, 8dd895c69, aa526434f | 1,080 | 1,080 | 0 | 0 | 0 |
| nushell/nushell | 41,362 | 31 | 9d9b5bd62 | 1,662 | 1,662 | 0 | 0 | 0 |
| ajeetdsouza/zoxide | 41,189 | 1 | 155acd3c8 | 25 | 25 | 0 | 0 | 0 |
| pola-rs/polars | 40,846 | 27 | 185ee3b9a, 2cf13ba0f, d7488c71e | 1,944 | 1,944 | 0 | 0 | 0 |
| DioxusLabs/dioxus | 40,232 | 40 | 57d6794ad, e1b626bb6 | 541 | 541 | 0 | 0 | 0 |
| servo/servo | 39,070 | 70 | d3c09dcb1, f8f9c1769 | 1,902 | 1,896 | 5 | 1 | 0 |
| casey/just | 37,178 | 1 | debd90f78 | 290 | 290 | 0 | 0 | 0 |
| zellij-org/zellij | 36,774 | 5 | af1cb3567 | 538 | 538 | 0 | 0 | 0 |
| swc-project/swc | 34,232 | 70 | 1565847e4, 223cd54fe, 248721897 and 6 more | 916 | 916 | 0 | 0 | 0 |
| tokio-rs/tokio | 34,133 | 5 | 4308c74a6, 5ec9e6b8d, 5fb19a83d and 2 more | 755 | 755 | 0 | 0 | 0 |
| surrealdb/surrealdb | 33,467 | 34 | 19bbca1fe, d6aba8666, e622e848c | 2,726 | 2,726 | 0 | 0 | 0 |
| dandavison/delta | 33,118 | 1 | 4c5d90448 | 103 | 103 | 0 | 0 | 0 |
| atuinsh/atuin | 33,074 | 18 | 3adaec743, b1b82a66b, d57805f70 and 1 more | 1,104 | 1,104 | 0 | 0 | 0 |
| jj-vcs/jj | 32,983 | 13 | 7c41378fa | 456 | 456 | 0 | 0 | 0 |
| emilk/egui | 32,979 | 13 | 4c9460b64 | 364 | 364 | 0 | 0 | 0 |
| yewstack/yew | 32,884 | 4 | acd2a3303 | 228 | 228 | 0 | 0 | 0 |
| iced-rs/iced | 32,357 | 18 | 0ecf60664, 38237dd29, 3997291f3 and 1 more | 287 | 287 | 0 | 0 | 0 |
| sharkdp/hyperfine | 29,541 | 1 | b33755fe1 | 45 | 45 | 0 | 0 | 0 |
| tokio-rs/axum | 28,308 | 4 | c59208c86, e710a97a5 | 235 | 235 | 0 | 0 | 0 |
| tree-sitter/tree-sitter | 27,825 | 8 | 10eb5ac11, a1e07467b | 94 | 94 | 0 | 0 | 0 |
| Wilfred/difftastic | 26,423 | 1 | 6201bc988 | 33 | 33 | 0 | 0 | 0 |
| rwf2/Rocket | 25,851 | 3 | 69d265e7c | 325 | 325 | 0 | 0 | 0 |
| actix/actix-web | 25,060 | 6 | 001035824, 5640f48c5, 7a9f4b89a and 3 more | 299 | 299 | 0 | 0 | 0 |
| uutils/coreutils | 24,535 | 70 | 07b76df46 | 377 | 377 | 0 | 0 | 0 |
| eza-community/eza | 24,374 | 1 | 471bfbc7b | 69 | 69 | 0 | 0 | 0 |
| oxc-project/oxc | 23,966 | 25 | 949033f39 | 618 | 618 | 0 | 0 | 0 |
| ratatui/ratatui | 23,654 | 8 | e665c36cb | 165 | 165 | 0 | 0 | 0 |
| gitui-org/gitui | 22,749 | 2 | 09b68f8f5, e24fb45df | 148 | 148 | 0 | 0 | 0 |
| RustPython/RustPython | 22,570 | 23 | 8b59b8534, b2626c56d | 603 | 603 | 0 | 0 | 0 |
| rust-lang/mdBook | 22,413 | 8 | 2ea30c00f, 69287f268 | 87 | 85 | 2 | 0 | 0 |
| leptos-rs/leptos | 21,654 | 16 | 30fa4e039, 4b547f63f, 584c3a2d8 and 6 more | 257 | 257 | 0 | 0 | 0 |
| huggingface/candle | 21,587 | 6 | 59f8e903c | 412 | 412 | 0 | 0 | 0 |
| bytecodealliance/wasmtime | 19,029 | 47 | 78604e5c0 | 1,400 | 1,400 | 0 | 0 | 0 |
| gfx-rs/wgpu | 18,893 | 13 | c1581b33f | 571 | 571 | 0 | 0 | 0 |
| getzola/zola | 17,697 | 1 | - | 2 | 2 | 0 | 0 | 0 |
| rust-lang/rust-analyzer | 17,133 | 35 | 93f48034d | 1,441 | 1,198 | 241 | 0 | 2 |
| SeaQL/sea-orm | - | 5 | a692e1a9f, db40a19a7 | 547 | 546 | 1 | 0 | 0 |
| GitoxideLabs/gitoxide | - | 67 | 541b4db0a, df27410ad | 1,100 | 1,100 | 0 | 0 | 0 |
| clap-rs/clap | - | 6 | 487474f01, 54fac10c7, db86ef6ec | 185 | 185 | 0 | 0 | 0 |
| diesel-rs/diesel | - | 7 | 1a1d315e4, 2010fbd64, f01af46c2 | 469 | 469 | 0 | 0 | 0 |
| hyperium/hyper | - | 1 | 16ac4b5f4 | 64 | 64 | 0 | 0 | 0 |
| launchbadge/sqlx | - | 8 | 30f4eae07 | 423 | 423 | 0 | 0 | 0 |
| libp2p/rust-libp2p | - | 36 | 0a0e944a0, 6cf99548b, 7171dce2f and 2 more | 357 | 357 | 0 | 0 | 0 |
| rust-lang/cargo | - | 11 | 3acc79c0c, 5f94df478, f2d3ce0bd | 968 | 947 | 20 | 0 | 1 |
| rayon-rs/rayon | - | 2 | 7af20d769, c9ced185a | 150 | 150 | 0 | 0 | 0 |
| serde-rs/serde | - | 4 | 0233d4172, fb0e0849a | 144 | 144 | 0 | 0 | 0 |

## Bugs in rustfmt

rasp compares the tokens and the comments of the file before and after. When something is missing, was added or no longer parses, it leaves the file as it was and names the place. These are the 76 files, most of them compiler tests.

| Bug | Files | Example | rustfmt writes |
| --- | ---: | --- | --- |
| A comment in a place rustfmt does not look at is deleted or moved in front of code: between generics, bounds and `where`, after `macro_rules`, before the braces of a `macro` | 29 | `macro_rules /* note */ ! name { () => {} }` | `macro_rules! name { .. }` |
| A line comment swallows the code after it | 5 | `m!(f() // note` and `);` on the next line | `m!(f() // note);` |
| An inner attribute in a trait or impl, or an attribute on an expression, is deleted | 8 | `trait T { #![allow(x)] }` | `trait T {}` |
| `pub` is deleted where the compiler accepts but ignores it | 7 | `enum E { pub V }` | `enum E { V }` |
| `unsafe` is deleted | 3 | `unsafe mod inner;` | `mod inner;` |
| The colon of an empty lifetime bound is deleted, which no longer parses | 5 | `where 'a:,` | `where 'a,` |
| `::` before parentheses is deleted, or before a nested `use` path is doubled or deleted | 7 | `use a::{::b};` | `use a::::b;` |
| A semicolon is added inside a macro | 4 | the last item of `lazy_static!` without `;` | with `;` |
| Front matter is reformatted as code | 3 | `https://` | `https: //` |
| Generic arguments, a value or a contract is deleted, or a bound is written twice | 5 | `foo::<T>!()` | `foo!()` |

The unstable options add these: an escape in a long string is split by `format_strings`, comments in macro patterns are deleted by `format_macro_matchers`, `use b::f as f2` loses its new name with `imports_granularity = "One"`, two `use` lines with different `cfg` attributes become one, and `space_before_colon` writes `x :::path`.

With `hard_tabs = true`, rustfmt also turns the spaces that indent the later lines of a string into tabs when the string is inside a macro, which changes its value.

Other differences:

- For 47 files a second run of stable rustfmt changes its own output, for example `dom/canvas/imagedata.rs` in servo. rasp writes the text of the last run at once.
- With `#![rustfmt::skip]` or `disable_all_formatting`, rustfmt still turns Windows line endings into Unix ones when it reads from standard input. rasp leaves the file untouched. That is the case for 4 files of nalgebra.
- `tests/ui/closures/deeply-nested_closures.rs` of the compiler nests closures so deep that rustfmt had not finished after 25 minutes. rasp reports `too complex to format` after 0.6 seconds.

## Safety

- The file is formatted again until a run changes nothing.
- The tokens and comments before and after must be the same, apart from the changes rustfmt makes on purpose, such as sorted imports and trailing commas.
- Memory, stack depth and work are bounded. 88 hostile inputs, such as 20,000 nested brackets, end within 1.4 seconds with a message and without a crash.

## Speed and size

285 packages of nushell, bevy, wasmtime, servo, polars, surrealdb, swc and tokio, 4.1 million lines, checked without writing and without rasp's result cache. Median of three runs on a 4-core Linux machine. rustfmt starts once per package on `src/lib.rs` and follows the modules from there to 8,575 files. rasp reads all 9,009 Rust files and 379 other files.

| | rustfmt 1.11.0 | rasp |
| --- | ---: | ---: |
| One core | 91.5 s | 55.4 s |
| Four cores, four rustfmt processes at a time | 40.2 s | 16.2 s |

The time of rasp includes the check of the tokens and the extra runs until nothing changes. When nothing has changed since the last run, the result cache answers in 0.7 seconds.

The formatter adds 1.7 MB to the binary, from 108.4 MB to 110.2 MB, measured with thin LTO on Linux x86-64.

## Options that are not stable

As in stable rustfmt, they are ignored, and rasp names them once per run. They apply when the nearest `rust-toolchain.toml` or `rust-toolchain` names a nightly toolchain, and so do `format_generated_files` and `required_version`. `ignore` is the exception: files that match it are left as they are on every toolchain.

## Tests

`tests/rustfmt_parity.rs` formats 2,650 files of rasp's dependencies with rasp and with the official rustfmt, stable and nightly, under five stable and two nightly option sets. `tests/rust_fmt.rs` runs `rasp fmt` with an empty `PATH`. `crates/rasp-rustfmt/tests` covers the refusals and the hostile inputs.

## Clippy lints that need no compiler

Clippy 1.100.1 has 495 lints that are on by default. This list comes from reading what each implementation asks the compiler for. None of them is implemented in rasp, and none was run without the compiler.

| Needs | Lints |
| --- | ---: |
| Syntax alone | 82 |
| Syntax, but the implementation is mixed with one that uses types | 10 |
| Syntax and names that are resolved in the same file, such as imports and `Some` or `println!` | 57 |
| Types, traits, constants or other files | 346 |

Syntax alone, checked by clippy before types exist (47): `almost_complete_range`, `blanket_clippy_restriction_lints`, `builtin_type_shadow`, `crate_in_macro_def`, `deprecated_cfg_attr`, `deprecated_clippy_cfg_attr`, `deprecated_semver`, `double_parens`, `duplicate_underscore_argument`, `duplicated_attributes`, `empty_line_after_doc_comments`, `empty_line_after_outer_attr`, `excessive_nesting`, `inconsistent_digit_grouping`, `int_plus_one`, `just_underscores_and_digits`, `let_with_type_underscore`, `mistyped_literal_suffixes`, `mixed_attributes_style`, `mixed_case_hex_literals`, `multi_assignments`, `multiple_bound_locations`, `needless_arbitrary_self_type`, `needless_else`, `needless_pub_self`, `non_minimal_cfg`, `nonstandard_macro_braces`, `octal_escapes`, `option_env_unwrap`, `possible_missing_comma`, `possible_missing_else`, `precedence`, `redundant_at_rest_pattern`, `redundant_field_names`, `redundant_pattern`, `redundant_static_lifetimes`, `single_component_path_imports`, `suspicious_assignment_formatting`, `suspicious_else_formatting`, `suspicious_unary_op_formatting`, `tabs_in_doc_comments`, `unnecessary_clippy_cfg`, `unneeded_wildcard_pattern`, `unsafe_removed_from_name`, `unusual_byte_groupings`, `useless_attribute`, `zero_prefixed_literal`.

Syntax alone, although clippy checks them later (35): `almost_swapped`, `approx_constant`, `block_scrutinee`, `byte_char_slices`, `collapsible_if`, `deref_addrof`, `disallowed_names`, `double_comparisons`, `empty_loop`, `extra_unused_lifetimes`, `four_forward_slashes`, `infallible_destructuring_match`, `inline_fn_without_body`, `invisible_characters`, `items_after_test_module`, `manual_range_patterns`, `manual_take`, `match_like_matches_macro`, `match_ref_pats`, `misrefactored_assign_op`, `must_use_unit`, `mut_from_ref`, `needless_bool_assign`, `needless_borrowed_reference`, `needless_ifs`, `needless_parens_on_range_literals`, `repr_packed_without_abi`, `self_assignment`, `short_circuit_statement`, `single_element_loop`, `temporary_assignment`, `too_many_arguments`, `toplevel_ref_arg`, `zero_divided_by_zero`, `zero_ptr`.

Mixed (10): `doc_lazy_continuation`, `doc_nested_refdefs`, `doc_overindented_list_items`, `doc_suspicious_footnotes`, `empty_docs`, `missing_safety_doc`, `needless_doctest_main`, `suspicious_doc_comments`, `test_attr_in_doctest`, `unused_unit`.

Names in the same file (57): `borrowed_box`, `char_lit_as_u8`, `cmp_null`, `default_instead_of_iter_empty`, `disallowed_macros`, `disallowed_types`, `eq_op`, `explicit_write`, `format_in_format_args`, `from_str_radix_10`, `if_same_then_else`, `init_numbered_fields`, `io_other_error`, `legacy_numeric_constants`, `main_recursion`, `manual_async_fn`, `manual_c_str_literals`, `manual_find`, `manual_flatten`, `manual_is_ascii_check`, `manual_is_finite`, `manual_is_infinite`, `manual_noop_waker`, `manual_rem_euclid`, `manual_repeat_n`, `match_single_binding`, `mem_replace_option_with_none`, `mem_replace_option_with_some`, `missing_enforced_import_renames`, `needless_bool`, `nonnull_unchecked_on_box_ptr`, `partialeq_ne_impl`, `partialeq_to_none`, `print_in_format_impl`, `print_literal`, `print_with_newline`, `println_empty_string`, `rc_clone_in_vec_init`, `redundant_closure_call`, `reserve_after_initialization`, `self_named_constructors`, `serde_api_misuse`, `slow_vector_initialization`, `some_filter`, `string_from_utf8_as_bytes`, `suspicious_arithmetic_impl`, `suspicious_op_assign_impl`, `to_string_trait_impl`, `type_complexity`, `unnecessary_literal_unwrap`, `unnecessary_map_on_constructor`, `useless_concat`, `useless_nonzero_new_unchecked`, `write_literal`, `write_with_newline`, `writeln_empty_string`, `zero_repeat_side_effects`.

Lints that compare two expressions, such as `eq_op`, look at types in one rare case: to treat `a + b` and `b + a` as equal.

## Next

Nothing is open for the formatter. The lints that need syntax alone would be the next step.
