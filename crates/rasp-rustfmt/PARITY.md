# rustfmt parity

Date: 2026-12-22

`crates/rasp-rustfmt` is a port of rustfmt 1.11.0 and of the Rust 1.100.1 lexer, parser and syntax tree it uses. Both are MIT or Apache-2.0. The port is safe Rust that builds on the stable toolchain. `rasp fmt` uses it for every `.rs` file and no longer runs or looks for an external rustfmt.

## Why a port and not another parser

rustfmt decides its output from the compiler's own syntax tree and its spans, and it gives up on a file as soon as the compiler's parser reports an error. No published parser has the same tree, the same spans and the same set of errors, so the compiler's parser is ported together with the formatter. Error recovery is left out: rustfmt discards every file for which recovery is needed.

## Result against stable rustfmt 1.11.0

Each file is formatted with the `rustfmt.toml` and the edition that apply to it in its project. rustfmt runs again on its own output until nothing changes, and that text is compared byte for byte.

| Source | Files | Identical | Refused by both | Left alone by rasp | Other |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1,000 packages of 706 repositories, from crates.io | 28,190 | 28,167 | 17 | 1 | 5 |
| Rust 1.100.1 source tree without its `vendor` folder: compiler, library, tests, rustfmt, cargo, clippy, rust-analyzer | 52,612 | 50,889 | 1,621 | 90 | 12 |
| 25 made-up `rustfmt.toml` files that together set every stable option, 600 real files each | 15,000 | 14,984 | 7 | 2 | 7 |
| The 28,190 files of the first row with seven options at once: `hex_literal_case`, `use_try_shorthand`, `use_field_init_shorthand`, `match_block_trailing_comma`, `remove_nested_parens`, `force_explicit_abi` and `style_edition = "2024"` | 28,190 | 28,155 | 18 | 2 | 15 |

"Refused by both" are files with a syntax error or that are not UTF-8. "Left alone by rasp" are files that rustfmt would damage, see below. The other files:

- 5 files, such as `src/p521_32.rs` of fiat-crypto, took rustfmt more than 60 seconds, so there is nothing to compare with. rasp formats them.
- In 6 files under the made-up options, for example of borsh and libc, rustfmt moves the lines of a string inside a macro and so changes its value. rasp keeps the string.
- 5 files, one of bigdecimal and four tests of the compiler such as `tests/ui/macros/stringify.rs`, have macro calls whose tokens rustfmt changes, for example `m!(0 . 1)` to `m!(0.1)`. rasp keeps those calls as they are.
- 4 files of nalgebra 0.33.0 in the Rust source tree start with `#![rustfmt::skip]` and have Windows line endings, which rustfmt changes when it reads from standard input and rasp does not.
- `tests/ui/span/auxiliary/transitive_dep_three.rs` of the compiler defines a macro in a macro. Every run of rustfmt moves the inner one further to the right.
- 3 tests of the compiler, such as `tests/ui/loops/loop-break-value.rs`, have a `;` after a loop that has a value. rustfmt removes it and rasp keeps it.

The 15 other files of the last row are 3 of the slow ones, the one of bigdecimal and 11 where rustfmt removes the `"C"` of `extern "C"` inside a macro call, which rasp keeps. The last row has one more file that both refuse, a broken file of pin-project whose own configuration turns formatting off, and one more that rasp leaves alone, because rustfmt deletes a comment line from it.

## Result against nightly rustfmt 1.11.0

14 made-up `rustfmt.toml` files that together set the unstable options, on 1,000 real files each. Release 1.100.1 has no nightly of its own, and the nightlies before and after it differ from the release and from each other, even without unstable options. So the files were compared with the rustfmt of nightly-2026-10-10, and those that differ with that of nightly-2026-09-25.

| | Files |
| --- | ---: |
| All | 14,000 |
| Identical to nightly-2026-10-10 | 13,828 |
| Identical to nightly-2026-09-25 only | 83 |
| Different from both | 40 |
| Refused by both | 8 |
| Left alone by rasp | 38 |
| rustfmt took more than 60 seconds | 3 |

