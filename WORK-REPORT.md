# Text that `rasp fmt` lost in the web languages

Eleven places where `rasp fmt` lost text are repaired. Each repair is one commit, and all eleven apply to 0.1.10 (`1d51d125d`) with `git cherry-pick`, in the order of this branch, without a conflict.

## Faults, all present in 0.1.10

| #   | Commit subject                                                         | What was lost                                                                                                                                                                  | Meaning changes                                                         | In real projects                                         |
| --- | ---------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------- | -------------------------------------------------------- |
| 1   | Keep the `>`, `+` or `~` at the end of a selector with an expression   | In CSS inside JavaScript (`css`, `styled.x`): `${a} > { b { c: d } }` became `${a} { b { c: d } }`                                                                             | Yes, other elements are styled                                          | Rare, but valid code                                     |
| 2   | Keep the result of a Svelte await block that shows nothing             | `{#await p then value}{/await}` became `{#await p}{/await}`; `{:then value}` before `{/await}` or `{:catch}`                                                                   | No, but the name is gone                                                | Rare, half-written components                            |
| 3   | Keep the conditional comments around a tag between words               | `a<!--[if IE]><!--><SPAN><!--<![endif]-->b</SPAN>c` lost both comments                                                                                                         | Only for Internet Explorer 9 and older                                  | Very rare, old pages                                     |
| 4   | Cut an ignored conditional comment where its source ends               | Behind `<!-- prettier-ignore -->`: `<!--[if   IE]>` gained `]>`, `<![endif]--!>` left a `<`                                                                                    | Yes, the page shows the extra signs                                     | Very rare                                                |
| 5   | Keep a line break in the target of a Markdown link as `&#10;`          | `[x](a&#10;b)` was printed with a real line break                                                                                                                              | Yes, the link becomes text                                              | Very rare, seen in parser tests only                     |
| 6   | Keep a size in srcset that is too large for a number                   | `9e999x` became `Infinityx`                                                                                                                                                    | The value is useless before and after                                   | Seen in one browser test                                 |
| 7   | Refuse TypeScript whose tree misses `const` or `?`                     | `static const a = 1` lost `const`, `(...a?: b[])` lost `?`                                                                                                                     | The code is an error in TypeScript (TS1248, TS1047); the error vanished | Rare, unfinished code                                    |
| 8   | Refuse words of TypeScript that the parser leaves out without an error | `const constructor()`, `in constructor()` and `out constructor()` lost the first word, `import source from, { a } from "m"` lost `from`                                        | The code is no valid code                                               | Practically never                                        |
| 9   | Keep the `@` of a Handlebars path with slashes                         | `{{@root/user}}` became `{{root/user}}`, the same in `{{#each @root/items}}` and in attributes                                                                                 | Yes, another value is read                                              | The most likely one of this list: valid, documented code |
| 10  | Keep the second sign of a YAML directive that starts with `%%`         | `%%a b` became `%a b`                                                                                                                                                          | No, both are unknown directives                                         | Practically never                                        |
| 11  | Refuse a file whose comment the Biome style would drop                 | Only with `style = "biome"`: `x = class extends // c` lost the comment, the same for `import type /* c */ { A }` and a comment in front of a body that starts with a directive | No, but the comment is gone                                             | Rare: none in 40,000 public files                        |

Number 9 is the one to take along in any case: it is valid code, and the result reads another value without any message. The check of rasp that compares a template before and after could not see it, because it read both with the same wrong parser.

## Decisions

- **Refuse instead of repair (7, 8, 11).** The parser or the Biome printer, both foreign packages, give rasp nothing to print the lost part from. The file stays as it is and rasp says why. Prettier drops `const` and `?` of number 7 without a word; rasp printed the same before. Two samples in `tests/fmt_ts_ambient.rs` moved for that from the list "equal to Prettier" to the list "stays refused".
- **Await blocks (2).** Prettier drops the name of a result that shows nothing. rasp keeps it now, so the test that expected the loss was turned around and two filters that hid the loss from the fuzz tests are gone.
- **The fuzz check for Handlebars now compares `@`.** Before, it passed the lost sign of number 9.

## How it was searched

`eval/words.py` compares the words, numbers, strings, comments and signs of a file before and after `rasp fmt`. It reads the bytes itself and uses no parser of rasp. Every allowed difference is listed per language with its reason. `--marks N --change marks|words|cuts` puts a comment or unique word, every word and sign of the language, or a cut between the tokens of small files. The mark must be there afterwards or the file must be refused. `python3 -m unittest test_words` in `eval/` runs its 14 tests.

| Search                                                                                            | Files               | Result                                           |
| ------------------------------------------------------------------------------------------------- | ------------------- | ------------------------------------------------ |
| Public files, default settings, all 17 languages                                                  | about 929,000       | Numbers 2, 3, 4, 5, 6, everything else explained |
| Parser and formatter test files of public projects with three other sets of options               | 3 runs              | Number 11                                        |
| Comment or unique word at every place of made-up files for every syntax form, and of real samples | about 740,000       | Number 11 and harmless differences               |
| Every word and sign of the language between the tokens, and cuts                                  | more than 1,000,000 | Numbers 1, 7, 8, 9, 10                           |

Harmless differences are, for example, numbers written shorter (`1.50` to `1.5`), entities replaced by their character in links, renumbered lists, `*a*` to `_a_`, and `{{&a}}` to `{{{a}}}`.

Each repair started with a test that failed: a file in `tests/fixtures/fuzz/` that the fuzz tests replay, or a test in `tests/fmt_ts_ambient.rs`, `tests/fmt_svelte_await_blocks.rs`, `tests/fmt_yaml_empty_keys.rs` or the new `tests/fmt_biome_style_comments.rs`.

For number 11, 40,000 public scripts were formatted with `style = "biome"`: none is refused by the new check. 14,739 places for a comment in small files are kept or refused.

## Open

- `import a, {} from "b"` is printed as `import a from "b"`. Same meaning, and a comment in the braces is kept. Prettier keeps the braces.
- Not in this area, so not changed: **`rasp fmt --help` formats the current folder** instead of printing help. `rasp help fmt` prints it. 0.1.10 and this branch do the same. It should be repaired soon, because nobody expects `--help` to write files.

## For the release notes

- Handlebars: `{{@root/user}}` keeps its `@`. Before, `rasp fmt` changed it to `{{root/user}}`.
- CSS in JavaScript: a selector such as `${a} > {` keeps its `>`, `+` or `~`.
- Svelte: `{#await p then value}{/await}` keeps the name of the result.
- HTML: conditional comments around a tag inside text stay, ignored ones are copied exactly, and very large sizes in `srcset` stay as written.
- Markdown: `&#10;` in the target of a link stays.
- YAML: a directive that starts with `%%` keeps both signs.
- TypeScript: code that the parser reads only in part (`static const a`, `(...a?: b[])`, `in constructor()`) is refused instead of printed without the word.
- `style = "biome"`: a file is left as it is when the Biome printer would drop a comment.
