# rustfmt parity

Date: 2026-12-22

`crates/rasp-rustfmt` is a port of rustfmt 1.11.0 and of the Rust 1.100.1 lexer, parser and syntax tree it uses. Both are MIT or Apache-2.0. The port is safe Rust that builds on the stable toolchain, and it is not wired into any rasp command yet.

## Why a port and not another parser

rustfmt decides its output from the compiler's own syntax tree and its spans, and it gives up on a file as soon as the compiler's parser reports an error. No published parser has the same tree, the same spans and the same set of errors, so the compiler's parser is ported together with the formatter. Error recovery is left out: rustfmt discards every file for which recovery is needed.

## State

| Part | State |
| --- | --- |
| Lexer, syntax tree, parser | ported |
| Formatter | ported |
| Configuration, all editions and style editions | ported |
| Check that the meaning did not change | working, being tried on the whole corpus |
| Second run changes nothing | working, being tried on the whole corpus |
| Use in rasp | not started |

First comparison: every `.rs` file of rustfmt itself, its tests included, and of the Rust 1.100.1 standard library, each with the `rustfmt.toml` and the edition that applies to it. rustfmt changes 1,347 of these files, so the comparison is not only about files that are already formatted.

| Measure | Value |
| --- | --- |
| Files compared | 3,045 |
| Identical output | 3,028 |
| Refused by both because of a syntax error | 17 |
| Different | 0 |

rustfmt's own test files, with the options written in them, nightly options included: 1,807 of 1,820 match. The other 13 test features outside formatting one file: skipping generated files, options inherited from a parent module, and files that the command line leaves out. 37 more files test formatting only a range of lines, which rasp does not offer.

## Known rustfmt bugs

rustfmt writes these files with code or comments missing. The port leaves such a file as it was.

| Bug | Example |
| --- | --- |
| A comment between `macro_rules` and the name is deleted | `macro_rules /* comment */ ! name { () => {} }` |

## Next

1. Compare the rest of the Rust source tree, about 49,000 files.
2. Compare 30,152 files from 55 popular projects. They come from the packages that the projects publish on crates.io, each with the commit it was built from.
3. Run rustfmt's own tests with the options that are only available on nightly.
4. Make sure that no input can crash the formatter.