In 35 of the 40, the nightlies use other widths than the release inside `macro_rules!`: with only the stable options of the same `rustfmt.toml`, rasp and the release give the same text for them, and the nightlies do not. In one, an attribute in a macro is wrapped by `format_strings` with those other widths. In one, rustfmt moves a macro inside a macro further to the right in every run. In the last three, rustfmt changes the value of a string inside a macro. For 5 of the 38 files that rasp leaves alone, rustfmt never settles either. In the other 33, rasp found that a token, a string or a comment would change. Five of them were examined by hand and are damaged by rustfmt: in one a `where` ends up behind `//`, in one a closing brace, and in three `format_strings` cuts a string in the middle of `\n` or `\\`.

`blank_lines_lower_bound` above `blank_lines_upper_bound` makes rustfmt add lines in every run. rasp reports that formatting never settles and leaves the files alone.

rustfmt's own test files, with the options written in them: 1,805 of 1,820 match, 6 are files that rustfmt damages, and 9 test features outside formatting one file, such as options inherited from a parent module. 37 more files test formatting a range of lines with an option of rustfmt. `rasp fmt --range` works differently: it formats the file and takes over the changes in the range.

## Whole projects against cargo fmt

One package of each of 705 repositories, formatted in a copy with `cargo fmt` until nothing changed and in another copy with `rasp fmt`. This also compares which files are formatted, with the edition from `Cargo.toml`, skipped modules and Windows line endings.

| | |
| --- | ---: |
| Files that `cargo fmt` reached | 18,021 |
| Identical | 18,020 |
| Different | 1 |
| Files that only rasp changed | 401 |

The different one is `src/secure/key.rs` of cookie, where rustfmt deletes a comment and rasp leaves the file alone. The 401 files belong to no module that `cargo fmt` finds, such as the inputs of compile tests in `tests/ui`. In 6 packages `cargo fmt` stopped at a module whose file is not in the package, and only the files it formatted before are compared. fiat-crypto is left out, because rustfmt does not finish on it.

## How the files were chosen

The 706 repositories are those behind the most downloaded packages of crates.io, with at most 6 packages each. Their files come from the published packages, which record the commit they were built from, and not from a clone. A package leaves out the `rustfmt.toml` in the root of its repository, so project configuration is covered by the Rust source tree, by the packages that include their own file and by the made-up files. These are the 100 repositories with the most files.

