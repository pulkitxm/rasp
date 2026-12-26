# rasp-ruby-parser

A copy of [lib-ruby-parser](https://github.com/lib-ruby-parser/lib-ruby-parser) 4.0.6 by Ilya Bylich (MIT, see `LICENSE`), changed for rasp:

- the grammar knows the syntax of Ruby 2.0 to 4.0, and `ParserOptions::version` selects the version whose errors apply
- `ParserOptions::heredocs_like_ruby` ends a heredoc where Ruby does instead of where the parser gem does
- the C bindings, the debug output and the code that needs `unsafe` are removed

`src/parser/parse.rs` is generated from `src/parser/parse.y` and committed, so a build needs no generator. After a change to the grammar, run Bison 3.8 with the skeleton of [rust-bison-skeleton](https://crates.io/crates/rust-bison-skeleton) 0.41.0, changed by `src/parser/skeleton.patch` to recover from errors like the parser gem, and format the result:

```sh
patch rust-bison-skeleton-0.41.0/bison/lalr1-rust.m4 src/parser/skeleton.patch
bison -S rust-bison-skeleton-0.41.0/bison/main.m4 -o src/parser/parse.rs src/parser/parse.y
cargo fmt -p rasp-ruby-parser
```

The generated parser holds the parser skeleton of GNU Bison, and `skeleton.patch` holds lines of it. Both are distributed under the MIT license of this crate, as the special exception at the top of `parse.rs` allows for a work that is not itself a parser generator.
