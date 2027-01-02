# Text that `rasp fmt` lost in the web languages

Eleven places where `rasp fmt` lost text are repaired. Each repair is one commit; numbers 6 and 8 have a second commit that corrects the first. Numbers 1 to 10 apply to 0.1.10 (`1d51d125d`) with `git cherry-pick`, in the order of this branch, without a conflict. Number 11 is the commit `cde42cfe` of the branch `text-kept-in-0-1-11`.

**For 0.1.11:** the branch `wip-all-repairs-of-0-1-11` (06164c93) holds all eleven repairs, with its own correction of numbers 6 and 8. Two commits of this branch are still missing there, both change only a test that fails otherwise: "Read the name of the lost comment where rasp fmt prints it" (the message is on the standard output, the test looked at the error output) and "Expect the kept name of an await block that shows nothing in one more test".

## Faults, all present in 0.1.10

| #   | Commit subject                                                         | What was lost                                                                                                                                                       | Meaning changes                                                         | In real projects                                         |
| --- | ---------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------- | -------------------------------------------------------- |
| 1   | Keep the `>`, `+` or `~` at the end of a selector with an expression   | In CSS inside JavaScript (`css`, `styled.x`): `${a} > { b { c: d } }` became `${a} { b { c: d } }`                                                                  | Yes, other elements are styled                                          | Rare, but valid code                                     |
| 2   | Keep the result of a Svelte await block that shows nothing             | `{#await p then value}{/await}` became `{#await p}{/await}`; `{:then value}` before `{/await}` or `{:catch}`                                                        | No, but the name is gone                                                | Rare, half-written components                            |
| 3   | Keep the conditional comments around a tag between words               | `a<!--[if IE]><!--><SPAN><!--<![endif]-->b</SPAN>c` lost both comments                                                                                              | Only for Internet Explorer 9 and older                                  | Very rare, old pages                                     |
| 4   | Cut an ignored conditional comment where its source ends               | Behind `<!-- prettier-ignore -->`: `<!--[if   IE]>` gained `]>`, `<![endif]--!>` left a `<`                                                                         | Yes, the page shows the extra signs                                     | Very rare                                                |
| 5   | Keep a line break in the target of a Markdown link as `&#10;`          | `[x](a&#10;b)` was printed with a real line break                                                                                                                   | Yes, the link becomes text                                              | Very rare, seen in parser tests only                     |
| 6   | Keep a size in srcset that is too large for a number                   | `9e999x` became `Infinityx`, `12345678901234567w` ended in `8w`, `1e-400x` became `0x`                                                                              | The value is useless before and after                                   | Seen in one browser test                                 |
| 7   | Refuse TypeScript whose tree misses `const` or `?`                     | `static const a = 1` lost `const`, `(...a?: b[])` lost `?`                                                                                                          | The code is an error in TypeScript (TS1248, TS1047); the error vanished | Rare, unfinished code                                    |
| 8   | Refuse words of TypeScript that the parser leaves out without an error | `const constructor()`, `in constructor()` and `out constructor()` lost the first word, `import source from, { a } from "m"` lost `from`                             | The code is no valid code                                               | Practically never                                        |
| 9   | Keep the `@` of a Handlebars path with slashes                         | `{{@root/user}}` became `{{root/user}}`, the same in `{{#each @root/items}}` and in attributes                                                                      | Yes, another value is read                                              | The most likely one of this list: valid, documented code |
| 10  | Keep the second sign of a YAML directive that starts with `%%`         | `%%a b` became `%a b`                                                                                                                                               | No, both are unknown directives                                         | Practically never                                        |
| 11  | Keep the text that the style of Biome would lose, or name the file     | Only with the style of Biome: comments behind `extends`, in imports and in front of a body that starts with a directive, and text beside the values of a test table | No, but the text is gone                                                | Rare                                                     |

Number 9 is the one to take along in any case: it is valid code, and the result reads another value without any message. The check of rasp that compares a template before and after could not see it, because it read both with the same wrong parser.

## Decisions

- **A fault of the first version of number 8.** `static ALL = ["red"] as const` without a semicolon in front of `private constructor() {}` was refused, because the search for the lost word walked into the member before. A reader of this branch found it, the searches below did not. None of 47,499 public TypeScript files of 20 projects that write no semicolons holds such a class (2,330 of them have a constructor), but it is healthy code. The search now stops where the constructor starts; a test holds 24 such classes.
- **Number 11 comes from another branch.** The first version here only refused files whose comment would be lost. The commit `cde42cfe` also keeps the text beside the values of a test table and covers CSS, JSON and GraphQL, so it replaces that version.
- **A remark of the reader that was not repaired.** An ignored `<!--[if IE]><!--!>` with text behind it was said to leave a `<`. That did not happen in any of 2,520 combinations of neighbours, parents and settings, so the code stayed as it is.
- **Refuse instead of repair (7, 8 and parts of 11).** The parser and the Biome printer, both foreign packages, give rasp nothing to print the lost part from. The file stays as it is and rasp says why. Prettier drops `const` and `?` of number 7 without a word; rasp printed the same before. Two samples in `tests/fmt_ts_ambient.rs` moved for that from the list "equal to Prettier" to the list "stays refused".
- **Await blocks (2).** Prettier drops the name of a result that shows nothing. rasp keeps it now, so the test that expected the loss was turned around and two filters that hid the loss from the fuzz tests are gone.
- **The fuzz check for Handlebars now compares `@`.** Before, it passed the lost sign of number 9.