| Repository | Packages | Commits | Files | Identical | Refused by both | Left alone by rasp | Other |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| wasm-bindgen/wasm-bindgen | 6 | c93b8ae84 | 1771 | 1771 | 0 | 0 | 0 |
| awslabs/aws-sdk-rust | 4 | 2637d645c | 1749 | 1749 | 0 | 0 | 0 |
| tokio-rs/tokio | 5 | 4308c74a6, 5ec9e6b8d, 5fb19a83d and 2 more | 755 | 755 | 0 | 0 | 0 |
| rust-lang/libc | 1 | 898887761 | 469 | 469 | 0 | 0 | 0 |
| sunfishcode/linux-raw-sys | 1 | 0e2918cf3 | 462 | 462 | 0 | 0 | 0 |
| madsmtm/objc2 | 6 | 7b1abfd75, 8852b4241, 8d214f547 and 2 more | 429 | 429 | 0 | 0 | 0 |
| retep998/winapi-rs | 3 | 796a8e6c2 | 409 | 409 | 0 | 0 | 0 |
| z-galaxy/zbus | 6 | 0f4db6980, 40dadcf73, addc0c7e2 | 372 | 372 | 0 | 0 | 0 |
| googlefonts/fontations | 3 | 73fab6938, ef666662f | 355 | 355 | 0 | 0 | 0 |
| pyo3/pyo3 | 5 | f16853867 | 341 | 341 | 0 | 0 | 0 |
| launchbadge/sqlx | 6 | 30f4eae07 | 339 | 339 | 0 | 0 | 0 |
| bytecodealliance/rustix | 1 | 643f13e61 | 318 | 318 | 0 | 0 | 0 |
| dimforge/nalgebra | 1 | 5f927f6c8 | 282 | 282 | 0 | 0 | 0 |
| awxkee/pxfm | 1 | 2820c7b2a | 258 | 258 | 0 | 0 | 0 |
| google/zerocopy | 2 | 6ad9091ba | 258 | 258 | 0 | 0 | 0 |
| microsoft/windows-rs | 6 | 32c314449, ac9f713f1, d468916ac | 258 | 258 | 0 | 0 | 0 |
| bitshifter/glam-rs | 1 | d902673a9 | 248 | 248 | 0 | 0 | 0 |
| jeltef/derive_more | 2 | f7bb41ac0 | 219 | 219 | 0 | 0 | 0 |
| rust-lang/futures-rs | 6 | 705e6b5c0 | 214 | 214 | 0 | 0 | 0 |
| rustcrypto/crypto-bigint | 1 | 4be8c5cef | 214 | 214 | 0 | 0 | 0 |
| apache/arrow-rs | 6 | - | 203 | 203 | 0 | 0 | 0 |
| tokio-rs/axum | 3 | c59208c86, e710a97a5 | 201 | 201 | 0 | 0 | 0 |
| modelcontextprotocol/rust-sdk | 1 | e447c074e | 191 | 191 | 0 | 0 | 0 |
| mozilla/cbindgen | 1 | b826cb891 | 189 | 189 | 0 | 0 | 0 |
| time-rs/time | 3 | 5d8737c39, 857d9c404, d1c55a454 | 189 | 189 | 0 | 0 | 0 |
| clap-rs/clap | 5 | 487474f01, 54fac10c7, db86ef6ec | 182 | 182 | 0 | 0 | 0 |
| open-telemetry/opentelemetry-rust | 6 | 372ebbc74 | 175 | 175 | 0 | 0 | 0 |
| stranger6667/jsonschema | 2 | fbaca1d84 | 172 | 172 | 0 | 0 | 0 |
| smithy-lang/smithy-rs | 6 | 2637d645c | 170 | 170 | 0 | 0 | 0 |
| rust-lang/regex | 4 | 0c07fae44, 4226f214c | 169 | 169 | 0 | 0 | 0 |
| briansmith/ring | 1 | 2723abbca | 168 | 168 | 0 | 0 | 0 |
| tokio-rs/tracing | 6 | 0f4fd7c8b, 10f1f242e, 4161d8137 and 3 more | 166 | 166 | 0 | 0 | 0 |
| bytecodealliance/wasm-tools | 5 | 9929c14cf | 164 | 164 | 0 | 0 | 0 |
| elastio/bon | 2 | e9881a741 | 164 | 163 | 1 | 0 | 0 |
| rkyv/rkyv | 2 | 8db673416 | 160 | 160 | 0 | 0 | 0 |
| taiki-e/pin-project | 2 | f49edb959 | 156 | 156 | 0 | 0 | 0 |
| teddriggs/darling | 3 | 6b68cbe74 | 156 | 156 | 0 | 0 | 0 |
| rayon-rs/rayon | 2 | 7af20d769, c9ced185a | 150 | 150 | 0 | 0 | 0 |
| rust-lang/compiler-builtins | 1 | dfd2203a4 | 148 | 148 | 0 | 0 | 0 |
| ogeon/palette | 2 | 0a516fed5 | 147 | 147 | 0 | 0 | 0 |
| alexhuszagh/rust-lexical | 6 | ddfc0f6bf | 143 | 143 | 0 | 0 | 0 |
| aws/aws-lc-rs | 2 | e322e42f8 | 143 | 143 | 0 | 0 | 0 |
| nullus157/async-compression | 3 | 72f6cd097, f2559fdce | 135 | 135 | 0 | 0 | 0 |
| guillaumegomez/sysinfo | 1 | e416a0ee7 | 134 | 133 | 1 | 0 | 0 |
| rust-openssl/rust-openssl | 3 | bf869697a, f706c4971 | 134 | 134 | 0 | 0 | 0 |
| near/borsh-rs | 2 | ebb66bd6b | 133 | 133 | 0 | 0 | 0 |
| unicode-org/icu4x | 6 | 031d9e89f, a59ab860d | 133 | 133 | 0 | 0 | 0 |
| psychon/x11rb | 2 | 6dedac477 | 132 | 132 | 0 | 0 | 0 |
| gimli-rs/object | 1 | 7b4437848 | 128 | 128 | 0 | 0 | 0 |
| la10736/rstest | 2 | 1ba1fd960 | 128 | 127 | 1 | 0 | 0 |
| awxkee/moxcms | 1 | 7f4b57390 | 126 | 126 | 0 | 0 | 0 |
| rustcrypto/formats | 6 | 3c35e972c, 8526cc619, 9adf88fe3 and 3 more | 126 | 126 | 0 | 0 | 0 |
| tower-rs/tower | 3 | 4b0a6b0e6, 646804d77, fec9e559e | 126 | 126 | 0 | 0 | 0 |
| redis-rs/redis-rs | 1 | 2c10a590c | 125 | 125 | 0 | 0 | 0 |
| burntsushi/jiff | 5 | 3b1bdf9d7, eaac039b8 | 122 | 122 | 0 | 0 | 0 |
| hickory-dns/hickory-dns | 2 | 12fd043e6 | 122 | 122 | 0 | 0 | 0 |
| gresau/schemars | 2 | 4791bb735 | 119 | 119 | 0 | 0 | 0 |
| petgraph/petgraph | 1 | 162903562 | 119 | 119 | 0 | 0 | 0 |
| nix-rust/nix | 1 | a823fa9a8 | 117 | 117 | 0 | 0 | 0 |
| plotters-rs/plotters | 3 | cb7791f68 | 116 | 116 | 0 | 0 | 0 |
| tower-rs/tower-http | 1 | c9414514a | 115 | 115 | 0 | 0 | 0 |
| rustls/rustls | 1 | b2228364e | 110 | 110 | 0 | 0 | 0 |
| ron-rs/ron | 1 | bf9c1a77f | 105 | 105 | 0 | 0 | 0 |
| toml-rs/toml | 6 | 23bd8f129, 4e78d0dd5, 563cb1a5d and 1 more | 105 | 105 | 0 | 0 | 0 |
| rust-lang/git2-rs | 2 | 01e6cc650 | 102 | 102 | 0 | 0 | 0 |
| magiclen/educe | 1 | 46d86291b | 101 | 101 | 0 | 0 | 0 |
| proptest-rs/proptest | 1 | 70cf37d46 | 101 | 101 | 0 | 0 | 0 |
| winnow-rs/winnow | 1 | 21b3ab253 | 100 | 100 | 0 | 0 | 0 |
| mcarton/rust-derivative | 1 | 770c67484 | 98 | 91 | 7 | 0 | 0 |
| dtolnay/syn | 1 | 97ec37dda | 96 | 96 | 0 | 0 | 0 |
| rust-ndarray/ndarray | 1 | 2cf23d6ab | 95 | 95 | 0 | 0 | 0 |
| rust-postgres/rust-postgres | 3 | 187fa1a7a, 33945f9f2, 62aea953a | 94 | 94 | 0 | 0 | 0 |
| rusticata/asn1-rs | 3 | 84c7ac4cc, bad265dea | 94 | 94 | 0 | 0 | 0 |
| crossbeam-rs/crossbeam | 6 | 2920c9842 | 92 | 92 | 0 | 0 | 0 |
| knurling-rs/defmt | 3 | 719491ca3 | 92 | 92 | 0 | 0 | 0 |
| jonasbb/serde_with | 2 | d32ab8afc | 89 | 89 | 0 | 0 | 0 |
| quinn-rs/quinn | 3 | 1863a9a19, 8192ed399, eaec0db4b | 86 | 86 | 0 | 0 | 0 |
| serde-rs/serde | 4 | 0233d4172, 747814f7d | 84 | 84 | 0 | 0 | 0 |
| criterion-rs/criterion.rs | 2 | 7f0d74553 | 83 | 83 | 0 | 0 | 0 |
| dalek-cryptography/curve25519-dalek | 4 | 07bef73ff, 72761ca6b, d0d2dd786 | 83 | 83 | 0 | 0 | 0 |
| servo/core-foundation-rs | 4 | 14d8c7fb8, 548b65cd3, 652bab0a6 and 1 more | 82 | 82 | 0 | 0 | 0 |
| harfbuzz/ttf-parser | 1 | 56c33b910 | 81 | 81 | 0 | 0 | 0 |
| shepmaster/snafu | 2 | d6b22be7e | 81 | 81 | 0 | 0 | 0 |
| linebender/tiny-skia | 2 | e48b90277 | 80 | 80 | 0 | 0 | 0 |
| hyperium/headers | 2 | 50bfa1e1a, b8cf384cc | 79 | 74 | 5 | 0 | 0 |
| image-rs/image | 1 | 76e57184f | 77 | 77 | 0 | 0 | 0 |
| rust-itertools/itertools | 1 | a5d38be01 | 77 | 77 | 0 | 0 | 0 |
| dropbox/rust-brotli | 1 | 013d682bc | 76 | 76 | 0 | 0 | 0 |
| rodrimati1992/const_format_crates | 2 | 870221d71 | 75 | 75 | 0 | 0 | 0 |
| rusqlite/rusqlite | 2 | 2bf39cdd9 | 73 | 73 | 0 | 0 | 0 |
| colin-kiegel/rust-derive-builder | 3 | fc18dd236 | 71 | 71 | 0 | 0 | 0 |
| serde-rs/json | 1 | fb0e0849a | 71 | 71 | 0 | 0 | 0 |
| grpc/grpc-rust | 4 | d993440cf | 70 | 70 | 0 | 0 | 0 |
| jni-rs/jni-rs | 2 | f396f5a9d | 70 | 70 | 0 | 0 | 0 |
| smithay/wayland-rs | 6 | 05196740d, 661cf141f, 72f7fe0d9 and 1 more | 69 | 69 | 0 | 0 | 0 |
| dtolnay/thiserror | 2 | b1827ee06 | 68 | 68 | 0 | 0 | 0 |
| lo48576/iri-string | 1 | f2f56a619 | 68 | 68 | 0 | 0 | 0 |
| r-efi/r-efi | 1 | c0371abfe | 68 | 68 | 0 | 0 | 0 |
| rustcrypto/hashes | 6 | 0bdea4f91, 2f00175af, 9efc7ca34 and 2 more | 67 | 67 | 0 | 0 | 0 |
| bitvecto-rs/bitvec | 1 | f90d81cac | 66 | 66 | 0 | 0 | 0 |
| 606 smaller repositories | 725 | | 9,095 | 9,087 | 2 | 1 | 5 |

