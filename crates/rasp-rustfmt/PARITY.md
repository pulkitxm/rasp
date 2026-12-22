# rustfmt parity

Date: 2026-12-22

`crates/rasp-rustfmt` is a port of rustfmt 1.11.0 and of the Rust 1.100.1 lexer, parser and syntax tree it uses. Both are MIT or Apache-2.0. The port is safe Rust that builds on the stable toolchain, and it is not wired into any rasp command yet.

## Why a port and not another parser

rustfmt decides its output from the compiler's own syntax tree and its spans, and it gives up on a file as soon as the compiler's parser reports an error. No published parser has the same tree, the same spans and the same set of errors, so the compiler's parser is ported together with the formatter. Error recovery is left out: rustfmt discards every file for which recovery is needed.

## State

| Part | State |
| --- | --- |
| Lexer | ported |
| Syntax tree | ported |
| Parser | in progress |
| Formatter | not started |
| Configuration | not started |

| Measure | Value |
| --- | --- |
| Files compared | 0 |
| Identical | 0 |
| Different | 0 |

## Next

1. Finish the parser and compare which files it accepts with rustfmt.
2. Port the formatter.
3. Compare the output on at least 20 public projects and the Rust source tree.
