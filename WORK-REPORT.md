# Open points of the review of #1095 (OPN8)

Base: wip-settings-with-all-reviews, moved along while it grew. Each point is one commit with a test that fails without it.

## What was wrong and what changed

| Point | Result | Test |
| --- | --- | --- |
| A comment that silences the first css- rule on the line of a syntax error hid that the file was not checked (exit 0) | `css-syntax`, `html-syntax` and `json-syntax` have names of their own; only a comment with that name silences them, and the file is then told as not checked in full, which fails `--strict` | css_rules, html_and_json_rules |
| A file left out without a word when only Biome's parser refuses it | named once with line, column and reason; the other findings stay; `--strict` gives 2 | lint_biome_rules |
| biome/use-simple-number-keys called 0n and 0e1 octal | every form of a number is read as the key that it is | lint_biome_rules |
| css-shorthand-property-overrides printed 500,500 lines for 1,000 pairs | 1,000 lines, the same as stylelint 16 for the block of the test | css_rules |
| opening_brace did not know a width below 79 | the linter gets the settings of the formatter for the file and asks the formatter itself | lint_swift_layout, rasp-swift formatted |
| function_name_whitespace and closure_parameter_position silent for code that the formatter changes | the formatter is asked; what it takes back is reported | rasp-swift formatted |
| [fmt.swift] tab_width without a limit (45 MB out of 300 bytes) | 255 at most, as in [fmt], in .swift-format too | fmt_swift_table |
| Files that git ignores and a step reads: wrong "cached" | a step notes what it reads; files that are no inputs are kept with the record by digest | pipeline_inputs |
| With a biome.json YAML, Markdown and TOML were left out although rasp.toml asked for them | a table or strict wins; the last line says why files were left out | fmt_own_table |
| Repairs of the copied Biome rules grew with the square of the findings | many repairs are worked out in one pass from 32 on | rasp-biome-rules repairs |
| biome/no-this-in-static named the class where it means something else | no suggestion where the name or `this` is not the class | lint_biome_rules |
| A `c => d` nested in `a ? (b) : c => d` took Biome's parser minutes | the file is named as not checked by biome/ rules | lint_biome_rules |
| Settings of `[fmt.swift]` that `rasp lint` rejected, and a type below `@escaping` | the rules accept exactly what the setting asks for | rasp-swift formatted |
| Wrong "cached" (points 11, 12, 13, 21 of the tester's note): a package inside of a folder that is read twice, `extends` of a workspace package that only the top names, `subprojects` and `allprojects` of Gradle, `$rootDir` of Gradle | all four count | pipeline_far |
| Repairs that changed more than they should: `vitest/prefer-spy-on` and `jest/prefer-spy-on` with a comment behind the dot, `oxc/only-used-in-recursion` joined the two neighbours of a property (`{ b, a, c }` became `{ bc }`), `import/no-duplicates` pulled the next line up | each repair takes only its own text | lint_fix_comments |
| The style of Biome dropped the type of a declare or abstract member beside a biome-ignore comment | the file stays as it is and the lost type is named | fmt_biome_style_comments |
| `rasp lint` in a folder without a file to lint passed over a broken rasp.toml | exit 2 | per_file_config |
| `check`, `lint` and `spell` with `--staged` read the text on disk of a file that is staged with another one; a file with an unfinished merge was green | each such file is named, exit 2 | cli |
| `config migrate` turned the exclude of Black into one for the linter too, and dropped settings of pre-commit without a word | `[tool.ruff.format] exclude`; each dropped setting is named, and the file stays when one is lost | config_migrate, hooks_migrate_meaning |
| css-useless-escape-in-string grew with the square | 6,896 repairs: 16.7 s before, 0.24 s now (debug build) | rasp-biome-rules repairs |
| Found by the review inside of this session: blocks of a Gradle build file with a filter, a line break or a brace in a comment; a tracked file below `$rootDir/build`; a tsconfig.json that includes the folder around its package | all count | pipeline_far |
| The same review: strict and tables formatted YAML, Markdown and TOML that biome.json leaves out by path | left alone and named in the summary | fmt_own_table |
| biome/no-process-global worked out the same import for each finding (3,200 uses: 26 s in a debug build); `super` became a parent that is assigned again | one repair for all; no suggestion | rasp-biome-rules |
| biome/ rules passed over .vue, .svelte and .astro files and scripts without an extension without a word | they run there; what the rules cannot check is named | lint_biome_rules |
| `tests/config_migrate.rs` sent SIGINT without the guard that `tests/signals_heard.rs` asks for (came with the base, red before this branch) | the guard is called | signals_heard |
| Found on the way | square growth of `swiftlint:disable`; an empty Swift body below a comment; .jsonc and tsconfig.json that do not parse were green; A.JS and INDEX.HTML passed over without a word; VBScript read as JavaScript; `<!-- -->` in an attribute or title listed as a comment | the same files |

## Repaired on other branches, not done again here

- Ctrl-C during `rasp config migrate --remove-sources`: in the base (e73467c9). Checked here with 45 runs on a project with ESLint, Prettier and Black, stopped 0 to 0.9 s after the start: 2 left nothing behind, 21 ended between two steps, 22 were done. After a stop between two steps the new config was complete each time, and a second run ended with exactly the files of a run that was not stopped. rasp does not say where it stopped, see "Open".
- `css-duplicate-at-import-rules` and layers: d524cc76 on wip-css-and-html-rules-check-5.
- A script that a task starts and that no input names: on wip-windows-and-signals-2. See "Open" for what it does not see.

## A note that was pushed over and put back

At 11:05 UTC the commit f8a9e14c with READ-FIRST.md came onto this work branch. The push of 11:12 forced over it without looking at it. It was seen at 12:14 and is a parent of every state since 12:15. Its points are handled above and below. Pushes now refuse when the remote holds a commit that is not their own.

## Decisions

- Git-ignored files: three ways were weighed. Counting every ignored file would make build output and caches part of each key. Telling "not cached" whenever an ignored file is near would take the cache from most projects. So a step keeps the digests of what it really read. It costs nothing outside of a task.
- `inputs` in the config switches that off, because the author then names what counts.

## Instructions, `scripts/bench.py count --limit 3`

Release programs of the base 943f87ce and of this branch before its last three steps (a flag for a folder that is read whole, the words of the last line of `rasp fmt`, the Swift linter). None of the commands that the script counts lints Swift. All 30 commands are within the limit:

- most: `run warm` +1.5 % and `plan` +1.4 % (the files that a step reads and git ignores), `check cold` +0.5 %, `fmt warm` +0.4 %
- least: `lint warm` -0.4 %
- size of the program +0.1 %

The Swift linter alone, callgrind, in millions, base and now: swift-argument-parser 711 and 725 (+1.9 %), Charts 728 and 749 (+2.9 %), Alamofire 1,053 and 1,054 (+0.1 %), swift-format 996 and 1,011 (+1.5 %), swift-nio 4,630 and 4,653 (+0.5 %). Its default output for the five is the same as before the last commit. In unformatted text and with settings that the projects do not use, three places differ, one of them a finding that appears only after `rasp fmt`.

## Open

- An ignored file that appears only after the run does not count (docs say so).
- `config migrate` that is stopped between two steps leaves a complete config, but does not say how far it came.
- A hook with `stash_unstaged = false`, and `fmt --check --staged`, still read the text on disk.
- A .pre-commit-config.yaml without `fail_fast` gets the default of rasp, which stops at the first failure.
- The commit "Count what a script imports and starts, and the variables in it" needs commits of wip-windows-and-signals-2 that the base does not have. It waits on wip-open-points-of-the-review-8-next.

- Some copied rules still grow with the square at sizes that no project has: no-process-global with imports between the uses (2,760 uses: 44 s in a debug build), no-redundant-use-strict, use-export-type, use-react-async-server-function.
- biome/use-filenaming-convention cannot check a component without a script.

## For the release notes

- The biome/ rules now also run in .vue, .svelte and .astro files and in scripts without an extension, so a project that turned them on can see new findings there.

- `rasp check`, `lint` and `spell` with `--staged` end with 2 when a staged file has another text on disk, or when a merge is not finished.
- A file that does not parse is reported under `css-syntax`, `html-syntax` or `json-syntax`. A .jsonc file or a tsconfig.json that does not parse fails now.
- `[fmt.swift] tab_width` and `tabWidth` in .swift-format end at 255.
- `strict` or a table such as `[fmt.yaml]` formats what Biome does not, also beside a biome.json. What biome.json leaves out by path stays out.
- The last line of `rasp fmt` says why files were skipped.
- Tasks count more: files that git ignores and a step read, `extends` of a package by name, blocks for other projects and `$rootDir` in Gradle. Some tasks run once more after the update.
- `config migrate` moves the exclude of Black to `[tool.ruff.format]`.