## Bugs in rustfmt

rasp compares the tokens and the comments of the file before and after. When something is missing, was added or no longer parses, it leaves the file as it was and names the place. A macro definition is compared on its own: when formatting would damage it, it stays as it was written, apart from its indent and the spaces at the end of code lines, and the rest of the file is formatted. Of the 80,802 files in the first two rows above it left 91 alone when they were measured, before macro definitions were compared on their own, 90 of them in the Rust source tree, most of them compiler tests. These are the kinds of damage:

| Bug | Example | rustfmt writes |
| --- | --- | --- |
| A comment in a place rustfmt does not look at is deleted or moved in front of code: between generics, bounds and `where`, after `macro_rules`, before the braces of a `macro` | `macro_rules /* note */ ! name { () => {} }` | `macro_rules! name { .. }` |
| A line comment swallows the code after it | `m!(f() // note` and `);` on the next line | `m!(f() // note);` |
| An inner attribute in a trait or impl, or an attribute on an expression, is deleted | `trait T { #![allow(x)] }` | `trait T {}` |
| `pub` is deleted where the compiler accepts but ignores it | `enum E { pub V }` | `enum E { V }` |
| `unsafe` is deleted | `unsafe mod inner;` | `mod inner;` |
| The colon of an empty lifetime bound is deleted, which no longer parses | `where 'a:,` | `where 'a,` |
| `::` before parentheses is deleted, or before a nested `use` path is doubled or deleted | `use a::{::b};` | `use a::::b;` |
| A semicolon is added inside a macro | the last item of `lazy_static!` without `;` | with `;` |
| Front matter is reformatted as code | `https://` | `https: //` |
| Generic arguments, a value or a contract is deleted, or a bound is written twice | `foo::<T>!()` | `foo!()` |
| With `use_try_shorthand = true`, an empty comment in a chain of calls is deleted; rasp keeps it and leaves the chain as it was written | `a()`, `//` and `.b()`, each on a line | `a().b()` |
| Comments behind imports are joined while the imports are sorted | `use b; // one` before `use a::{c}; // two` | `use b; // one // two` |

