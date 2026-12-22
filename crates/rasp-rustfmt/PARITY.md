# rustfmt parity

Date: 2026-12-22

`crates/rasp-rustfmt` is a port of rustfmt 1.11.0 and of the Rust 1.100.1 lexer, parser and syntax tree it uses. Both are MIT or Apache-2.0. The port is safe Rust that builds on the stable toolchain. `rasp fmt` uses it for every `.rs` file and no longer runs or looks for an external rustfmt.

## Why a port and not another parser

rustfmt decides its output from the compiler's own syntax tree and its spans, and it gives up on a file as soon as the compiler's parser reports an error. No published parser has the same tree, the same spans and the same set of errors, so the compiler's parser is ported together with the formatter. Error recovery is left out: rustfmt discards every file for which recovery is needed.

## Result against stable rustfmt 1.11.0

Each file is formatted with the `rustfmt.toml` and the edition that apply to it in its project. rustfmt runs again on its own output until nothing changes, and that text is compared byte for byte.

| Source | Files | Identical | Refused by both | Left alone by rasp | Other |
| --- | ---: | ---: | ---: | ---: | ---: |
| 175 repositories, from the packages they publish on crates.io | 28,190 | 28,168 | 17 | 1 | 4 |
| Rust 1.100.1 source tree without its `vendor` folder: compiler, library, tests, rustfmt, cargo, clippy, rust-analyzer | 52,612 | 50,895 | 1,621 | 91 | 5 |
| 25 made-up `rustfmt.toml` files that together set every stable option, 600 real files each | @S |

"Refused by both" are files with a syntax error or that are not UTF-8. "Left alone by rasp" are files that rustfmt would damage, see below. The other files:

- 4 files, such as `src/p521_32.rs` of fiat-crypto, took rustfmt more than 60 seconds, so there is nothing to compare with. rasp formats them.
- 4 files of nalgebra start with `#![rustfmt::skip]` and have Windows line endings, which rustfmt changes when it reads from standard input and rasp does not.
- `tests/ui/span/auxiliary/transitive_dep_three.rs` of the compiler defines a macro in a macro. Every run of rustfmt moves the inner one further to the right.

## Result against nightly rustfmt 1.11.0

Unstable options were compared with the rustfmt of nightly-2026-09-25: 14 made-up `rustfmt.toml` files that together set the unstable options, on 1,000 real files each.

@N

rustfmt's own test files, with the options written in them: 1,805 of 1,820 match, 6 are files that rustfmt damages, and 9 test features outside formatting one file, such as options inherited from a parent module. 37 more files test formatting a range of lines with an option of rustfmt. `rasp fmt --range` works differently: it formats the file and takes over the changes in the range.

## Whole projects against cargo fmt

706 packages of 175 repositories, each formatted in a copy with `cargo fmt` until nothing changed and in another copy with `rasp fmt`. This also compares which files are formatted, with the edition from `Cargo.toml`, skipped modules and Windows line endings.

@P

## How the files were chosen

The 175 repositories are those behind the most downloaded packages of crates.io. Their files come from the published packages, which record the commit they were built from, and not from a clone. A package leaves out the `rustfmt.toml` in the root of its repository, so project configuration is covered by the Rust source tree, by the packages that include their own file and by the made-up files.

