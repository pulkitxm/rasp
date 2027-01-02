# Review of rasp fmt and the Swift linter (RFM1)

The branch stands on settings-with-review (de3b7e760). The hashes in the task are from before a rebase and are no longer on GitHub; each repair is named by its title and by its hash on wip-review-one-settings-file.

## Verdict

**With the commits of this branch, rasp fmt and the Swift linter can go out.** Without them they can go out only with a known fault: `max_size` does not hold for Python and not for piped text. Nothing found here loses or changes code, and nothing found here belongs into 0.1.11.

## The eight repairs

All eight were taken out at once in a second worktree, with their tests left in place.

| Repair | Test without the repair | Result |
| --- | --- | --- |
| 5607674b Leave scripts for Python 2 and TypeScript to their own language | fails | Right. The neighbour pypy2 was missing; repaired here. `pypy` alone stays Python 3, like `python`, because it is either. |
| 280ef68c Count a line end of Windows once in Swift | fails | Right. Also tried with CR alone, a byte mark and a first line `#!`: the same lines and columns. |
| efec59a0 Follow enabled = false and max_size for every formatter | fails | Right for `enabled`, in 23 languages, as files, as a folder, through a link, from a subfolder and piped. `max_size` did not reach Python; repaired here. |
| 638aea01 Follow max_size for piped text | fails | Covered only what rasp formats itself. For Swift, Go, Rust, shell, Java, Kotlin, Ruby, PHP, Terraform, SQL, Dart, Protobuf and C the size of the file on disk counted; repaired here. |
| f5d6cf28 Look up what the formatter wrote in one step | PASSES | The repair is right, its test noticed nothing; repaired here. |
| 214d1f2b Report a brace on its own line when it has room above | fails | Two faults, both repaired here: silent behind `else` and below an attribute, and a finding against what rasp fmt writes in a project with tabs. |
| 26970399 Keep the Prettier config beside the style of Biome | fails | Right. Also for YAML and HTML, piped and as files. |
| a13d7746 Say what whole_components does when it stands alone | text only | The sentence did not say it; repaired here. |

## New findings

All were proven with a program built from the branch. "0.1.10" says whether the released program has the fault.

| Weight | What happened | Repair | Test | 0.1.10 |
| --- | --- | --- | --- | --- |
| medium | `[fmt] max_size = 15` and a larger big.py or notebook: `rasp fmt` rewrites it, though the guide says that `max_size` leaves out files of every language. | Follow max_size for Python and for all piped text | `a_file_left_out_by_a_table_is_named_with_the_table`, `the_size_of_piped_text_counts_and_not_the_size_of_the_file` | no, it does not know `max_size` |
| medium | Piped Swift text over `max_size` is formatted when the file on disk is small or not there, and short text is left alone when the file on disk is large. `rasp fmt --check --stdin-filepath big.js` with short text said "is left out" and "is not formatted" at once. An editor pipes its text, so a file that was just made shorter stayed unformatted. | the same commit | `the_size_of_piped_text_counts_and_not_the_size_of_the_file` | no |
| medium | `[fmt.swift] use_tabs = true` or tabs in .swift-format: `rasp lint` reports the `{` that `rasp fmt` wrote below a full line, `rasp lint --fix` joins it, `rasp fmt --check` then fails. The two never agree. | Count a tab as wide as the Swift formatter does | `lint_accepts_a_brace_below_a_line_that_tabs_fill` | yes, 0.1.10 reports every such brace, as SwiftLint does |
| medium | A `{` on its own line below `@MainActor class Wall` with the attribute on a line of its own, or below `} else`: `rasp lint` says "no problems" although `rasp fmt` moves the brace. 0.1.10 reports it. | Report a brace below an else or below a line with an attribute | `code_that_the_formatter_would_change_is_still_found` | no |
| low | The growth test for commas passed without the repair: at 30,000 commas the whole takes 3.3 times as long as its parts and the limit is 4. At 80,000 it is 10.3 s against 1.9 s. | Let the test of many commas notice that they are looked up one by one | the test itself | no |
| low | `#!/usr/bin/env pypy2` with `print "a"`: `rasp fmt` and `rasp lint` exit 2. | Leave scripts for PyPy 2 to their own language | `other_files_are_no_scripts` | no, it reads no script for PyPy |
| low | The page on `rasp fmt` did not say that `whole_components = true` alone leaves every Vue, Svelte and Astro file unformatted. | Say that whole_components alone leaves components as they are | text only | no |

## Tried and found right