The unstable options add these: an escape in a long string is split by `format_strings`, comments in macro patterns are deleted by `format_macro_matchers`, `use b::f as f2` loses its new name with `imports_granularity = "One"`, a function or macro `x` is lost when `use m::x` and `use m::x::Y` become one, two `use` lines with different `cfg` attributes become one, and `space_before_colon` writes `x :::path`.

With `hard_tabs = true`, rustfmt also turns the spaces that indent the later lines of a string into tabs when the string is inside a macro, which changes its value.

Other differences:

- For some files a second run of stable rustfmt changes its own output, for example `dom/canvas/imagedata.rs` in servo. rasp writes the text of the last run at once.
- `m!(& &x, ((1)))` becomes `m!(&&x, (1))` in rustfmt, which a macro can tell apart. rasp leaves such a call as it was written. `DIVERGENCES.md` lists the changes it still makes in a macro call, as rustfmt does, such as trailing commas.
- `#[cfg_attr(test, macro_use)] mod macros;` keeps its place, because the modules below it can use its macros. rustfmt sorts it.
- `cargo fmt` keeps the Windows line endings of a tidy file and changes those of a file it has to write. So does rasp. With another `newline_style` than `Auto`, both also remove the byte order mark of a tidy file and write the line endings that the option asks for.
- When `Cargo.toml` is broken or no workspace sets the edition it inherits, `cargo fmt` stops. rasp reports the file and formats the rest of the project.
- With `#![rustfmt::skip]` or `disable_all_formatting`, rustfmt still turns Windows line endings into Unix ones when it reads from standard input. rasp leaves the file untouched.
- `tests/ui/closures/deeply-nested_closures.rs` of the compiler nests closures so deep that rustfmt had not finished after 25 minutes. rasp reports `too complex to format` after 0.6 seconds.
- Comments behind the last of several sorted `use`, `mod` or `extern crate` lines move with their line in rasp. rustfmt leaves them where they were, behind another line. See `DIVERGENCES.md`.