| Repository | Packages | Commits | Files | Identical | Refused by both | Left alone by rasp | rustfmt gave up |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 10xgenomics/lz4-rs | 1 | 5f52707d2 | 3 | 3 | 0 | 0 | 0 |
| 1password/arboard | 1 | 5f5c86379 | 14 | 14 | 0 | 0 | 0 |
| 3hren/msgpack-rust | 2 | cf880019f | 58 | 58 | 0 | 0 | 0 |
| abonander/mime_guess | 1 | 805964fb5 | 7 | 7 | 0 | 0 | 0 |
| achanda/ipnetwork | 1 | c2812a91a | 8 | 8 | 0 | 0 | 0 |
| aclysma/profiling | 1 | 827155117 | 8 | 8 | 0 | 0 | 0 |
| actyx/sync_wrapper | 1 | e6c437368 | 1 | 1 | 0 | 0 | 0 |
| acw/simple_asn1 | 1 | 7712c7cb4 | 1 | 1 | 0 | 0 | 0 |
| aetf/unicode-truncate | 1 | ce5808f18 | 4 | 4 | 0 | 0 | 0 |
| akhilles/crc-catalog | 1 | ed4ad631f | 4 | 4 | 0 | 0 | 0 |
| akubera/bigdecimal-rs | 1 | 374b2a219 | 54 | 54 | 0 | 0 | 0 |
| alacritty/vte | 2 | 3b3da71c3, ebc4a4d72 | 7 | 7 | 0 | 0 | 0 |
| alexcrichton/bzip2-rs | 1 | f5f9d090d | 2 | 2 | 0 | 0 | 0 |
| alexcrichton/filetime | 1 | 13bf4e976 | 11 | 11 | 0 | 0 | 0 |
| alexcrichton/openssl-src-rs | 1 | ae1daee49 | 1 | 1 | 0 | 0 | 0 |
| alexcrichton/scoped-tls | 1 | c0ff7bf6d | 1 | 1 | 0 | 0 | 0 |
| alexcrichton/wait-timeout | 1 | bda62e312 | 7 | 7 | 0 | 0 | 0 |
| alexhuszagh/minimal-lexical | 1 | e997c4665 | 31 | 31 | 0 | 0 | 0 |
| alexhuszagh/rust-lexical | 6 | ddfc0f6bf | 143 | 143 | 0 | 0 | 0 |
| algesten/ureq | 1 | 3334a2268 | 49 | 49 | 0 | 0 | 0 |
| algesten/ureq-proto | 1 | 24dc66a19 | 46 | 46 | 0 | 0 | 0 |
| algesten/utf8-zero | 1 | b6967a15e | 4 | 4 | 0 | 0 | 0 |
| allan2/dotenvy | 1 | e330110a7 | 29 | 29 | 0 | 0 | 0 |
| altf02/x11-rs | 1 | fced94ef6 | 30 | 30 | 0 | 0 | 0 |
| altsysrq/rusty-fork | 1 | 22b6d8903 | 7 | 7 | 0 | 0 | 0 |
| amanieu/atomic-rs | 1 | c857da75c | 4 | 4 | 0 | 0 | 0 |
| amanieu/parking_lot | 3 | 1a5c3dd5c | 41 | 41 | 0 | 0 | 0 |
| amanieu/thread_local-rs | 1 | 472419925 | 3 | 3 | 0 | 0 | 0 |
| andrewhickman/fs-err | 1 | 7cc7750aa | 15 | 15 | 0 | 0 | 0 |
| andrewhickman/prost-reflect | 1 | 2d0e1847a | 32 | 32 | 0 | 0 | 0 |
| andylokandy/arraydeque | 1 | 2ccf30574 | 4 | 4 | 0 | 0 | 0 |
| apache/arrow-rs | 6 | - | 203 | 203 | 0 | 0 | 0 |
| apache/arrow-rs-object-store | 1 | - | 61 | 61 | 0 | 0 | 0 |
| arcnmx/serde-value | 1 | 47190f5a9 | 3 | 3 | 0 | 0 | 0 |
| ardaku/wasite | 1 | 3f7d6ad92 | 1 | 1 | 0 | 0 | 0 |
| ardaku/whoami | 1 | 849ca1394 | 18 | 18 | 0 | 0 | 0 |
| arkworks-rs/algebra | 4 | a5460be2d, d168323a6 | 60 | 60 | 0 | 0 | 0 |
| arkworks-rs/std | 1 | 72450ec48 | 8 | 8 | 0 | 0 | 0 |
| as1100k/pastey | 1 | c377d07c9 | 5 | 5 | 0 | 0 | 0 |
| asomers/mockall | 2 | fc2c853cf | 12 | 11 | 1 | 0 | 0 |
| assert-rs/predicates-rs | 3 | f54f2cd01 | 30 | 30 | 0 | 0 | 0 |
| async-rs/futures-timer | 1 | e21263eaa | 12 | 12 | 0 | 0 | 0 |
| awesomized/crc-fast-rust | 1 | 3a853cc7d | 59 | 59 | 0 | 0 | 0 |
| aws/aws-lc-rs | 2 | e322e42f8 | 143 | 143 | 0 | 0 | 0 |
| awslabs/aws-sdk-rust | 4 | 2637d645c | 1749 | 1749 | 0 | 0 | 0 |
| awslabs/smithy-rs | 1 | - | 11 | 11 | 0 | 0 | 0 |
| awxkee/moxcms | 1 | 7f4b57390 | 126 | 126 | 0 | 0 | 0 |
| awxkee/pxfm | 1 | 2820c7b2a | 258 | 258 | 0 | 0 | 0 |
| axelf4/unicode-linebreak | 1 | - | 3 | 3 | 0 | 0 | 0 |
| besok/jsonpath-rust | 1 | a1ed9e69e | 21 | 21 | 0 | 0 | 0 |
| bheisler/tinytemplate | 1 | 522605e72 | 7 | 7 | 0 | 0 | 0 |
| bincode-org/bincode | 1 | 930e32cb3 | 1 | 1 | 0 | 0 | 0 |
| bitflags/bitflags | 1 | 80ce9b545 | 51 | 51 | 0 | 0 | 0 |
| bitshifter/glam-rs | 1 | d902673a9 | 248 | 248 | 0 | 0 | 0 |
| bitvecto-rs/bitvec | 1 | f90d81cac | 66 | 66 | 0 | 0 | 0 |
| bkchr/proc-macro-crate | 1 | 8f3d8b045 | 2 | 2 | 0 | 0 | 0 |
| blake3-team/blake3 | 1 | 3d2992d47 | 21 | 21 | 0 | 0 | 0 |
| bluejekyll/enum-as-inner | 1 | 7fc8fb561 | 7 | 7 | 0 | 0 | 0 |
| bluk/leb128fmt | 1 | 8bf933b6c | 1 | 1 | 0 | 0 | 0 |
| bluss/arrayvec | 1 | f1a575396 | 14 | 14 | 0 | 0 | 0 |
| bluss/maplit | 1 | 04936f703 | 2 | 2 | 0 | 0 | 0 |
| bluss/matrixmultiply | 1 | 07f968c20 | 28 | 28 | 0 | 0 | 0 |
| bluss/rawpointer | 1 | e4f5800e8 | 1 | 1 | 0 | 0 | 0 |
| bluss/scopeguard | 1 | bb9882228 | 2 | 2 | 0 | 0 | 0 |
| boa-dev/ryu-js | 1 | 247e2308c | 31 | 31 | 0 | 0 | 0 |
| bojand/infer | 1 | cb05400c5 | 14 | 14 | 0 | 0 | 0 |
| brendanzab/approx | 1 | 82fd94598 | 11 | 11 | 0 | 0 | 0 |
| brendanzab/codespan | 1 | ef354877a | 15 | 15 | 0 | 0 | 0 |
| briansmith/ring | 1 | 2723abbca | 168 | 168 | 0 | 0 | 0 |
| briansmith/untrusted | 1 | 89c8b8415 | 5 | 5 | 0 | 0 | 0 |
| briansmith/webpki | 1 | 25c183db3 | 17 | 17 | 0 | 0 | 0 |
| burntsushi/aho-corasick | 1 | 5178060ce | 32 | 32 | 0 | 0 | 0 |
| burntsushi/bstr | 1 | cb7e1d407 | 35 | 35 | 0 | 0 | 0 |
| burntsushi/byteorder | 1 | 26fab7072 | 3 | 3 | 0 | 0 | 0 |
| burntsushi/encoding_rs_io | 1 | 04268d951 | 2 | 2 | 0 | 0 | 0 |
| burntsushi/jiff | 5 | 3b1bdf9d7, eaac039b8 | 122 | 122 | 0 | 0 | 0 |
| burntsushi/memchr | 1 | 9a179612d | 45 | 45 | 0 | 0 | 0 |
| burntsushi/ripgrep | 2 | 669cb4c75 | 19 | 19 | 0 | 0 | 0 |
| burntsushi/rust-csv | 2 | 4a3997e91, a0a3c9e4b | 53 | 53 | 0 | 0 | 0 |
| burntsushi/rust-snappy | 1 | 29fcab536 | 17 | 17 | 0 | 0 | 0 |
| burntsushi/same-file | 1 | 5799cd323 | 6 | 6 | 0 | 0 | 0 |
| burntsushi/termcolor | 1 | 71f0921f1 | 1 | 1 | 0 | 0 | 0 |
| burntsushi/ucd-generate | 1 | 58e556b8f | 4 | 4 | 0 | 0 | 0 |
| burntsushi/walkdir | 1 | b060d3a17 | 46 | 46 | 0 | 0 | 0 |
| burntsushi/winapi-util | 1 | 803874c57 | 5 | 5 | 0 | 0 | 0 |
| byron/pulldown-cmark-to-cmark | 1 | 7cbd48855 | 4 | 4 | 0 | 0 | 0 |
| bytecodealliance/rustix | 1 | 643f13e61 | 318 | 318 | 0 | 0 | 0 |
| bytecodealliance/target-lexicon | 1 | eb619a2f8 | 7 | 7 | 0 | 0 | 0 |
| bytecodealliance/wasi-rs | 3 | 1df9d19d6, 4d393bb3a, e8cc827d3 | 29 | 29 | 0 | 0 | 0 |
| bytecodealliance/wasm-tools | 5 | 9929c14cf | 164 | 164 | 0 | 0 | 0 |
| bytecodealliance/wit-bindgen | 5 | 62a2af5db, ca4140d3b | 58 | 58 | 0 | 0 | 0 |
| bytesize-rs/bytesize | 1 | c904bae4b | 11 | 11 | 0 | 0 | 0 |
| cameron1024/unarray | 1 | 0151bf12f | 5 | 5 | 0 | 0 | 0 |
| camino-rs/camino | 1 | 86ed28351 | 6 | 6 | 0 | 0 | 0 |
| cbreeden/fxhash | 1 | - | 2 | 2 | 0 | 0 | 0 |
| cesarb/constant_time_eq | 1 | 7ef12b714 | 11 | 11 | 0 | 0 | 0 |
| chanced/jsonptr | 1 | 41a813bd4 | 11 | 11 | 0 | 0 | 0 |
| chipsenkbeil/typed-path | 1 | 93554f5a6 | 61 | 61 | 0 | 0 | 0 |
| chris-morgan/symlink | 1 | - | 4 | 4 | 0 | 0 | 0 |
| chronotope/chrono | 1 | 99a1d5623 | 44 | 44 | 0 | 0 | 0 |
| chronotope/chrono-tz | 1 | e15d1f308 | 11 | 11 | 0 | 0 | 0 |
| chronotope/humantime | 1 | fc092817f | 6 | 6 | 0 | 0 | 0 |
| chyh1990/yaml-rust | 1 | 6cd3ce4ab | 9 | 9 | 0 | 0 | 0 |
| clap-rs/clap | 5 | 487474f01, 54fac10c7, db86ef6ec | 182 | 182 | 0 | 0 | 0 |
| colin-kiegel/rust-derive-builder | 3 | fc18dd236 | 71 | 71 | 0 | 0 | 0 |
| comex/rust-shlex | 1 | e82b1411b | 2 | 2 | 0 | 0 | 0 |
| commons-rs/unit-prefix | 1 | 776743a0c | 3 | 3 | 0 | 0 | 0 |
| composefs/tar-rs | 1 | 345f69252 | 15 | 15 | 0 | 0 | 0 |
| console-rs/console | 1 | aeb87b8a3 | 11 | 11 | 0 | 0 | 0 |
| console-rs/indicatif | 1 | e4d49d8ea | 30 | 30 | 0 | 0 | 0 |
| contain-rs/bit-vec | 2 | 3de27646d, cd5b4392b | 10 | 10 | 0 | 0 | 0 |
| contain-rs/linked-hash-map | 1 | dfc4a5727 | 3 | 3 | 0 | 0 | 0 |
| contain-rs/vec-map | 1 | 9509befa7 | 1 | 1 | 0 | 0 | 0 |
| creepyskeleton/proc-macro-error | 2 | e231741c4 | 30 | 30 | 0 | 0 | 0 |
| criterion-rs/criterion.rs | 2 | 7f0d74553 | 83 | 83 | 0 | 0 | 0 |
| crossbeam-rs/crossbeam | 6 | 2920c9842 | 92 | 92 | 0 | 0 | 0 |
| crossterm-rs/crossterm | 1 | 36d95b26a | 57 | 57 | 0 | 0 | 0 |
| crossterm-rs/crossterm-winapi | 1 | 9b19db7d2 | 17 | 17 | 0 | 0 | 0 |
| cryptocorrosion/cryptocorrosion | 1 | 000a6cd6b | 6 | 6 | 0 | 0 | 0 |
| cuviper/autocfg | 1 | f6fab9e91 | 15 | 15 | 0 | 0 | 0 |
| dalek-cryptography/curve25519-dalek | 4 | 07bef73ff, 72761ca6b, d0d2dd786 | 83 | 83 | 0 | 0 | 0 |
| dalek-cryptography/subtle | 1 | 5457b5448 | 2 | 2 | 0 | 0 | 0 |
| danaugrs/overload | 1 | 4a8ec5b58 | 7 | 7 | 0 | 0 | 0 |
| danburkert/fs2-rs | 1 | - | 3 | 3 | 0 | 0 | 0 |
| davidpdrsn/assert-json-diff | 1 | bca0d2c59 | 5 | 5 | 0 | 0 | 0 |
| daxpedda/web-time | 1 | 2d200ded3 | 7 | 7 | 0 | 0 | 0 |
| dcchut/async-recursion | 1 | b33ad72c9 | 42 | 42 | 0 | 0 | 0 |
| deadpool-rs/deadpool | 2 | 362391f64, bba260f93 | 29 | 29 | 0 | 0 | 0 |
| derekdreery/normalize-line-endings | 1 | 4616e54a7 | 1 | 1 | 0 | 0 | 0 |
| dermesser/integer-encoding-rs | 1 | e0a10d01e | 10 | 10 | 0 | 0 | 0 |
| detegr/rust-ctrlc | 1 | d9b499d13 | 13 | 13 | 0 | 0 | 0 |
| dignifiedquire/num-bigint | 1 | e53190dc4 | 35 | 35 | 0 | 0 | 0 |
| dimakudosh/difflib | 1 | - | 6 | 6 | 0 | 0 | 0 |
| dimforge/nalgebra | 1 | 5f927f6c8 | 282 | 282 | 0 | 0 | 0 |
| dirs-dev/dirs-sys-rs | 1 | 8bcd4aa2c | 2 | 2 | 0 | 0 | 0 |
| dirs/dirs-rs | 1 | 793c8a97b | 5 | 5 | 0 | 0 | 0 |
| djc/hashlink | 1 | e5ed7e854 | 9 | 9 | 0 | 0 | 0 |
| djc/hostname | 1 | c69770923 | 7 | 7 | 0 | 0 | 0 |
| djc/rustc-version-rs | 1 | eeca449cc | 2 | 2 | 0 | 0 | 0 |
| djkoloski/rend | 1 | 5542ebe4c | 6 | 6 | 0 | 0 | 0 |
| dnsl48/fraction | 1 | a37d828a2 | 54 | 54 | 0 | 0 | 0 |
| doumanash/clipboard-win | 1 | a71229f8e | 13 | 13 | 0 | 0 | 0 |
| doumanash/error-code | 1 | e4615e514 | 7 | 7 | 0 | 0 | 0 |
| doumanash/xxhash-rust | 1 | 950096ce3 | 16 | 16 | 0 | 0 | 0 |
| dropbox/rust-alloc-no-stdlib | 2 | 0a81fd692, c87781251 | 19 | 19 | 0 | 0 | 0 |
| dropbox/rust-brotli | 1 | 013d682bc | 76 | 76 | 0 | 0 | 0 |
| dropbox/rust-brotli-decompressor | 1 | e41b4179f | 34 | 34 | 0 | 0 | 0 |
| droundy/arrayref | 1 | f8d0299d8 | 4 | 4 | 0 | 0 | 0 |
| dtolnay/anyhow | 1 | c89c9b82b | 36 | 36 | 0 | 0 | 0 |
| dtolnay/async-trait | 1 | 82e7e9edd | 27 | 27 | 0 | 0 | 0 |
| dtolnay/dtoa | 1 | 4c30faa2d | 5 | 5 | 0 | 0 | 0 |
| dtolnay/dyn-clone | 1 | 1d2d15c5d | 7 | 7 | 0 | 0 | 0 |
| dtolnay/erased-serde | 1 | fdc0ccb15 | 18 | 17 | 1 | 0 | 0 |
| dtolnay/indoc | 2 | 7eb448185 | 25 | 25 | 0 | 0 | 0 |
| dtolnay/inventory | 1 | 099513896 | 10 | 10 | 0 | 0 | 0 |
| dtolnay/itoa | 1 | 9339ca99a | 4 | 4 | 0 | 0 | 0 |
| dtolnay/paste | 1 | a2c7e2787 | 24 | 24 | 0 | 0 | 0 |
| dtolnay/path-to-error | 1 | 097ed8772 | 7 | 7 | 0 | 0 | 0 |
| dtolnay/prettyplease | 1 | 49e50897b | 29 | 29 | 0 | 0 | 0 |
| dtolnay/proc-macro-hack | 1 | fe0889cb7 | 11 | 11 | 0 | 0 | 0 |
| dtolnay/proc-macro2 | 1 | ed8a54976 | 22 | 22 | 0 | 0 | 0 |
| dtolnay/quote | 1 | 723dcb47d | 17 | 17 | 0 | 0 | 0 |
| dtolnay/ref-cast | 2 | 971b90557 | 22 | 22 | 0 | 0 | 0 |
| dtolnay/rustversion | 1 | 3a7c76605 | 24 | 24 | 0 | 0 | 0 |
| dtolnay/ryu | 1 | f0b52bb19 | 28 | 28 | 0 | 0 | 0 |
| dtolnay/semver | 1 | 7625c7aa3 | 15 | 15 | 0 | 0 | 0 |
| dtolnay/seq-macro | 1 | 828442657 | 8 | 8 | 0 | 0 | 0 |
| dtolnay/serde-repr | 1 | 205ce23cf | 10 | 10 | 0 | 0 | 0 |
| dtolnay/serde-untagged | 1 | 3097fd8be | 8 | 8 | 0 | 0 | 0 |
| dtolnay/serde-yaml | 1 | 2009506d3 | 28 | 28 | 0 | 0 | 0 |
| dtolnay/syn | 1 | 97ec37dda | 96 | 96 | 0 | 0 | 0 |
| dtolnay/thiserror | 2 | b1827ee06 | 68 | 68 | 0 | 0 | 0 |
| dtolnay/typeid | 1 | b06a3c08a | 3 | 3 | 0 | 0 | 0 |
| dtolnay/unicode-ident | 1 | c1ac3afb7 | 11 | 11 | 0 | 0 | 0 |
| dtolnay/unsafe-libyaml | 1 | a7b8d1fbd | 20 | 20 | 0 | 0 | 0 |
| dtolnay/zmij | 1 | 7b7cc48b5 | 9 | 9 | 0 | 0 | 0 |
| dylni/os_str_bytes | 1 | 0edc7898e | 21 | 21 | 0 | 0 | 0 |
| ebarnard/rust-plist | 1 | 4c6c22204 | 32 | 32 | 0 | 0 | 0 |
| eira-fransham/crunchy | 1 | ba7b86cea | 2 | 2 | 0 | 0 | 0 |
| elastio/bon | 2 | e9881a741 | 164 | 163 | 1 | 0 | 0 |
| elzair/page_size_rs | 1 | ae67d388f | 1 | 1 | 0 | 0 | 0 |
| embarkstudios/cfg-expr | 1 | 7e43423c5 | 11 | 11 | 0 | 0 | 0 |
| emilio/precomputed-hash | 1 | - | 1 | 1 | 0 | 0 | 0 |
| eminence/terminal-size | 1 | cad29f645 | 4 | 4 | 0 | 0 | 0 |
| emk/cesu8-rs | 1 | - | 2 | 2 | 0 | 0 | 0 |
| enarx/ciborium | 3 | fdf3ec5c5 | 26 | 26 | 0 | 0 | 0 |
| enarx/flagset | 1 | a268760a2 | 1 | 1 | 0 | 0 | 0 |
| etemesi254/zune-image | 2 | 86b84ffc9, eea06300e | 55 | 55 | 0 | 0 | 0 |
| eyre-rs/eyre | 1 | b7014af68 | 32 | 32 | 0 | 0 | 0 |
| fancy-regex/fancy-regex | 1 | c8c3778f1 | 36 | 36 | 0 | 0 | 0 |
| ferrilab/ferrilab | 2 | 25ca04837, d45d8fddb | 5 | 5 | 0 | 0 | 0 |
| fitzgen/bumpalo | 1 | 9b301879f | 10 | 10 | 0 | 0 | 0 |
| fitzgen/id-arena | 1 | 52bd3681c | 3 | 3 | 0 | 0 | 0 |
| fitzgen/peeking_take_while | 1 | f201f1457 | 1 | 1 | 0 | 0 | 0 |
| fizyk20/generic-array | 1 | 6b6c76f39 | 23 | 23 | 0 | 0 | 0 |
| fkoep/downcast-rs | 1 | 14a52c588 | 5 | 5 | 0 | 0 | 0 |
| frommi/miniz_oxide | 1 | 4e582392d | 14 | 14 | 0 | 0 | 0 |
| gdesmott/system-deps | 1 | 22e634882 | 5 | 5 | 0 | 0 | 0 |
| gentoo90/winreg-rs | 1 | d14c8bd67 | 29 | 29 | 0 | 0 | 0 |
| getsentry/rust-debugid | 1 | - | 4 | 4 | 0 | 0 | 0 |
| gilnaa/memoffset | 1 | 153fc3d50 | 5 | 5 | 0 | 0 | 0 |
| gimli-rs/addr2line | 1 | 61b28a49f | 8 | 8 | 0 | 0 | 0 |
| gimli-rs/cpp_demangle | 1 | d50665873 | 10 | 10 | 0 | 0 | 0 |
| gimli-rs/gimli | 1 | 0863a36ad | 48 | 48 | 0 | 0 | 0 |
| gimli-rs/object | 1 | 7b4437848 | 128 | 128 | 0 | 0 | 0 |
| gnomeddev/proc-macro-error-2 | 2 | 4302a1d74, 9b129234e | 27 | 27 | 0 | 0 | 0 |
| google/flatbuffers | 1 | 2dd7856f4 | 14 | 14 | 0 | 0 | 0 |
| google/zerocopy | 2 | 6ad9091ba | 258 | 258 | 0 | 0 | 0 |
| googlefonts/fontations | 3 | 73fab6938, ef666662f | 355 | 355 | 0 | 0 | 0 |
| gresau/schemars | 2 | 4791bb735 | 119 | 119 | 0 | 0 | 0 |
| grpc/grpc-rust | 4 | d993440cf | 70 | 70 | 0 | 0 | 0 |
| guillaumegomez/doc-comment | 1 | 2cf5d3c85 | 2 | 2 | 0 | 0 | 0 |
| guillaumegomez/sysinfo | 1 | e416a0ee7 | 134 | 133 | 1 | 0 | 0 |
| gyscos/zstd-rs | 3 | 6a8ecdfd1 | 56 | 56 | 0 | 0 | 0 |
| gz/rust-cpuid | 1 | aefadf7dd | 14 | 14 | 0 | 0 | 0 |
| hannobraun/inotify-rs | 1 | 7f1a80014 | 10 | 10 | 0 | 0 | 0 |
| hannobraun/inotify-sys | 1 | 7777596bd | 2 | 2 | 0 | 0 | 0 |
| harfbuzz/ttf-parser | 1 | 56c33b910 | 81 | 81 | 0 | 0 | 0 |
| harryfei/which-rs | 1 | 74cacac6e | 9 | 9 | 0 | 0 | 0 |
| havarnov/multimap | 1 | 7d71ab594 | 3 | 3 | 0 | 0 | 0 |
| hawkw/matchers | 1 | a73b203f9 | 1 | 1 | 0 | 0 | 0 |
| hawkw/sharded-slab | 1 | 40579b92d | 20 | 20 | 0 | 0 | 0 |
| hdrhistogram/hdrhistogram_rust | 1 | 199643836 | 40 | 40 | 0 | 0 | 0 |
| hermit-os/hermit-rs | 1 | c0b97d12a | 2 | 2 | 0 | 0 | 0 |
| hickory-dns/hickory-dns | 2 | 12fd043e6 | 122 | 122 | 0 | 0 | 0 |
| hickory-dns/resolv-conf | 1 | 36ddfe14c | 4 | 4 | 0 | 0 | 0 |
| hjr3/hyper-timeout | 1 | b395dd6d5 | 4 | 4 | 0 | 0 | 0 |
| hoxxep/rapidhash | 1 | 7eb34028b | 36 | 36 | 0 | 0 | 0 |
| hsivonen/encoding_rs | 1 | 8e8556af3 | 23 | 23 | 0 | 0 | 0 |
| hsivonen/idna_adapter | 1 | 1d9782f32 | 1 | 1 | 0 | 0 | 0 |
| hsivonen/multiversion_no_op | 1 | 5463f2d92 | 1 | 1 | 0 | 0 | 0 |
| hsivonen/utf16_iter | 1 | 73241a546 | 6 | 6 | 0 | 0 | 0 |
| hsivonen/utf8_iter | 1 | 17ac91ec5 | 7 | 7 | 0 | 0 | 0 |
| hsivonen/utf_types | 1 | 3e8dc643b | 3 | 3 | 0 | 0 | 0 |
| hsivonen/write16 | 1 | 0fea9edd7 | 1 | 1 | 0 | 0 | 0 |
| hyperium/h2 | 1 | ea0a5d529 | 58 | 58 | 0 | 0 | 0 |
| hyperium/headers | 2 | 50bfa1e1a, b8cf384cc | 79 | 74 | 5 | 0 | 0 |
| hyperium/http | 1 | 91b02a184 | 25 | 25 | 0 | 0 | 0 |
| hyperium/http-body | 2 | 07838bd97, 2fb78de9c | 23 | 23 | 0 | 0 | 0 |
| hyperium/hyper | 1 | 16ac4b5f4 | 64 | 64 | 0 | 0 | 0 |
| hyperium/hyper-tls | 1 | 0265e166a | 4 | 4 | 0 | 0 | 0 |
| hyperium/hyper-util | 1 | 7924e4544 | 56 | 56 | 0 | 0 | 0 |
| hyperium/mime | 1 | 89e3ef41c | 6 | 6 | 0 | 0 | 0 |
| ia0/data-encoding | 1 | 834737d9c | 1 | 1 | 0 | 0 | 0 |
| ibraheemdev/matchit | 1 | 4b5a2c356 | 12 | 12 | 0 | 0 | 0 |
| idanarye/rust-typed-builder | 1 | e00149d60 | 8 | 8 | 0 | 0 | 0 |
| idubrov/json-patch | 1 | a07122dbf | 2 | 2 | 0 | 0 | 0 |
| ihrwein/backoff | 1 | 08f4e2111 | 13 | 13 | 0 | 0 | 0 |
| illicitonion/num_enum | 2 | f11d81c6c | 50 | 50 | 0 | 0 | 0 |
| image-rs/byteorder-lite | 1 | 7d44da06a | 2 | 2 | 0 | 0 | 0 |
| image-rs/color_quant | 1 | 0e2e48b82 | 3 | 3 | 0 | 0 | 0 |
| image-rs/fdeflate | 1 | c365c7e6f | 6 | 6 | 0 | 0 | 0 |
| image-rs/image | 1 | 76e57184f | 77 | 77 | 0 | 0 | 0 |
| image-rs/image-gif | 1 | a0127e2ac | 9 | 9 | 0 | 0 | 0 |
| image-rs/image-png | 1 | 2a3f98024 | 29 | 29 | 0 | 0 | 0 |
| image-rs/image-tiff | 1 | e41159ce0 | 33 | 33 | 0 | 0 | 0 |
| image-rs/image-webp | 1 | a82237884 | 20 | 20 | 0 | 0 | 0 |
| image-rs/weezl | 1 | dd369670c | 22 | 22 | 0 | 0 | 0 |
| indexmap-rs/equivalent | 1 | 4ee88130b | 1 | 1 | 0 | 0 | 0 |
| indexmap-rs/indexmap | 1 | ddc939061 | 33 | 33 | 0 | 0 | 0 |
| indiv0/lazycell | 1 | b78f3f10c | 2 | 2 | 0 | 0 | 0 |
| iqlusioninc/crates | 1 | 70eaa76ea | 1 | 1 | 0 | 0 | 0 |
| iwillspeak/rust-onig | 1 | 3572dd210 | 22 | 22 | 0 | 0 | 0 |
| jamesmunns/cobs.rs | 1 | dd983bf63 | 4 | 4 | 0 | 0 | 0 |
| jamesmunns/postcard | 1 | f02e1047f | 20 | 20 | 0 | 0 | 0 |
| japaric/cast.rs | 1 | 052288097 | 2 | 2 | 0 | 0 | 0 |
| jcreekmore/pem-rs | 1 | f3bcf613b | 4 | 4 | 0 | 0 | 0 |
| jedisct1/rust-siphash | 1 | 83bbc8470 | 6 | 6 | 0 | 0 | 0 |
| jeltef/derive_more | 2 | f7bb41ac0 | 219 | 219 | 0 | 0 | 0 |
| jeromefroe/lru-rs | 1 | 4a7baad19 | 1 | 1 | 0 | 0 | 0 |
| jethrogb/rust-cexpr | 1 | c7ccdfbc3 | 5 | 5 | 0 | 0 | 0 |
| jhpratt/deranged | 1 | aeb03a4be | 3 | 3 | 0 | 0 | 0 |
| jhpratt/num-conv | 1 | b022fe87a | 1 | 1 | 0 | 0 | 0 |
| jhpratt/num_threads | 1 | c19f00d55 | 6 | 6 | 0 | 0 | 0 |
| jhpratt/powerfmt | 1 | 3dd45162a | 5 | 5 | 0 | 0 | 0 |
| jni-rs/jni-rs | 2 | f396f5a9d | 70 | 70 | 0 | 0 | 0 |
| jni-rs/jni-sys | 2 | 64d77b7a5, 65ea27904 | 2 | 2 | 0 | 0 | 0 |
| johnstonskj/rust-email_address | 1 | 57c19578b | 9 | 9 | 0 | 0 | 0 |
| jonas-schievink/adler | 1 | a94f525f6 | 3 | 3 | 0 | 0 | 0 |
| jonasbb/serde_with | 2 | d32ab8afc | 89 | 89 | 0 | 0 | 0 |
| katharostech/cfg_aliases | 1 | e069ce61e | 2 | 2 | 0 | 0 | 0 |
| keats/jsonwebtoken | 1 | 3b6f68fcd | 32 | 32 | 0 | 0 | 0 |
| keruspe/async-global-executor | 1 | 92eb2e941 | 7 | 7 | 0 | 0 | 0 |
| knurling-rs/defmt | 3 | 719491ca3 | 92 | 92 | 0 | 0 | 0 |
| kokakiwi/rust-hex | 1 | b2b4370b5 | 6 | 6 | 0 | 0 | 0 |
| kornelski/dunce | 1 | 1ee29a835 | 1 | 1 | 0 | 0 | 0 |
| kornelski/rust-rgb | 1 | f453adedb | 24 | 24 | 0 | 0 | 0 |
| kornelski/rust-security-framework | 2 | 5f6e65114 | 62 | 62 | 0 | 0 | 0 |
| kornelski/rust_urlencoding | 1 | 3cc277fc4 | 4 | 4 | 0 | 0 | 0 |
| kornelski/xml-rs | 1 | 677b0faa8 | 1 | 1 | 0 | 0 | 0 |
| krisprice/ipnet | 1 | 2993c8b05 | 11 | 11 | 0 | 0 | 0 |
| kylemayes/clang-sys | 1 | 8844c2129 | 10 | 10 | 0 | 0 | 0 |
| la10736/rstest | 2 | 1ba1fd960 | 128 | 127 | 1 | 0 | 0 |
| lambda-fairy/rust-errno | 1 | 4e3a9fc63 | 6 | 6 | 0 | 0 | 0 |
| launchbadge/sqlx | 6 | 30f4eae07 | 339 | 339 | 0 | 0 | 0 |
| lifthrasiir/num-cmp | 1 | - | 2 | 2 | 0 | 0 | 0 |
| linebender/kurbo | 1 | da6747a94 | 49 | 49 | 0 | 0 | 0 |
| linebender/tiny-skia | 2 | e48b90277 | 80 | 80 | 0 | 0 | 0 |
| llogiq/bytecount | 1 | f06647f90 | 11 | 11 | 0 | 0 | 0 |
| lo48576/iri-string | 1 | f2f56a619 | 68 | 68 | 0 | 0 | 0 |
| lokathor/bytemuck | 2 | 839ee557d, f363643e9 | 28 | 28 | 0 | 0 | 0 |
| lokathor/safe_arch | 1 | d45ee8c53 | 46 | 46 | 0 | 0 | 0 |
| lokathor/tinyvec | 1 | e343bbbb5 | 22 | 22 | 0 | 0 | 0 |
| lokathor/wide | 1 | af1f0e869 | 52 | 52 | 0 | 0 | 0 |
| lolirofle/endian-type | 1 | bed2afaf0 | 1 | 1 | 0 | 0 | 0 |
| lukaskalbertodt/litrs | 1 | 264dc9a1c | 23 | 23 | 0 | 0 | 0 |
| lukemathwalker/wiremock-rs | 1 | 6b193047b | 21 | 21 | 0 | 0 | 0 |
| lunacookies/etcetera | 1 | 07b3f5499 | 10 | 10 | 0 | 0 | 0 |
| m4b/scroll | 1 | 7d6d5acb3 | 9 | 9 | 0 | 0 | 0 |
| maciejhirsz/logos | 3 | 1235c888a | 50 | 50 | 0 | 0 | 0 |
| mackwic/colored | 1 | 5204a2661 | 14 | 14 | 0 | 0 | 0 |
| madsmtm/objc2 | 6 | 7b1abfd75, 8852b4241, 8d214f547 and 2 more | 429 | 429 | 0 | 0 | 0 |
| magiclen/educe | 1 | 46d86291b | 101 | 101 | 0 | 0 | 0 |
| magiclen/enum-ordinalize | 2 | 07b921ace, 1f08c14ba | 7 | 7 | 0 | 0 | 0 |
| manishearth/pathdiff | 1 | 5180ff5b2 | 1 | 1 | 0 | 0 | 0 |
| manishearth/triomphe | 1 | 1c3cfa221 | 11 | 11 | 0 | 0 | 0 |
| marcianx/downcast-rs | 1 | d30dcb420 | 3 | 3 | 0 | 0 | 0 |
| marcusgrass/http-range-header | 1 | a876a6faf | 2 | 2 | 0 | 0 | 0 |
| marshallpierce/rust-base64 | 1 | 069bf7067 | 26 | 26 | 0 | 0 | 0 |
| marwes/combine | 1 | a875679a1 | 24 | 24 | 0 | 0 | 0 |
| matklad/once_cell | 1 | 80fe900b2 | 18 | 18 | 0 | 0 | 0 |
| matthias247/futures-intrusive | 1 | 0adfe0e66 | 35 | 35 | 0 | 0 | 0 |
| mattiasbuelens/wasm-streams | 1 | 3feddba77 | 47 | 47 | 0 | 0 | 0 |
| mbrubeck/by_address | 1 | bb921a29e | 1 | 1 | 0 | 0 | 0 |
| mbrubeck/rust-debug-unreachable | 1 | 4b3fa6e0b | 3 | 3 | 0 | 0 | 0 |
| mcarton/rust-derivative | 1 | 770c67484 | 98 | 91 | 7 | 0 | 0 |
| mcgoo/vcpkg-rs | 1 | e7d37e095 | 1 | 1 | 0 | 0 | 0 |
| mcountryman/simd-adler32 | 1 | d93164f98 | 10 | 10 | 0 | 0 | 0 |
| mdsteele/rust-cfb | 1 | 53c89df54 | 37 | 37 | 0 | 0 | 0 |
| meithecatte/enumflags2 | 2 | 332c37f47 | 6 | 6 | 0 | 0 | 0 |
| metrics-rs/metrics | 2 | 1ada67c18, d99f856fe | 55 | 55 | 0 | 0 | 0 |
| metrics-rs/quanta | 1 | 1e2505d04 | 15 | 15 | 0 | 0 | 0 |
| mgeisler/smawk | 1 | 930fe5044 | 9 | 9 | 0 | 0 | 0 |
| mgeisler/textwrap | 1 | 5246c6367 | 17 | 17 | 0 | 0 | 0 |
| mheffner/rust-sketches-ddsketch | 1 | 5456e9c38 | 9 | 9 | 0 | 0 | 0 |
| michaelsproul/rust_nibble_vec | 1 | 7b8ab5566 | 4 | 4 | 0 | 0 | 0 |
| michaelsproul/rust_radix_trie | 1 | 35e5db9a7 | 18 | 18 | 0 | 0 | 0 |
| microsoft/windows-rs | 6 | 32c314449, ac9f713f1, d468916ac | 258 | 258 | 0 | 0 | 0 |
| mikedilger/float-cmp | 1 | 493f312ac | 6 | 6 | 0 | 0 | 0 |
| mit-plv/fiat-crypto | 1 | 67316f05d | 33 | 31 | 0 | 0 | 2 |
| mitsuhiko/fragile | 1 | d5aa305dd | 11 | 11 | 0 | 0 | 0 |
| mitsuhiko/insta | 1 | 5df39ceaf | 33 | 33 | 0 | 0 | 0 |
| mitsuhiko/sha1-smol | 1 | f9d88bd70 | 2 | 2 | 0 | 0 | 0 |
| mitsuhiko/similar | 1 | 71c0b061c | 31 | 31 | 0 | 0 | 0 |
| mmastrac/linktime | 1 | ceb76f981 | 14 | 14 | 0 | 0 | 0 |
| modelcontextprotocol/rust-sdk | 1 | e447c074e | 191 | 191 | 0 | 0 | 0 |
| moka-rs/moka | 1 | a616ec19e | 60 | 60 | 0 | 0 | 0 |
| mozilla/cbindgen | 1 | b826cb891 | 189 | 189 | 0 | 0 | 0 |
| mrhooray/crc-rs | 1 | 2c8fd9615 | 10 | 10 | 0 | 0 | 0 |
| msxdos/ntapi | 1 | 3f8ac79fd | 37 | 37 | 0 | 0 | 0 |
| mullvad/system-configuration-rs | 2 | 53a45d9ae, fd43df6f5 | 15 | 15 | 0 | 0 | 0 |
| myrrlyn/tap | 1 | f5315f0f5 | 4 | 4 | 0 | 0 | 0 |
| myrrlyn/wyz | 1 | 112ad644d | 5 | 5 | 0 | 0 | 0 |
| mystor/synstructure | 1 | 30cfafe36 | 2 | 2 | 0 | 0 | 0 |
| nagisa/rust_libloading | 1 | 617bf5f2f | 18 | 18 | 0 | 0 | 0 |
| near/borsh-rs | 2 | ebb66bd6b | 133 | 133 | 0 | 0 | 0 |
| nical/android_system_properties | 1 | 1b32e5e5e | 2 | 2 | 0 | 0 | 0 |
| nix-rust/nix | 1 | a823fa9a8 | 117 | 117 | 0 | 0 | 0 |
| notify-rs/notify | 2 | 136a7478c, 23bbae850 | 25 | 25 | 0 | 0 | 0 |
| nox/serde_urlencoded | 1 | d8bc15d16 | 9 | 9 | 0 | 0 | 0 |
| nugine/outref | 1 | cbbce9e39 | 1 | 1 | 0 | 0 | 0 |
| nugine/simd | 3 | d74c030d9 | 41 | 41 | 0 | 0 | 0 |
| nukesor/comfy-table | 1 | b947cb6bf | 50 | 50 | 0 | 0 | 0 |
| nullus157/async-compression | 3 | 72f6cd097, f2559fdce | 135 | 135 | 0 | 0 | 0 |
| nullus157/bs58-rs | 1 | 7d3c9282d | 11 | 11 | 0 | 0 | 0 |
| nushell/nu-ansi-term | 1 | a23b71dae | 19 | 19 | 0 | 0 | 0 |
| nvzqz/static-assertions-rs | 1 | 18bc65a09 | 10 | 10 | 0 | 0 | 0 |
| oconnor663/os_pipe.rs | 1 | 85efd3f82 | 6 | 6 | 0 | 0 | 0 |
| octplane/fsevent-rust | 1 | e8e06a988 | 2 | 2 | 0 | 0 | 0 |
| ogeon/palette | 2 | 0a516fed5 | 147 | 147 | 0 | 0 | 0 |
| ogham/rust-ansi-term | 1 | ff7eba98d | 12 | 12 | 0 | 0 | 0 |
| ogham/rust-number-prefix | 1 | eb6ebd215 | 3 | 3 | 0 | 0 | 0 |
| oli-obk/cargo_metadata | 1 | c08e66cdf | 8 | 8 | 0 | 0 | 0 |
| oliver-giersch/tagptr | 1 | a7e04904e | 6 | 6 | 0 | 0 | 0 |
| open-telemetry/opentelemetry-rust | 6 | 372ebbc74 | 175 | 175 | 0 | 0 | 0 |
| orlp/foldhash | 1 | 8f878c636 | 5 | 5 | 0 | 0 | 0 |
| orlp/slotmap | 1 | 2d56154b9 | 10 | 10 | 0 | 0 | 0 |
| owo-colors/owo-colors | 1 | 9e1219d32 | 14 | 14 | 0 | 0 | 0 |
| oyvindln/adler2 | 1 | 89a031a0f | 3 | 3 | 0 | 0 | 0 |
| pacman82/atoi-rs | 1 | 2ac56c4dc | 26 | 26 | 0 | 0 | 0 |
| paholg/typenum | 1 | 0db9a0f73 | 15 | 15 | 0 | 0 | 0 |
| palfrey/serial_test | 2 | 383c8946c | 10 | 10 | 0 | 0 | 0 |
| paritytech/nohash-hasher | 1 | 99b021664 | 1 | 1 | 0 | 0 | 0 |
| parkmycar/compact_str | 1 | 9696af7f7 | 37 | 37 | 0 | 0 | 0 |
| paupino/rust-decimal | 1 | 8592462ca | 39 | 39 | 0 | 0 | 0 |
| pdf-rs/fax | 1 | 8f26f4f63 | 14 | 14 | 0 | 0 | 0 |
| pest-parser/pest | 4 | 03e6e1431 | 60 | 59 | 0 | 0 | 1 |
| peternator7/strum | 2 | 737677112 | 26 | 26 | 0 | 0 | 0 |
| petgraph/fixedbitset | 1 | c2aa9b71f | 10 | 10 | 0 | 0 | 0 |
| petgraph/petgraph | 1 | 162903562 | 119 | 119 | 0 | 0 | 0 |
| pfernie/cookie_store | 1 | f29b1cf2c | 10 | 10 | 0 | 0 | 0 |
| phil-opp/rust-bit-field | 1 | 951d75470 | 3 | 3 | 0 | 0 | 0 |
| plotters-rs/plotters | 3 | cb7791f68 | 116 | 116 | 0 | 0 | 0 |
| polyfill-rs/is_terminal_polyfill | 1 | 9ed4c24ea | 1 | 1 | 0 | 0 | 0 |
| polyfill-rs/once_cell_polyfill | 1 | a97fc91d3 | 2 | 2 | 0 | 0 | 0 |
| proptest-rs/proptest | 1 | 70cf37d46 | 101 | 101 | 0 | 0 | 0 |
| pseitz/lz4_flex | 1 | bce9eb0b5 | 13 | 13 | 0 | 0 | 0 |
| psychon/x11rb | 2 | 6dedac477 | 132 | 132 | 0 | 0 | 0 |
| purpleprotocol/mimalloc_rust | 2 | abcd2be61 | 5 | 5 | 0 | 0 | 0 |
| pyfisch/httpdate | 1 | 6b44e51cc | 3 | 3 | 0 | 0 | 0 |
| pyo3/pyo3 | 5 | f16853867 | 341 | 341 | 0 | 0 | 0 |
| qnighy/yasna.rs | 1 | 3c7f2ba61 | 13 | 13 | 0 | 0 | 0 |
| quinn-rs/quinn | 3 | 1863a9a19, 8192ed399, eaec0db4b | 86 | 86 | 0 | 0 | 0 |
| qwandor/anes-rs | 1 | 1181f03a9 | 28 | 28 | 0 | 0 | 0 |
| r-efi/r-efi | 1 | c0371abfe | 68 | 68 | 0 | 0 | 0 |
| ralith/lru-slab | 1 | - | 1 | 1 | 0 | 0 | 0 |
| randomites/plain | 1 | - | 5 | 5 | 0 | 0 | 0 |
| raphlinus/pulldown-cmark | 1 | 014b61d38 | 43 | 43 | 0 | 0 | 0 |
| rapidfuzz/strsim-rs | 1 | 76c5a900e | 3 | 3 | 0 | 0 | 0 |
| ratatui/instability | 1 | 207928494 | 4 | 4 | 0 | 0 | 0 |
| rayon-rs/either | 1 | 1e4326df5 | 5 | 5 | 0 | 0 | 0 |
| rayon-rs/rayon | 2 | 7af20d769, c9ced185a | 150 | 150 | 0 | 0 | 0 |
| razrfalcon/memmap2-rs | 1 | 4692b056b | 7 | 7 | 0 | 0 | 0 |
| razrfalcon/pico-args | 1 | 56e8872fa | 4 | 4 | 0 | 0 | 0 |
| razrfalcon/roxmltree | 1 | 0aa28fcc1 | 10 | 10 | 0 | 0 | 0 |
| razrfalcon/strict-num | 1 | df06d144a | 2 | 2 | 0 | 0 | 0 |
| razrfalcon/xmlparser | 1 | 28ce4a6b5 | 16 | 16 | 0 | 0 | 0 |
| redis-rs/redis-rs | 1 | 2c10a590c | 125 | 125 | 0 | 0 | 0 |
| reem/rust-ordered-float | 1 | d0ff7fb10 | 4 | 4 | 0 | 0 | 0 |
| reem/rust-void | 1 | - | 1 | 1 | 0 | 0 | 0 |
| remram44/adler32-rs | 1 | 2ff95ca1d | 2 | 2 | 0 | 0 | 0 |
| retep998/winapi-rs | 3 | 796a8e6c2 | 409 | 409 | 0 | 0 | 0 |
| rkyv/bytecheck | 2 | cb5cc5a70 | 6 | 6 | 0 | 0 | 0 |
| rkyv/ptr_meta | 2 | 403bd1dab | 4 | 4 | 0 | 0 | 0 |
| rkyv/rkyv | 2 | 8db673416 | 160 | 160 | 0 | 0 | 0 |
| robertbastian/core_maths | 1 | d8ea96aca | 1 | 1 | 0 | 0 | 0 |
| rodrimati1992/const_format_crates | 2 | 870221d71 | 75 | 75 | 0 | 0 | 0 |
| ron-rs/ron | 1 | bf9c1a77f | 105 | 105 | 0 | 0 | 0 |
| roughsketch/imagesize | 1 | 7dba0c7ae | 30 | 30 | 0 | 0 | 0 |
| rumovz/android-tzdata | 1 | 230368ebd | 2 | 2 | 0 | 0 | 0 |
| rusqlite/rusqlite | 2 | 2bf39cdd9 | 73 | 73 | 0 | 0 | 0 |
| rust-bakery/nom | 1 | 2cec1b3e4 | 44 | 44 | 0 | 0 | 0 |
| rust-bitcoin/rust-secp256k1 | 1 | 8820a6e31 | 23 | 23 | 0 | 0 | 0 |
| rust-cli/anstyle | 6 | 88429fc33 | 37 | 37 | 0 | 0 | 0 |
| rust-cli/config-rs | 1 | f14a04423 | 33 | 33 | 0 | 0 | 0 |
| rust-cli/env_logger | 2 | 81832d4ce, c165f645f | 22 | 22 | 0 | 0 | 0 |
| rust-cli/termtree | 1 | 0124efcd0 | 4 | 4 | 0 | 0 | 0 |
| rust-embedded-community/hash32 | 1 | 7272d503e | 6 | 6 | 0 | 0 | 0 |
| rust-embedded/critical-section | 1 | ed0f84c5c | 3 | 3 | 0 | 0 | 0 |
| rust-embedded/embedded-hal | 1 | 21e547acd | 7 | 7 | 0 | 0 | 0 |
| rust-embedded/heapless | 1 | e1b4a3f3c | 35 | 35 | 0 | 0 | 0 |
| rust-fuzz/arbitrary | 2 | 9807b5991 | 58 | 58 | 0 | 0 | 0 |
| rust-itertools/itertools | 1 | a5d38be01 | 77 | 77 | 0 | 0 | 0 |
| rust-kqueue/rust-kqueue | 1 | 07a7ca818 | 17 | 17 | 0 | 0 | 0 |
| rust-kqueue/rust-kqueue-sys | 1 | 64ff895bb | 7 | 7 | 0 | 0 | 0 |
| rust-lang-nursery/lazy-static.rs | 1 | 4c1b9a170 | 10 | 10 | 0 | 0 | 0 |
| rust-lang-nursery/rand | 1 | 5cd7df496 | 9 | 9 | 0 | 0 | 0 |
| rust-lang/annotate-snippets-rs | 1 | 56b9d04fd | 23 | 23 | 0 | 0 | 0 |
| rust-lang/ar_archive_writer | 1 | 684db2e33 | 14 | 14 | 0 | 0 | 0 |
| rust-lang/backtrace-rs | 1 | 38d40cfc8 | 48 | 48 | 0 | 0 | 0 |
| rust-lang/cargo | 2 | 4f15cc888, f2d3ce0bd | 8 | 8 | 0 | 0 | 0 |
| rust-lang/cc-rs | 2 | 5935be106, 9eb04d23f | 34 | 34 | 0 | 0 | 0 |
| rust-lang/cfg-if | 1 | 8b0a2b0fc | 2 | 2 | 0 | 0 | 0 |
| rust-lang/cmake-rs | 1 | 631906971 | 1 | 1 | 0 | 0 | 0 |
| rust-lang/compiler-builtins | 1 | dfd2203a4 | 148 | 148 | 0 | 0 | 0 |
| rust-lang/flate2-rs | 1 | cd0652916 | 53 | 53 | 0 | 0 | 0 |
| rust-lang/futures-rs | 6 | 705e6b5c0 | 214 | 214 | 0 | 0 | 0 |
| rust-lang/getopts | 1 | 40846923f | 3 | 3 | 0 | 0 | 0 |
| rust-lang/git2-rs | 2 | 01e6cc650 | 102 | 102 | 0 | 0 | 0 |
| rust-lang/glob | 1 | cfa2a58f2 | 2 | 2 | 0 | 0 | 0 |
| rust-lang/hashbrown | 1 | 838464314 | 39 | 39 | 0 | 0 | 0 |
| rust-lang/jobserver-rs | 1 | 3a2a60aec | 11 | 11 | 0 | 0 | 0 |
| rust-lang/libc | 1 | 898887761 | 469 | 469 | 0 | 0 | 0 |
| rust-lang/libz-sys | 1 | c44b4cb2b | 4 | 4 | 0 | 0 | 0 |
| rust-lang/log | 1 | a46450ba7 | 12 | 12 | 0 | 0 | 0 |
| rust-lang/pin-utils | 1 | 1c8fe452e | 5 | 5 | 0 | 0 | 0 |
| rust-lang/pkg-config-rs | 1 | a8852cc14 | 2 | 2 | 0 | 0 | 0 |
| rust-lang/regex | 4 | 0c07fae44, 4226f214c | 169 | 169 | 0 | 0 | 0 |
| rust-lang/rust-analyzer | 1 | 81a8e1f68 | 6 | 6 | 0 | 0 | 0 |
| rust-lang/rust-bindgen | 1 | 73c69d681 | 56 | 56 | 0 | 0 | 0 |
| rust-lang/rustc-demangle | 1 | 1fd8a3e2a | 3 | 3 | 0 | 0 | 0 |
| rust-lang/rustc-hash | 1 | 10a4c073f | 3 | 3 | 0 | 0 | 0 |
| rust-lang/socket2 | 1 | 4104b6ab4 | 6 | 6 | 0 | 0 | 0 |
| rust-lang/stacker | 2 | cdf19cf36 | 22 | 22 | 0 | 0 | 0 |
| rust-mobile/ndk | 1 | 49bbbba16 | 5 | 5 | 0 | 0 | 0 |
| rust-native-tls/rust-native-tls | 1 | 3cf1877ee | 6 | 6 | 0 | 0 | 0 |
| rust-ndarray/ndarray | 1 | 2cf23d6ab | 95 | 95 | 0 | 0 | 0 |
| rust-num/num | 1 | 1fec8524c | 1 | 1 | 0 | 0 | 0 |
| rust-num/num-bigint | 1 | 33c59ba44 | 46 | 46 | 0 | 0 | 0 |
| rust-num/num-complex | 1 | 91fdc0635 | 5 | 5 | 0 | 0 | 0 |
| rust-num/num-derive | 1 | 2f73ee842 | 14 | 14 | 0 | 0 | 0 |
| rust-num/num-integer | 1 | 765fd9b3e | 8 | 8 | 0 | 0 | 0 |
| rust-num/num-iter | 1 | 6bfec7678 | 1 | 1 | 0 | 0 | 0 |
| rust-num/num-rational | 1 | 4d55ad22a | 2 | 2 | 0 | 0 | 0 |
| rust-num/num-traits | 1 | 7ec3d41d3 | 21 | 21 | 0 | 0 | 0 |
| rust-onig/rust-onig | 1 | 3572dd210 | 4 | 4 | 0 | 0 | 0 |
| rust-openssl/rust-openssl | 3 | bf869697a, f706c4971 | 134 | 134 | 0 | 0 | 0 |
| rust-phf/rust-phf | 5 | 1620d169a | 15 | 15 | 0 | 0 | 0 |
| rust-postgres/rust-postgres | 3 | 187fa1a7a, 33945f9f2, 62aea953a | 94 | 94 | 0 | 0 | 0 |
| rust-pretty-assertions/rust-pretty-assertions | 1 | f5c5b2425 | 5 | 5 | 0 | 0 | 0 |
| rust-random/getrandom | 1 | c825e843b | 39 | 39 | 0 | 0 | 0 |
| rust-random/rand | 1 | 8833a502d | 29 | 29 | 0 | 0 | 0 |
| rust-random/rand_distr | 1 | 61d08aa93 | 35 | 35 | 0 | 0 | 0 |
| rust-random/rngs | 5 | 1172d82ad, 7defa16e4, aeaa3f312 and 1 more | 34 | 34 | 0 | 0 | 0 |
| rust-threadpool/rust-threadpool | 1 | f27711f02 | 1 | 1 | 0 | 0 | 0 |
| rust-windowing/android-ndk-rs | 1 | 10f2ba388 | 1 | 1 | 0 | 0 | 0 |
| rust-windowing/keyboard-types | 1 | 24446d6fe | 11 | 11 | 0 | 0 | 0 |
| rust-windowing/raw-window-handle | 1 | 5fda8e842 | 11 | 11 | 0 | 0 | 0 |
| rust-windowing/winit | 1 | 587ade844 | 2 | 2 | 0 | 0 | 0 |
| rustcrypto/aeads | 2 | 2eff6ccb1, e37a978cc | 8 | 8 | 0 | 0 | 0 |
| rustcrypto/block-ciphers | 1 | 9a84f2f8b | 30 | 30 | 0 | 0 | 0 |
| rustcrypto/block-modes | 2 | 2fce5053a | 19 | 19 | 0 | 0 | 0 |
| rustcrypto/crypto-bigint | 1 | 4be8c5cef | 214 | 214 | 0 | 0 | 0 |
| rustcrypto/elliptic-curves | 4 | 24b65d148, 27e62fdf9, 777946481 and 1 more | 58 | 58 | 0 | 0 | 0 |
| rustcrypto/formats | 6 | 3c35e972c, 8526cc619, 9adf88fe3 and 3 more | 126 | 126 | 0 | 0 | 0 |
| rustcrypto/hashes | 6 | 0bdea4f91, 2f00175af, 9efc7ca34 and 2 more | 67 | 67 | 0 | 0 | 0 |
| rustcrypto/hybrid-array | 1 | 88165faad | 10 | 10 | 0 | 0 | 0 |
| rustcrypto/kdfs | 1 | bfb3b209a | 7 | 7 | 0 | 0 | 0 |
| rustcrypto/macs | 1 | 0236c8eb5 | 6 | 6 | 0 | 0 | 0 |
| rustcrypto/password-hashes | 3 | a795bf6f2, b1e0ad6fe, eba941151 | 30 | 30 | 0 | 0 | 0 |
| rustcrypto/rsa | 1 | 48270237f | 49 | 49 | 0 | 0 | 0 |
| rustcrypto/signatures | 3 | 13c89f859, 36a36a27b, f2b087c0f | 16 | 16 | 0 | 0 | 0 |
| rustcrypto/sponges | 1 | faa8fe35f | 12 | 12 | 0 | 0 | 0 |
| rustcrypto/stream-ciphers | 2 | 6b236b758, b516422eb | 22 | 22 | 0 | 0 | 0 |
| rustcrypto/traits | 6 | 2fb9ed892, 3d2d90045, 7ead3d678 and 3 more | 48 | 48 | 0 | 0 | 0 |
| rustcrypto/universal-hashes | 3 | 2ec214089, 4f5691919, b69f449b1 | 27 | 27 | 0 | 0 | 0 |
| rustcrypto/utils | 6 | 12dd7b667, 1ea42bb68, 2fc6c859c and 3 more | 48 | 48 | 0 | 0 | 0 |
| rusticata/asn1-rs | 3 | 84c7ac4cc, bad265dea | 94 | 94 | 0 | 0 | 0 |
| rusticata/der-parser | 1 | 79ec2d0cf | 30 | 30 | 0 | 0 | 0 |
| rusticata/oid-registry | 1 | 33b20513b | 4 | 4 | 0 | 0 | 0 |
| rusticata/rusticata-macros | 1 | 635b7c9aa | 5 | 5 | 0 | 0 | 0 |
| rusticata/x509-parser | 1 | 33b15d2db | 40 | 40 | 0 | 0 | 0 |
| rusticstuff/simdutf8 | 1 | 87ee8d9d2 | 15 | 15 | 0 | 0 | 0 |
| rustls/hyper-rustls | 1 | 4f08d9279 | 5 | 5 | 0 | 0 | 0 |
| rustls/openssl-probe | 1 | f5964f9e8 | 2 | 2 | 0 | 0 | 0 |
| rustls/pemfile | 1 | 0f37efe74 | 5 | 5 | 0 | 0 | 0 |
| rustls/pki-types | 1 | 26de75cf1 | 5 | 5 | 0 | 0 | 0 |
| rustls/rcgen | 1 | 40602321e | 14 | 14 | 0 | 0 | 0 |
| rustls/rustls | 1 | b2228364e | 110 | 110 | 0 | 0 | 0 |
| rustls/rustls-native-certs | 1 | 4bcc4bb91 | 4 | 4 | 0 | 0 | 0 |
| rustls/rustls-platform-verifier | 2 | 252e25161 | 13 | 13 | 0 | 0 | 0 |
| rustls/sct.rs | 1 | 1f5c7f296 | 4 | 4 | 0 | 0 | 0 |
| rustls/tokio-rustls | 1 | 8aebb7c95 | 6 | 6 | 0 | 0 | 0 |
| rustls/webpki | 1 | 7d4f8d83c | 20 | 20 | 0 | 0 | 0 |
| rustls/webpki-roots | 2 | b5d2438fc | 6 | 6 | 0 | 0 | 0 |
| rustwasm/gloo | 1 | 74e5ff6cb | 5 | 5 | 0 | 0 | 0 |
| rutrum/convert-case | 1 | 637e1aec1 | 8 | 8 | 0 | 0 | 0 |
| rwf2/multer | 1 | 09cc7300c | 16 | 16 | 0 | 0 | 0 |
| sagebind/castaway | 1 | c6cb7e308 | 4 | 4 | 0 | 0 | 0 |
| sarah-ek/aligned-vec | 1 | 6af6c18c8 | 2 | 2 | 0 | 0 | 0 |
| sarah-ek/equator | 2 | 51ded912a | 3 | 3 | 0 | 0 | 0 |
| seancroach/simd_cesu8 | 1 | 5ada2bf19 | 10 | 10 | 0 | 0 | 0 |
| seanmonstar/httparse | 1 | 9f29e79f9 | 12 | 12 | 0 | 0 | 0 |
| seanmonstar/num_cpus | 1 | 342af76b4 | 3 | 3 | 0 | 0 | 0 |
| seanmonstar/reqwest | 1 | de5537343 | 40 | 40 | 0 | 0 | 0 |
| seanmonstar/try-lock | 1 | fd160ecd9 | 1 | 1 | 0 | 0 | 0 |
| seanmonstar/unicase | 1 | 1e739ff80 | 4 | 4 | 0 | 0 | 0 |
| seanmonstar/want | 1 | 322291ce5 | 2 | 2 | 0 | 0 | 0 |
| sebcrozet/instant | 1 | 7bd13f51f | 4 | 4 | 0 | 0 | 0 |
| serde-rs/bytes | 1 | 34f3c7d44 | 9 | 9 | 0 | 0 | 0 |
| serde-rs/json | 1 | fb0e0849a | 71 | 71 | 0 | 0 | 0 |
| serde-rs/serde | 4 | 0233d4172, 747814f7d | 84 | 84 | 0 | 0 | 0 |
| sergiobenitez/cookie-rs | 1 | 583059dea | 14 | 13 | 0 | 1 | 0 |
| sergiobenitez/proc-macro2-diagnostics | 1 | b2c0efe3b | 14 | 14 | 0 | 0 | 0 |
| sergiobenitez/version_check | 1 | d77ef9f27 | 4 | 4 | 0 | 0 | 0 |
| sergiobenitez/yansi | 1 | 3e35184fc | 13 | 13 | 0 | 0 | 0 |
| servo/core-foundation-rs | 4 | 14d8c7fb8, 548b65cd3, 652bab0a6 and 1 more | 82 | 82 | 0 | 0 | 0 |
| servo/euclid | 1 | 60f2bd96d | 22 | 22 | 0 | 0 | 0 |
| servo/html5ever | 4 | a193ea7f2, d64dfd4c2, d7232d746 | 42 | 42 | 0 | 0 | 0 |
| servo/rust-cssparser | 2 | d128a90e1 | 14 | 14 | 0 | 0 | 0 |
| servo/rust-fnv | 1 | 4b4784ebf | 1 | 1 | 0 | 0 | 0 |
| servo/rust-url | 5 | 91377f48b, ad1c66cbf | 27 | 27 | 0 | 0 | 0 |
| servo/string-cache | 2 | 0f6acf1c3, 5f845e2cd | 8 | 8 | 0 | 0 | 0 |
| servo/stylo | 2 | f8f9c1769 | 17 | 17 | 0 | 0 | 0 |
| servo/unicode-bidi | 1 | 580b9c6c6 | 11 | 11 | 0 | 0 | 0 |
| sfackler/fallible-streaming-iterator | 1 | - | 1 | 1 | 0 | 0 | 0 |
| sfackler/foreign-types | 3 | 2d5077646, bdce800c2, c5a90ed3f | 6 | 6 | 0 | 0 | 0 |
| sfackler/rust-fallible-iterator | 1 | 11cfa0558 | 2 | 2 | 0 | 0 | 0 |
| sfackler/rust-stringprep | 1 | 97e258893 | 6 | 6 | 0 | 0 | 0 |
| sfackler/streaming-iterator | 1 | 69069dc9e | 3 | 3 | 0 | 0 | 0 |
| sfackler/tokio-io-timeout | 1 | c2406c689 | 1 | 1 | 0 | 0 | 0 |
| sgodwincs/dlv-list-rs | 1 | 422548ddd | 2 | 2 | 0 | 0 | 0 |
| sgodwincs/ordered-multimap-rs | 1 | 22e999f74 | 3 | 3 | 0 | 0 | 0 |
| shepmaster/snafu | 2 | d6b22be7e | 81 | 81 | 0 | 0 | 0 |
| shepmaster/twox-hash | 1 | 0222275b9 | 13 | 13 | 0 | 0 | 0 |
| simonsapin/rust-std-candidates | 1 | e66ab5acd | 3 | 3 | 0 | 0 | 0 |
| simonsapin/rust-utf8 | 1 | 9b4165786 | 5 | 5 | 0 | 0 | 0 |
| slint-ui/document-features | 1 | 721e70801 | 2 | 2 | 0 | 0 | 0 |
| smallvec/smallvec | 1 | e159bb336 | 4 | 4 | 0 | 0 | 0 |
| smithay/calloop | 1 | c0d9940eb | 24 | 24 | 0 | 0 | 0 |
| smithay/calloop-wayland-source | 1 | d08323448 | 2 | 2 | 0 | 0 | 0 |
| smithay/wayland-rs | 6 | 05196740d, 661cf141f, 72f7fe0d9 and 1 more | 69 | 69 | 0 | 0 | 0 |
| smithy-lang/smithy-rs | 6 | 2637d645c | 170 | 170 | 0 | 0 | 0 |
| smol-rs/async-broadcast | 1 | f7a99132b | 3 | 3 | 0 | 0 | 0 |
| smol-rs/async-channel | 1 | 35a63c456 | 3 | 3 | 0 | 0 | 0 |
| smol-rs/async-executor | 1 | a75cad623 | 11 | 11 | 0 | 0 | 0 |
| smol-rs/async-io | 1 | df4a2bae3 | 23 | 23 | 0 | 0 | 0 |
| smol-rs/async-lock | 1 | 1bcc46a9a | 14 | 14 | 0 | 0 | 0 |
| smol-rs/async-process | 1 | 368fde707 | 9 | 9 | 0 | 0 | 0 |
| smol-rs/async-signal | 1 | 3998bce6e | 7 | 7 | 0 | 0 | 0 |
| smol-rs/async-task | 1 | 30e54256c | 24 | 24 | 0 | 0 | 0 |
| smol-rs/atomic-waker | 1 | 9969a29cc | 3 | 3 | 0 | 0 | 0 |
| smol-rs/blocking | 1 | e29a5e697 | 3 | 3 | 0 | 0 | 0 |
| smol-rs/concurrent-queue | 1 | e874f701f | 10 | 10 | 0 | 0 | 0 |
| smol-rs/event-listener | 1 | 77004ac77 | 7 | 7 | 0 | 0 | 0 |
| smol-rs/event-listener-strategy | 1 | f533c437e | 2 | 2 | 0 | 0 | 0 |
| smol-rs/fastrand | 1 | 7a1cc2c69 | 5 | 5 | 0 | 0 | 0 |
| smol-rs/futures-lite | 1 | 7b30f6cec | 5 | 5 | 0 | 0 | 0 |
| smol-rs/parking | 1 | 0ece32dbf | 3 | 3 | 0 | 0 | 0 |
| smol-rs/piper | 1 | 85da45edc | 3 | 3 | 0 | 0 | 0 |
| smol-rs/polling | 1 | 408d9711a | 24 | 24 | 0 | 0 | 0 |
| smol-rs/waker-fn | 1 | 0eabfc92c | 1 | 1 | 0 | 0 | 0 |
| snapview/tokio-tungstenite | 1 | 4994a0780 | 14 | 14 | 0 | 0 | 0 |
| snapview/tungstenite-rs | 1 | 7f4aeaf09 | 31 | 31 | 0 | 0 | 0 |
| soc/option-ext | 1 | 272f22fc9 | 2 | 2 | 0 | 0 | 0 |
| softprops/atty | 1 | 7b5df1788 | 2 | 2 | 0 | 0 | 0 |
| soveu/tinyvec_macros | 1 | 860c23a09 | 1 | 1 | 0 | 0 | 0 |
| srijs/rust-crc32fast | 1 | 1cc840080 | 10 | 10 | 0 | 0 | 0 |
| stainless-steel/md5 | 1 | e1ad96d3b | 2 | 2 | 0 | 0 | 0 |
| stebalien/tempfile | 1 | 5c8fa12eb | 19 | 19 | 0 | 0 | 0 |
| stebalien/term | 1 | a919f20e3 | 8 | 8 | 0 | 0 | 0 |
| stebalien/xattr | 1 | c0d3de0d4 | 8 | 8 | 0 | 0 | 0 |
| steffengy/schannel-rs | 1 | 5b11081e6 | 17 | 17 | 0 | 0 | 0 |
| steveklabnik/semver-parser | 1 | - | 9 | 8 | 0 | 0 | 1 |
| storyyeller/stable_deref_trait | 1 | 30002b422 | 1 | 1 | 0 | 0 | 0 |
| stranger6667/jsonschema | 2 | fbaca1d84 | 172 | 172 | 0 | 0 | 0 |
| strawlab/iana-time-zone | 2 | 372696818, 668ef37a8 | 22 | 22 | 0 | 0 | 0 |
| sunfishcode/io-lifetimes | 1 | de96a8800 | 7 | 7 | 0 | 0 | 0 |
| sunfishcode/is-terminal | 1 | 6ce920a45 | 1 | 1 | 0 | 0 | 0 |
| sunfishcode/linux-raw-sys | 1 | 0e2918cf3 | 462 | 462 | 0 | 0 | 0 |
| sunng87/handlebars-rust | 1 | ddcc3324c | 56 | 56 | 0 | 0 | 0 |
| sval-rs/value-bag | 1 | f089141ec | 22 | 22 | 0 | 0 | 0 |
| swgillespie/unicode-categories | 1 | - | 2 | 2 | 0 | 0 | 0 |
| swsnr/gethostname.rs | 1 | 7cffc3397 | 1 | 1 | 0 | 0 | 0 |
| tafia/quick-xml | 1 | c454ec19d | 36 | 36 | 0 | 0 | 0 |
| taiki-e/pin-project | 2 | f49edb959 | 156 | 156 | 0 | 0 | 0 |
| taiki-e/pin-project-lite | 1 | 84b4841c3 | 64 | 64 | 0 | 0 | 0 |
| taiki-e/portable-atomic | 1 | e45955282 | 54 | 54 | 0 | 0 | 0 |
| taiki-e/portable-atomic-util | 1 | 6fb276aea | 6 | 6 | 0 | 0 | 0 |
| tailhook/quick-error | 1 | 25ab982bb | 2 | 2 | 0 | 0 | 0 |
| teddriggs/darling | 3 | 6b68cbe74 | 156 | 156 | 0 | 0 | 0 |
| teddriggs/ident_case | 1 | bf0d863e3 | 1 | 1 | 0 | 0 | 0 |
| thomcc/core_detect | 1 | a0f957776 | 7 | 7 | 0 | 0 | 0 |
| tikv/jemallocator | 2 | 5340eba0e | 22 | 22 | 0 | 0 | 0 |
| tikv/rust-prometheus | 1 | e07efb4f3 | 39 | 39 | 0 | 0 | 0 |
| time-rs/time | 3 | 5d8737c39, 857d9c404, d1c55a454 | 189 | 189 | 0 | 0 | 0 |
| timvisee/version-compare | 1 | a36de80b2 | 9 | 9 | 0 | 0 | 0 |
| tkaitchuck/ahash | 1 | 36f6c8a5d | 15 | 15 | 0 | 0 | 0 |
| tkaitchuck/constrandom | 2 | b6876593f | 4 | 4 | 0 | 0 | 0 |
| tmiasko/shell-words | 1 | 8d2868b0e | 1 | 1 | 0 | 0 | 0 |
| tokio-rs/async-stream | 2 | b0b2f22df | 16 | 16 | 0 | 0 | 0 |
| tokio-rs/axum | 3 | c59208c86, e710a97a5 | 201 | 201 | 0 | 0 | 0 |
| tokio-rs/bytes | 1 | 67edc2b99 | 32 | 32 | 0 | 0 | 0 |
| tokio-rs/mio | 1 | b6b716778 | 64 | 64 | 0 | 0 | 0 |
| tokio-rs/prost | 4 | 894f4a7f9 | 50 | 50 | 0 | 0 | 0 |
| tokio-rs/slab | 1 | a1e434607 | 5 | 5 | 0 | 0 | 0 |
| tokio-rs/tls | 1 | 775b6d69f | 6 | 6 | 0 | 0 | 0 |
| tokio-rs/tokio | 5 | 4308c74a6, 5ec9e6b8d, 5fb19a83d and 2 more | 755 | 755 | 0 | 0 | 0 |
| tokio-rs/tracing | 6 | 0f4fd7c8b, 10f1f242e, 4161d8137 and 3 more | 166 | 166 | 0 | 0 | 0 |
| tokio-rs/tracing-opentelemetry | 1 | 8c1a02d68 | 17 | 17 | 0 | 0 | 0 |
| tokio-rs/valuable | 1 | 9efc29b6e | 18 | 18 | 0 | 0 | 0 |
| toml-rs/toml | 6 | 23bd8f129, 4e78d0dd5, 563cb1a5d and 1 more | 105 | 105 | 0 | 0 | 0 |
| tomprogrammer/rust-ascii | 1 | 8605175df | 10 | 10 | 0 | 0 | 0 |
| tormol/encode_unicode | 1 | b764bc1ce | 15 | 15 | 0 | 0 | 0 |
| tower-rs/tower | 3 | 4b0a6b0e6, 646804d77, fec9e559e | 126 | 126 | 0 | 0 | 0 |
| tower-rs/tower-http | 1 | c9414514a | 115 | 115 | 0 | 0 | 0 |
| trifectatechfoundation/bzip2-rs | 1 | eebf6e470 | 5 | 5 | 0 | 0 | 0 |
| trifectatechfoundation/zlib-rs | 1 | ead6f425b | 45 | 45 | 0 | 0 | 0 |
| udoprog/relative-path | 1 | 8695acdec | 6 | 6 | 0 | 0 | 0 |
| unicode-org/icu4x | 6 | 031d9e89f, a59ab860d | 133 | 133 | 0 | 0 | 0 |
| unicode-rs/unicode-normalization | 1 | 16c9597b7 | 13 | 13 | 0 | 0 | 0 |
| unicode-rs/unicode-properties | 1 | b55948060 | 4 | 4 | 0 | 0 | 0 |
| unicode-rs/unicode-script | 1 | e4a3c2e7a | 2 | 2 | 0 | 0 | 0 |
| unicode-rs/unicode-segmentation | 1 | 35ee5c10a | 11 | 11 | 0 | 0 | 0 |
| unicode-rs/unicode-width | 1 | f8c8b20d0 | 12 | 12 | 0 | 0 | 0 |
| unicode-rs/unicode-xid | 1 | 5d50587f1 | 5 | 5 | 0 | 0 | 0 |
| upsuper/dtoa-short | 1 | 5aef6b453 | 1 | 1 | 0 | 0 | 0 |
| utkarshkukreti/diff.rs | 1 | 0d0e68b2d | 4 | 4 | 0 | 0 | 0 |
| uuid-rs/uuid | 1 | 266c044a9 | 23 | 23 | 0 | 0 | 0 |
| voidstarkat/half-rs | 1 | 8cc891f3e | 14 | 14 | 0 | 0 | 0 |
| voidstarkat/widestring-rs | 1 | 66dcd7c05 | 18 | 18 | 0 | 0 | 0 |
| vorner/arc-swap | 1 | c88f8bfad | 28 | 28 | 0 | 0 | 0 |
| vorner/bytes-utils | 1 | 119e5f90e | 4 | 4 | 0 | 0 | 0 |
| vorner/signal-hook | 3 | 0a1de6b93, 2413101f2, f618adf1d | 26 | 26 | 0 | 0 | 0 |
| voultapher/self_cell | 1 | 93cb06e43 | 2 | 2 | 0 | 0 | 0 |
| wasm-bindgen/wasm-bindgen | 6 | c93b8ae84 | 1771 | 1771 | 0 | 0 | 0 |
| webdesus/fs_extra | 1 | 175429607 | 7 | 7 | 0 | 0 | 0 |
| wezterm/wezterm | 1 | 4c619a44d | 3 | 3 | 0 | 0 | 0 |
| whatisinternet/inflector | 1 | a4a95eac7 | 25 | 25 | 0 | 0 | 0 |
| winnow-rs/winnow | 1 | 21b3ab253 | 100 | 100 | 0 | 0 | 0 |
| withoutboats/heck | 1 | 070693322 | 9 | 9 | 0 | 0 | 0 |
| wvwwvwwv/scalable-concurrent-containers | 1 | d9438f9c3 | 27 | 27 | 0 | 0 | 0 |
| wvwwvwwv/scalable-delayed-dealloc | 1 | a0dd9fdbd | 26 | 26 | 0 | 0 | 0 |
| xacrimon/dashmap | 1 | 749ed1f96 | 21 | 21 | 0 | 0 | 0 |
| xampprocky/remove_dir_all | 1 | fdbc6ddf2 | 7 | 7 | 0 | 0 | 0 |
| xdg-rs/dirs | 2 | 1e1aae313, a3b404648 | 7 | 7 | 0 | 0 | 0 |
| xuanwo/backon | 1 | 4fb73944b | 16 | 16 | 0 | 0 | 0 |
| yaahc/displaydoc | 1 | 200164873 | 17 | 17 | 0 | 0 | 0 |
| yaahc/indenter | 1 | bc9fa3590 | 2 | 2 | 0 | 0 | 0 |
| yegor256/micromap | 1 | 72d6d2b26 | 38 | 38 | 0 | 0 | 0 |
| yescallop/borrow-or-share | 1 | fa67a43ce | 1 | 1 | 0 | 0 | 0 |
| yescallop/fluent-uri-rs | 1 | d9a6a2061 | 22 | 22 | 0 | 0 | 0 |
| yeslogic/unicode-general-category | 1 | cb2d8a62f | 4 | 4 | 0 | 0 | 0 |
| z-galaxy/ordered-stream | 1 | 0c1ec71f4 | 4 | 4 | 0 | 0 | 0 |
| z-galaxy/zbus | 6 | 0f4db6980, 40dadcf73, addc0c7e2 | 372 | 372 | 0 | 0 | 0 |
| zakarumych/allocator-api2 | 1 | 5b163e41f | 15 | 15 | 0 | 0 | 0 |
| zeenix/endi | 1 | 226224559 | 3 | 3 | 0 | 0 | 0 |
| zesterer/flume | 1 | 58e0c09b7 | 28 | 28 | 0 | 0 | 0 |
| zesterer/spin | 1 | 7c335e362 | 12 | 12 | 0 | 0 | 0 |
| zip-rs/zip2 | 1 | 2751e6df1 | 48 | 48 | 0 | 0 | 0 |
| zkat/miette | 2 | 907857058 | 45 | 45 | 0 | 0 | 0 |
| zkcrypto/ff | 1 | 8cf62cd9c | 4 | 4 | 0 | 0 | 0 |
| zkcrypto/group | 1 | f9a84a758 | 5 | 5 | 0 | 0 | 0 |
| zonyitoo/rust-ini | 1 | af83e00ed | 2 | 2 | 0 | 0 | 0 |
| zopfli-rs/zopfli | 1 | 62df3aebe | 17 | 17 | 0 | 0 | 0 |
| zowens/crc32c | 1 | 3098a6edd | 10 | 10 | 0 | 0 | 0 |