- `enabled = false`, `max_size` and `exclude` for 23 kinds of files, from a folder, as named files, through links, from a subfolder, with `--config`, and piped with and without `--check`. Files left out are named and stay byte for byte as they were. `exclude` under [fmt] does not cover Python, as the guide says.
- A file with the line ends of Windows in each of these languages: the same text as with LF, and a second run changes nothing. The output is the same as that of 0.1.10.
- Nested `[fmt.swift]` tables give the same text for a file, a folder and piped text, from three folders.
- `style = "biome"` beside a .prettierrc for Markdown, YAML and HTML: the same text piped and from files, and a second run changes nothing. All four forms of `whole_components` with and without [fmt.html].
- Findings of swift-format rules with LF, CRLF, CR alone and a byte mark: the same places.
- About 1,000 Swift texts from the tests of the crate, formatted with two spaces, four spaces and tabs, then linted with --fix and formatted again. What the linter changes settles after one more run, but for a label in a tuple of one element, which Swift itself refuses.
- A Rust module that is left out stays as it is when the file that names it is formatted.

## Open, not repaired

- With `[fmt.swift] print_width` or `lineLength` below 79, `rasp fmt` writes a `{` on a line of its own that `opening_brace` reports, and `rasp lint --fix` joins it again. The linter does not know the settings of the formatter; passing them touches every entry point of the Swift linter. Proven at a width of 60. The first review named it as a choice.
- `func f()  // a` above `{}` is reported by `opening_brace`, and neither `rasp fmt` nor `--fix` moves the brace past the comment. 0.1.10 and SwiftLint report it too.
- Comments such as `// swiftlint:disable:next` are searched one by one for each finding. In the release 0.1.10, 8,000, 16,000 and 32,000 of them in one file take 0.25, 1.3 and 12 s. Older than this work, and no real file has so many.
- With `style = "biome"`, Markdown, YAML and TOML files count as skipped and are not named with a reason. 0.1.10 does the same beside a biome.json.

## Choices

- `#!/usr/bin/env pypy` stays Python 3. The command of that name is Python 2 on some systems and Python 3 on others, like `python`.
- Tabs count as eight columns in `opening_brace`, the widest that swift-format takes by default. With narrower tabs the rule stays silent a little too early, never the other way round.

## For the release notes

`max_size` under `[fmt]` holds for every language, Python and notebooks included, and for text that an editor pipes in. Nothing else here needs a line: the rest was never released or is a correction inside 0.2.0.

## Checks

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, and clippy for x86_64-pc-windows-msvc with scripts/clippy-elsewhere.py are clean. A build without the optional languages compiles.
- Two worktrees that share one target folder can mix their crates, because cargo names both alike. The first proof for the comma test was wrong for this reason and was repeated after all files were touched.
- All 21 test files that cover rasp fmt, its settings, piped text, the editor and the Swift linter pass, with the official ruff 0.17.7.
- As an ordinary user without the rights of root, 26 test files pass: those on unreadable and locked files and folders, links, files that stay unchanged, and the writing crate.
- Not run: clippy for macOS. It was stopped to leave the time to the rest. The changes hold no code for one system alone.
- All 908 test programs of the workspace ran, three at a time and with a limit of 15 minutes each, instead of in one `cargo test --workspace`; the tests inside doc comments were not run. 10,150 tests pass and 96 fail, in 17 programs, none of them through this branch:
  - `skills`, **red on settings-with-review too**: plugin/skills/rasp-config/SKILL.md has 455 words and `every_skill_is_short_and_named_after_its_folder` allows fewer than 450. It lies outside this area and was left alone. It has to be shortened before the merge.
  - `html_and_json_rules`: `a_byte_mark_moves_no_finding_in_a_page` compares two outputs with the time in them, `48ms` against `45ms`, so it passes only by luck. Outside this area, left alone. It should compare the findings without the last line.
  - `fmt_js_unformatted`: one test, because of Prettier 3.10.2 on this machine. It passes with 3.10.3.
  - Twelve `deadcode_*` programs, `oxlint_parity` and `grep_parity`: knip, vulture and oxlint are not installed here and ripgrep is too old. These comparisons were not made.
- `scripts/bench.py count` against settings-with-review, set up as in CI: no command needs more than 0.1% more instructions (fmt rust +0.1%, all others +0.0% or less).
- Every new test was seen failing without its repair, but for the row on pypy2 in `other_files_are_no_scripts`: there only the program without the repair was seen failing on such a script.
- The branch wip-review-formatters-1 is still on GitHub: this environment answers 403 when a branch is deleted. Everything on it is in this branch, so it can be deleted.

READY 0d5135fe1ddeadfcd1a6c25677b63ae2176a4565