## How it was searched

`eval/words.py` compares the words, numbers, strings, comments and signs of a file before and after `rasp fmt`. It reads the bytes itself and uses no parser of rasp. Every allowed difference is listed per language with its reason. `--marks N --change marks|words|cuts` puts a comment or unique word, every word and sign of the language, or a cut between the tokens of small files. The mark must be there afterwards or the file must be refused. `python3 -m unittest test_words` in `eval/` runs its 14 tests.

| Search                                                                                            | Files               | Result                                           |
| ------------------------------------------------------------------------------------------------- | ------------------- | ------------------------------------------------ |
| Public files, default settings, all 17 languages                                                  | about 929,000       | Numbers 2, 3, 4, 5, 6, everything else explained |
| Parser and formatter test files of public projects with three other sets of options               | 3 runs              | Number 11                                        |
| Comment or unique word at every place of made-up files for every syntax form, and of real samples | more than 650,000   | Number 11 and harmless differences               |
| Every word and sign of the language between the tokens, and cuts                                  | more than 1,000,000 | Numbers 1, 7, 8, 9, 10                           |

Harmless differences are, for example, numbers written shorter (`1.50` to `1.5`), entities replaced by their character in links, renumbered lists, `*a*` to `_a_`, and `{{&a}}` to `{{{a}}}`.

Each repair started with a test that failed: a file in `tests/fixtures/fuzz/` that the fuzz tests replay, or a test in `tests/fmt_ts_ambient.rs`, `tests/fmt_svelte_await_blocks.rs`, `tests/fmt_yaml_empty_keys.rs` `tests/fmt_svelte_kept_content.rs`, or the new `tests/fmt_html_srcset_numbers.rs`, `tests/fmt_biome_style_comments.rs` and `tests/fmt_text_is_kept.rs`.

## Checks on the finished code

| Check                                                                                                                                     | Result                                                                                                                        |
| ----------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`                                                                    | Clean                                                                                                                         |
| `cargo check --all-targets --target x86_64-pc-windows-msvc`                                                                               | Clean. The C compiler for Windows is missing here, so an empty stand-in took its place; that is enough to check the Rust code |
| All 943 test programs of `cargo test --workspace`, four at a time, with the tools of `scripts/install-parity-tools.sh`, and the doc tests | 12,566 passed, 1 failed. That one looked for the message in the wrong output; it is corrected and passes                      |
| Tests that take permissions away, as a normal user                                                                                        | 30 of 30 in `tests/honest_files.rs`, and the 23 other test programs that do so pass                                           |
| `scripts/bench.py count --limit 3` against the base, built as in the job "No command gets slower"                                         | 31 commands, at most 0.1% more instructions (`fmt warm`), `fmt cold` 0.7% less, program size the same                         |
| Number 11 with a comment at up to 12 places of 132 small files (4,872 files)                                                              | No comment is lost                                                                                                            |
| `cargo test --test hard_inputs -- --ignored` with the release program                                                                     | 5 of 5 passed, without the group `every_case`                                                                                 |

Nothing was run on macOS.

## Open

- `import a, {} from "b"` is printed as `import a from "b"`. Same meaning, and a comment in the braces is kept. Prettier keeps the braces.
- Not in this area, so not changed: **`rasp fmt --help` formats the current folder** instead of printing help. `rasp help fmt` prints it. 0.1.10 and this branch do the same. It should be repaired soon, because nobody expects `--help` to write files.
- **Not done: the first half of group three of 0.1.11, "scripts of components".** `READ-FIRST.md` on the wip branch (116c6262) asked for it: in `crates/rasp-oxc-linter/src/loader/partial_loader`, first point 8 of the tester (worse than 0.1.10: a text that names `<style>` above a script hides the script from lint), then H with its addition, G, points 5 and 9, the `lang` of a script tag, and point E, to be pushed to `wip-group-three-scripts`. The task of this session allows pushes to its own two branches only and stays within the formatter of the web languages, so nobody has worked on this half here. All points are written out in `READ-FIRST.md` of `wip-no-lost-words-code`.
- The branch `wip-no-lost-words-web` is still there: GitHub access of this session refuses to delete a branch (HTTP 403). It holds nothing that is missing here, apart from `READ-FIRST.md`. Please delete it with `git push origin --delete wip-no-lost-words-web`.

## For the release notes

- Handlebars: `{{@root/user}}` keeps its `@`. Before, `rasp fmt` changed it to `{{root/user}}`.
- CSS in JavaScript: a selector such as `${a} > {` keeps its `>`, `+` or `~`.
- Svelte: `{#await p then value}{/await}` keeps the name of the result.
- HTML: conditional comments around a tag inside text stay, ignored ones are copied exactly, and sizes in `srcset` that a number cannot hold stay as written.
- Markdown: `&#10;` in the target of a link stays.
- YAML: a directive that starts with `%%` keeps both signs.
- TypeScript: code that the parser reads only in part (`static const a`, `(...a?: b[])`, `in constructor()`) is refused instead of printed without the word.
- `style = "biome"`: imports and test tables keep their comments and text; a file is left as it is when the Biome printer would drop a comment elsewhere.

READY 87d939b4d18921cfc3f58c74ca281613d9d9a890
