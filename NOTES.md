# Notes on bringing #820 up to date

- Every file that `rasp fmt` without `--check` leaves as written is a `Skipped` entry with the reason main gave: text that is not UTF-8, Svelte parts that do not parse, YAML that ERB completes, Prettier parsers rasp does not have, and MDX that is not safe to format.
- A formatter stopped at a time or memory limit is `Failed`, not `Skipped`. Its file was not checked, so `fmt` and `fmt --check` exit 2 and name it.
- `rasp lint` exits 2 for a SQL file that sqruff cannot parse. Main exits 1. Every other file that lint could not check already exits 2.
- Swift files that SwiftFormat owns are named with that reason also when swift-format is not installed.
- The sweep in `eval` counts exit 2 with named tool failures as those failures, not also as an error exit, so the known failures of `eval/wide.toml` still match.
- Tests that need SQL sqruff cannot parse name `dialect = ansi`, because rasp now chooses another dialect when the project shows none.
- #820 and #888 were closed while this was being done, because #759 holds their commits. This branch is the same work merged with main on its own. It adds to #759 the sweep change above, the removal of gate entries for SQL that main now reads, and corrected docs for MDX and SQL files that are left as written.

## Not done

- `rasp fmt` says nothing about a script, style or expression that does not parse in Vue, HTML and Astro files, as on main. Only Svelte names it.
- `rasp fmt --stdin-filepath` does not format Python blocks in Markdown, and files do.
- Files left out by `ignore` in `rustfmt.toml`, by `.clang-format-ignore` or by `DisableFormat: true` count as clean instead of skipped.