## Modules that cargo fmt skips

`cargo fmt` starts at the crate roots of a package and does not open a module declared with `#[rustfmt::skip] mod x;`. When a file of a package mentions `rustfmt`, rasp follows the modules in the same way, with `#[path]`, `cfg_attr`, `cfg_if!`, inline modules and the targets of `Cargo.toml`, and leaves a file out when only skipped modules lead to it. It formats files that no module leads to, which `cargo fmt` does not. It does not see that another package skips a file or includes it with `#[path]`. It also misses a skipped module when the only file that skips it lies in a folder whose name starts with a dot.

## Safety

- The file is formatted again until a run changes nothing.
- The tokens and comments before and after must be the same, apart from the changes rustfmt makes on purpose, such as sorted imports and trailing commas.
- A comment behind a word must still be behind that word, or behind the same import.
- `rasp fmt --range` compares the tokens of the file it is about to write in the same way.
- Joined operators are compared too: `a && b` and `a & &b` have the same characters and another meaning. When a joint differs, the parser decides: it splits `&&` only where the grammar reads two tokens, as in `a(& &b)`. Tokens of a macro that are no list of expressions are judged by the tokens around them.
- A doc comment is compared in its place, as the `#[doc]` attribute it stands for, with the spaces inside its text. Plain comments keep their order, and only those between sorted imports, modules or members may move. Under the nightly options that rewrite comments, the Markdown blocks are compared, and the Rust code in them by its tokens.
- The pattern of a macro arm and the arguments of `stringify!`, `concat!` and `quote!` keep every token.
- Memory, stack depth and work are bounded. The formatter runs on a stack of 64 MiB for every file size. A chain such as `a.b.c` or `a + b + c` with more than 16,384 links, and brackets nested too deeply, are refused with a message.
- A panic would end the whole run, because the release build stops at the first one. The arithmetic of the crate is checked by clippy, and the tests fail on every internal error. A fuzz run of 10 minutes broke 5,861 real files in 459,615 ways: 177,719 were formatted, 281,896 refused, none crashed or changed in a second run, and the slowest took 0.86 seconds, on a machine that was busy with other tests. It also fails on an error that the formatter would hide by leaving a macro or a part of the file as it was. `RASP_FUZZ_SECONDS=600 cargo test -p rasp-rustfmt --test fuzz` does the same with the crates in the registry folder of cargo; the run above used `opt-level = 2`.