## Bugs in rustfmt

rasp compares the tokens and the comments of the file before and after. When something is missing, was added or no longer parses, it leaves the file as it was and names the place. Of the 80,802 files above it left 92 alone, 91 of them in the Rust source tree, most of them compiler tests. These are the kinds of damage:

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
| Comments behind imports are joined while the imports are sorted | `use b; // one` before `use a::{c}; // two` | `use b; // one // two` |

The unstable options add these: an escape in a long string is split by `format_strings`, comments in macro patterns are deleted by `format_macro_matchers`, `use b::f as f2` loses its new name with `imports_granularity = "One"`, two `use` lines with different `cfg` attributes become one, and `space_before_colon` writes `x :::path`.

With `hard_tabs = true`, rustfmt also turns the spaces that indent the later lines of a string into tabs when the string is inside a macro, which changes its value.

Other differences:

- For some files a second run of stable rustfmt changes its own output, for example `dom/canvas/imagedata.rs` in servo. rasp writes the text of the last run at once.
- `m!(& &x, ((1)))` becomes `m!(&&x, (1))` in rustfmt, which a macro can tell apart. rasp keeps the tokens of a macro call. None of the files above has such a call.
- `#[cfg_attr(test, macro_use)] mod macros;` keeps its place, because the modules below it can use its macros. rustfmt sorts it.
- `cargo fmt` keeps the Windows line endings of a tidy file and changes those of a file it has to write. So does rasp, except with `newline_style = "Unix"`, where it changes both.
- When `Cargo.toml` is broken or no workspace sets the edition it inherits, `cargo fmt` stops. rasp reports the file and formats the rest of the project.
- With `#![rustfmt::skip]` or `disable_all_formatting`, rustfmt still turns Windows line endings into Unix ones when it reads from standard input. rasp leaves the file untouched.
- `tests/ui/closures/deeply-nested_closures.rs` of the compiler nests closures so deep that rustfmt had not finished after 25 minutes. rasp reports `too complex to format` after 0.6 seconds.

## Modules that cargo fmt skips

`cargo fmt` starts at the crate roots of a package and does not open a module declared with `#[rustfmt::skip] mod x;`. When a file of a package mentions `rustfmt`, rasp follows the modules in the same way, with `#[path]`, `cfg_attr`, `cfg_if!`, inline modules and the targets of `Cargo.toml`, and leaves a file out when only skipped modules lead to it. It formats files that no module leads to, which `cargo fmt` does not. It does not see that another package skips a file or includes it with `#[path]`.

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

As in stable rustfmt, they are ignored, and rasp names them once per run. They apply when rustup would pick a nightly toolchain for the folder: `RUSTUP_TOOLCHAIN`, then upwards from the folder a `rustup override` or a `rust-toolchain.toml` or `rust-toolchain` file, then the default toolchain. rasp reads the settings file of rustup for that and does not start it. A linked toolchain counts as nightly when its name starts with `nightly`. With nightly, `format_generated_files` and `required_version` apply too. `ignore` is the exception: files that match it are left as they are on every toolchain.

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
