# FI: rasp fmt far outside the projects used so far

Branch `fmt-far`, based on `train-ci-parts` at c1f7ce4 (pull request #982).

615 public projects that are in none of the lists of `eval`, taken from npm, PyPI, the Go proxy, RubyGems, pub.dev, the WordPress directory, CRAN, PGXN and Debian. They hold 23,044 files, 22,202 of them of a kind that `rasp fmt` formats. Java, Kotlin and Rust were left to the other sessions.

Every project was formatted with its own settings, with the defaults and with settings chosen at random. In addition 15 kinds of changes were made to every file by a program, and each of the 15 copies was formatted as well.

Every run did the following and reported each difference:

- `rasp fmt --check` and `rasp fmt -l` before the change, which must name the same files that `rasp fmt` then changes, and must write nothing
- `rasp fmt` three times: the second and the third run must change nothing, and `--check` must then pass
- some files of every project from the standard input, which must give the text of the file on disk
- the meaning before and after, read by the parser of another project

## Files per language

| Language         | Projects | Files | Changed by `rasp fmt` | Compared with                                              |
| ---------------- | -------: | ----: | --------------------: | ---------------------------------------------------------- |
| Python           |       75 |  1252 |                   772 | `ast` and `tokenize` of CPython                            |
| Notebook         |        3 |    34 |                    10 | cells as JSON, code with `ast`                             |
| JavaScript       |      268 |  2720 |                  1840 | TypeScript 5                                               |
| TypeScript       |      171 |  2374 |                  1686 | TypeScript 5                                               |
| CSS, SCSS, Less  |      130 |   858 |                   649 | esbuild, Sass, Less                                        |
| Vue              |        9 |   115 |                   111 | the Vue compiler                                           |
| Svelte           |       11 |   201 |                   200 | the Svelte compiler                                        |
| Astro            |       10 |   156 |                   152 | the Astro compiler and esbuild                             |
| HTML             |       82 |   466 |                   356 | parse5                                                     |
| Markdown         |      536 |  2807 |                  2137 | markdown-it and marked                                     |
| MDX              |        4 |    34 |                    21 | the MDX compiler                                           |
| JSON             |      395 |  1283 |                   765 | `JSON.parse`, a JSON5 parser and the digits of each number |
| YAML             |      240 |  1692 |                   882 | PyYAML and the `yaml` package, value and comments          |
| TOML             |       67 |   163 |                   103 | `tomllib`                                                  |
| GraphQL          |        8 |    79 |                    66 | graphql-js                                                 |
| Go               |      111 |  2135 |                   101 | `go/parser`                                                |
| C and C++        |      112 |  1908 |                  1701 | the tokens and the words of the comments                   |
| Dart             |       32 |   735 |                    33 | the Dart scanner                                           |
| Swift            |       27 |   186 |                   141 | `swiftc -dump-parse`                                       |
| Ruby             |       45 |   587 |                   280 | Ripper                                                     |
| PHP              |       34 |   598 |                   593 | the tokens of PHP                                          |
| SQL              |       67 |   597 |                   375 | the parser of Postgres and sqlglot                         |
| Shell            |      113 |   757 |                   536 | the tree of shfmt and `bash -n`                            |
| Terraform        |       21 |   316 |                    37 | an HCL parser                                              |
| Protocol Buffers |       19 |   149 |                   114 | the tokens and the words of the comments                   |

## Kinds of changes to real files

CRLF; mixed line ends; a lone CR, form feed, vertical tab, U+2028, U+3000 or a byte order mark between words; tabs for spaces; no indentation; no last line end; several blank lines; blanks at line ends; very long lines; joined lines; comments between words, at line ends and on lines of their own; text that is not ASCII in comments and strings; names that are not ASCII.

## Faults before and after

| Fault                                                                                      |   Before |    After |
| ------------------------------------------------------------------------------------------ | -------: | -------: |
| A file that a second run changes, originals with three sets of settings (69,132 file runs) |        0 |        0 |
| A file that a second run changes, changed files (332,688 file runs)                        |        1 |        0 |
| Astro pages that build before `rasp fmt` and no longer after it                            | 4 of 152 | 0 of 152 |
| Ruby files that lose a comment (three kinds that add comments)                             |       23 |        0 |
| PHP files that print another text (letters that are not ASCII)                             |        2 |        0 |
| `--check` or `-l` that disagrees with `fmt`                                                |        0 |        0 |
| Standard input that gives another text than the file                                       |        0 |        0 |
| Panics, hangs, files that are lost or cut short                                            |        0 |        0 |

The files with a lone CR need a remark: many parsers do not take a lone CR for a line end, as rasp does, so 3,940 comparisons differ when the changed file is given to them as it is. With each lone CR written as a line end in the file before, 1,041 differ, and those were looked through by kind. This was done with the old program. The new one was compared only with the files as they are, and its counts are the same as those of the old one for every language and parser.

What the runs reported and what is meant to be so: golden and recorded files are listed by `-l` and not changed, notebooks are listed once for each cell, and folders that rasp leaves out by default (`build`, `dist`, `.vscode`, `external`) are skipped in a walk, which the run says, but not when one of their files is named or comes from the standard input. Both of these give the same text.

## Fixes, one commit each

1. **An exported statement in the front matter of an Astro page was wrapped so that Astro 2 to 6 no longer builds the page.** The compiler ends an `export` at a line break outside of brackets. `prettier-plugin-astro` has the same fault. rasp now keeps such a statement as written unless the project uses Astro 7. Of the 30 pages of `exo-ds`, 26 compiled after `rasp fmt` before, and all 30 do now. Tests: `tests/fmt_astro_exports.rs` and three in `src/fmt/astro_exports.rs`.

   ```astro
   ---
   export type {
     FirstLongName,
     SecondLongName,
     ThirdLongName,
     FourthName,
   } from "./types";
   ---
   ```

2. **A comment between `do` or `{` and the parameters of a Ruby block was deleted.** `Layout/MultilineBlockLayout` of RuboCop does the same. The correction is now left out, in the built-in cops and with an installed RuboCop. Tests: `a_comment_between_do_and_the_parameters_stays` in `tests/ruby_built_in.rs` and `tests/ruby_fix_keeps_programs.rs`.

   ```ruby
   items.each do # every one
     |item|
     puts item
   end
   ```

3. **A PHP string with a variable whose name starts with a letter other than a to z was put in single quotes**, so the program printed the name in place of the value. mago does the same. The file is now left as it is and reported. Test: `a_variable_that_starts_with_another_letter_than_a_to_z_stays_in_its_string` in `tests/fmt_php.rs`.

   ```php
   <?php
   echo "Zeile $Ωl";
   ```

4. **Code in a Python docstring that is indented with tabs needed two runs**, with `docstring-code-format = true`. ruff 0.17.7 has the same fault (its cache hides it: run it with `--no-cache`). rasp repeats the run until the text no longer changes, only for files with a tab and only with that setting. Test: `tests/fmt_python_docstring_tabs.rs`.

Each one is described in `DIVERGENCES.md`.

## Known and left

None of these changes what a program does, or the official tool does the same and the case is very rare.

- **PHP, comments before `?>`.** mago puts the comments between the last statement and `?>` on one line, and the last one first. All words stay. A comment that would become code this way is noticed, and the file is left as it is. One file of 598.

  ```php
  <?php
  f(0); // one
  // two
  ?>
  ```

- **PHP, no space after the opening tag.** PHP prints `<?php/* c */` as text, unless short tags are on. mago makes a real tag of it, so the text becomes code. Seen only in a file with a comment put there by the program.

  ```php
  <?php/* c */
  $a = 1;
  ```

- **Markdown, a form feed in front of a fence.** To CommonMark this is a line of text. Prettier 3.10.3 drops the form feed, and the line becomes a fence, with the spaces inside already joined. rasp prints the same.

  ````text
  <form feed>```sh
  x   y
  ```
  ````

- **SQL, an ideographic space (U+3000) in front of a name.** Postgres takes it as part of the name, sqruff and rasp as a blank.
- **Swift, a byte order mark in the middle of a file.** A blank is put behind it, and the compiler then reads two names in place of one.
- **JavaScript, a key such as `"𝒳"`** (a letter beyond U+FFFF) loses its quotes, and Prettier keeps them. The value is the same.
- **CSS, `@layer unset { }`** is reported as a syntax error. CSS does not allow this name, but Prettier formats it.
- **Flow types in a `.js` file** are reported as a syntax error. Prettier formats them.

## Checks

- Each new test fails without its fix and passes with it, and passed 30 times, 8 at a time on 4 cores that were already busy.
- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings` pass. `cargo check --all-targets --target x86_64-pc-windows-msvc` passes, with stand-ins for the C compiler, the assembler and the archiver of Windows, which this machine does not have.
- `cargo test --workspace --no-fail-fast` was run in parts next to each other. `rasp-oxc-*` and `rasp-oxlint` are left out as in `ci.yml`, because their own tests do not compile in this repository. All 637 test files of `rasp-cli`, the other crates, the unit tests and the doc tests pass. In the first pass some tests failed for reasons of this machine: tools that were not installed, a RuboCop wrapper that hid `GEM_PATH`, a folder that another user cannot enter, and three tests of `tool_downloads` under load. Each of them passed when it was run again with that put right.
- The Ruby, PHP, ruff, oxlint, grep, dead code and Astro comparisons ran against the versions that CI installs.
- `tests/honest_files.rs` and the other tests that take a permission away passed once more without the rights of root: most of them as another user, and `daemon`, `honest_lint`, `honest_reports`, `sql_dialects`, `ci`, `ci_import`, `dart_parity`, `docker_parity`, `rust_parity`, `cfamily_files`, `left_files_fail` and `unchecked_files` as root without the right to pass over permissions.
- `scripts/bench.py count --limit 3`: every command stays within the limit. The largest change is `lint warm` with +1.2%, which these fixes do not touch, and `fmt` changes by less than 0.1%.
- `rasp --deny-warnings` and `rasp fmt --check` on this repository pass.
- After these runs one word of `DIVERGENCES.md` changed (the language of an example), and `docs_examples` was run again. No code changed.
- Not run here: macOS and Windows. The new tests start one process, read and write in a temporary folder, and use no time, no order and no symlink.
- All downloaded projects and their changed copies are deleted.

FIX READY 355e9598735541d40b33d1981a192ad5e14764ec