## Speed and size

975 packages from crates.io, 20,357 Rust files, 8.1 million lines, checked without writing. Three runs each, one after the other, on a 4-core Linux machine, an optimised build without link-time optimisation. rustfmt starts once per package on `src/lib.rs` and follows the modules from there. rasp gets exactly the files that rustfmt reached, plus the manifests, and runs with `RASP_NO_CACHE=1 rasp fmt --check`.

| | rustfmt 1.11.0, median (lowest to highest) | rasp, median (lowest to highest) |
| --- | ---: | ---: |
| One core | 81.6 s (80.7 to 90.2) | 84.3 s (82.3 to 104.6) |
| Four cores, four rustfmt processes at a time | 26.4 s (23.5 to 27.7) | 22.5 s (21.0 to 25.7) |

So formatting is about as fast as in rustfmt, not faster. The time of rasp includes the check of the tokens and the extra runs until nothing changes. When nothing has changed since the last run, the result cache answers in 1.5 seconds (1.3 to 1.6).

The table and the time with a warm cache were measured before the comparison of doc comments and joined operators became stricter, and were not repeated. The formatter alone needs 2.5% more processor time since then: 1.411 instead of 1.377 seconds for 508 files, the median of five alternating runs. The later checks of closures, one-element tuples and the places of comments cost nothing that can be measured: 3.10 instead of 3.08 seconds for 336 other files, the median of nine alternating runs.

In a folder of 8,908 files without Rust, alternating runs with and without the built-in formatter show no difference above the noise: +0.1% for a warm `rasp fmt --check` and +0.8% for a warm `rasp lint` (40 runs each), and -0.8% for `rasp fmt --check` without a cache (20 runs), while a copy of the same old binary differs by up to 1.0%. The processor time of the warm `rasp fmt --check` is higher, by 1.5% and by 1.6% in two rounds of 40 runs, against -0.2% and +0.5% for the copy; the time a person waits is the same.

The formatter adds 1.6 MB to the binary, from 85.39 MB to 87.00 MB, measured on Linux x86-64 without link-time optimisation. The size with the settings of a release was not measured.

## Options that are not stable

As in stable rustfmt, they are ignored, and rasp names them once per run. They apply when rustup would pick a nightly toolchain for the folder: `RUSTUP_TOOLCHAIN`, then upwards from the folder a `rustup override` or a `rust-toolchain.toml` or `rust-toolchain` file, then the default toolchain. rasp reads the settings file of rustup for that and does not start it. A linked toolchain counts as nightly when its name starts with `nightly`. With nightly, `format_generated_files` and `required_version` apply too. `ignore` is the exception: files that match it are left as they are on every toolchain.

## Other warnings about options

rustfmt prints these for every file it reads. rasp prints each once per run, also when the results come from the cache, and names the config file.

| rustfmt 1.11.0 | rasp |
| --- | --- |
| ``Warning: Unknown configuration option `foo` `` | ``unknown configuration option `foo` in rustfmt.toml`` |
| ``Warning: the `fn_args_layout` option is deprecated. Use `fn_params_layout`. instead`` | ``` `fn_args_layout` in rustfmt.toml is deprecated, use `fn_params_layout` instead ``` |
| ``` `fn_call_width` cannot have a value that exceeds `max_width`. .. ``` | ``` `fn_call_width` in rustfmt.toml is larger than `max_width`, so it is set to `max_width` ``` |

`merge_imports`, `version` and `hide_parse_errors` are deprecated too. As in rustfmt, that warning needs a nightly toolchain. A value of the wrong type or an unknown choice is an error in both, also for options that are not stable.

## Other Rust versions

rasp always formats as rustfmt 1.11.0, which came with Rust 1.100.0 and 1.100.1. Rust 1.99 has rustfmt 1.10.0, and Rust 1.85 has 1.8.0. When rustup would pick another version, rasp names it once per run, because `cargo fmt` can give another result there. That covers a version such as `1.85` or `1.100.0-beta.3`, and a channel with a date such as `nightly-2026-09-25`. `stable`, `beta` and `nightly` without a date and linked toolchains get no note, because their name does not say which version they are.

## Files that are not plain UTF-8

rustfmt fails for a file that is not UTF-8, such as Latin-1 or UTF-16. `rasp fmt` leaves it as it was, names it in a warning and exits with 0. `rasp fmt --check` and a strict run exit with 2. A file that matches `ignore` or has `disable_all_formatting = true` is left out without an error. A byte order mark is removed when the file changes and kept when it is already formatted, as in rustfmt. A NUL byte is allowed inside a string and a syntax error elsewhere.

## Tests

`tests/rustfmt_parity.rs` formats about 2,500 files of rasp's dependencies with rasp and with the official rustfmt, stable and nightly, under five stable and two nightly option sets. The test has a limit for every kind of difference. With stable options no file may differ, except for at most 2 that keep a string and 2 that keep a comment that rustfmt changes. With the nightly option sets it allows 35 files that keep a comment, keep it behind its import or hold the comments of an earlier run of rustfmt that its next run changes, 6 that are refused because rustfmt loses an attribute or an import or moves a comment off the line it describes, and 6 where rasp formats code that rustfmt leaves as written because of one comment, keeps a blank `///` line that rustfmt deletes, or keeps the imports in a macro call that rustfmt splits. The numbers are above zero because the files follow `Cargo.lock`. A file that differs for any other reason fails the test. See `DIVERGENCES.md`. With the sample size raised to 20,000 the stable option sets ran over 19,762 files of a full crate registry: 6 kept a string, 1 kept a comment, none was refused and none differed. The tables of repositories above were measured before the comparison became stricter. `tests/rust_fmt.rs` runs `rasp fmt` with an empty `PATH`. `crates/rasp-rustfmt/tests` covers the refusals and the hostile inputs.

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

Speed: the time is spread evenly over the formatter, so it needs a different design, not a fix in one place. After that, the lints that need syntax alone.
