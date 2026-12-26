# True docs (DC)

The README, the site pages, the help texts and the examples were compared with a build of bb9d2456315c8398ac42a9aea5dad088c04511f0 (land-57-main, #971). Commands, options, examples and config snippets were run, and 0.1.6 was run beside it for what changed. What was only read is under "Not checked".

There is no place for release notes in the repository: `release.yml` lets GitHub write them. So the notes for 0.1.7 are here and not in docs/.

land-58 is not in this base. The pages still say that Java and Kotlin run the official tools. land-58 has to change that when it lands.

## Notes for 0.1.7

### Faults of 0.1.6 that are fixed

- `rasp fmt` rewrote database migrations. Tools such as Flyway and Prisma compare them by checksum, so the next deploy could fail. rasp now leaves them as they are, names those that are not formatted and exits with 1. To format them anyway, set `include = ["migrations"]` under `[fix]`.
- `rasp fmt` could write Python that no longer parses. It now keeps your file, names it and exits with 2.
- `rasp fmt` rewrote files that are listed in a checksum file such as `SHA256SUMS`, and wrote minified JavaScript and CSS out over thousands of lines. Both are left alone now.
- `rasp check --fix` removed blanks inside strings that span lines. It no longer does.
- `rasp spell --fix` renamed variables. It now corrects words in English sentences only and names the rest with the reason.
- Files were passed as clean although nobody had read them. SQL that no dialect can read now fails `rasp fmt --check` and `rasp lint` with 2, and so does a file in another encoding than UTF-8 in `rasp fmt --check`. Conflict markers in such a file are found.
- `rasp fmt` and `rasp lint` now end with 2 and a reason when the system gives them too few threads or too little memory. When few files may be open at once, rasp waits for a free one and loses none.
- Blanks inside GraphQL text values are kept, a Markdown math block without an end gets none added, and CSS declarations outside a rule are formatted instead of refused.
- Shaders that are named like shell scripts are skipped instead of failing the run.
- A private key header without a key behind it is no longer reported.

### New

- `rasp ci` runs the CI of the project on your machine. `rasp ci import` reads it from GitHub Actions, GitLab, make, just, Task or npm scripts, `rasp ci verify` checks it, and `rasp init --local-ci` or `rasp hooks install --local-ci` puts it in front of every push.
- `rasp watch` checks after every save what changed and what depends on it. With `--fix` it applies the safe fixes and with `--fmt` it formats.
- `rasp lsp` shows the findings in your editor, and `rasp daemon` keeps results ready between runs.
- `rasp licenses` prints the licenses of everything built into rasp.
- `--strict` for `check`, `lint`, `fmt` and `spell` exits with 2 when a file that should have been checked was not. `strict = true` in `rasp.toml` and `RASP_STRICT=1` do the same. The GitHub Action is strict by default.
- C, C++, Rust, Swift, Ruby, Dart, Terraform and Protocol Buffers are formatted without their toolchains. The rules of hadolint, actionlint, tflint, buf, RuboCop and SwiftLint are built in, so linting these needs no download.
- SQL without a config: when ansi cannot read a file, rasp chooses the dialect from what the project and the file show, and says which one it took.
- `rasp fmt -u` ignores named files that have no formatter, `rasp schema validate --staged` checks what is staged, and `rasp audit web --fix` fixes what it can in the source.
- Many commands need less work than in 0.1.6 (counted in instructions, from land-53 to land-57): `rasp fmt` on a formatted project 87% less, `rasp lint` on one file 76% less, `rasp spell` on a cold cache 23% less.

### Exit codes that change

| case | 0.1.6 | 0.1.7 |
| --- | ---: | ---: |
| `fmt` with a migration that is not formatted | 0 | 1 |
| `fmt` with a file from `SHA256SUMS` that is not formatted | 0 | 1 |
| `fmt` with Python that would not parse afterwards | 0 | 2 |
| `fmt --check` with SQL that no dialect can read | 0 | 2 |
| `fmt --check` with a file that is not UTF-8 | 0 | 2 |
| `lint` with SQL that no dialect can read | 1 | 2 |
| `lint` with a JavaScript file that is not UTF-8 | 1 | 2 |
| `check` with conflict markers in a file that is not UTF-8 | 0 | 1 |

Vendored folders are skipped by every command in every spelling of `third_party` and `3rdparty`, also by the search for secrets. Set `vendored = true` under `[files]` to check them.

## What was wrong and changed

### Help texts

- `rasp fmt --range` promised open ranges such as `-3`, which are refused. `--range-start` and `--range-end` worked and were in no help.
- `rasp lint --help`: `--deny-warnings` was missing, oxlint's options were not mentioned, the default format was given as `full`, and `RUFF_OUTPUT_FORMAT` was offered, which has no effect there. `-q` was described wrongly.
- `rasp fmt` and `rasp lint` named only official tools for other languages. Most run built in.
- `rasp explain max-file-size` and `rasp explain lockfile-conflict`, and the same text of the MCP server, advised a `rasp-ignore` comment that has no effect.
- `rasp ci import --from`: without it only the first task runner file that checks something is read.
- `rasp init --agents`: three skills and a section about `rasp ci`, not one skill.
- `rasp doctor --pack` takes an https URL too. `rasp audit web --dry-run` runs no build. `rasp files --path-separator` is `/` on Windows too. The MCP tool `lint` runs more than official tools.
- `explain`, `rules --json`, `cache stats --json`, `daemon status --json` and `hooks list --json` had no text.

No output, default or exit code of a command changed apart from these texts. Tests for them are in tests/lint_help.rs and tests/rule_ids.rs.

### Pages

- fmt: migrations, Python that would no longer parse, ranges, which report formats print no summary, Biome files with a dot, files of another formatter, vendored folders that you name.
- lint: every linter runs with `--max-warnings` and in the recipes, findings are one report, rule names are `ruff/F401` and `oxlint/eslint/no-debugger`, only SC2006 and SC2250 of ShellCheck are fixed, `-q` and four formats were missing.
- check and rules: what counts as a migration, files that are not UTF-8, vendored folders, true examples for `--strict`, `.bat` files, which JSON files may hold comments.
- spell: `--strict`. watch: saves without a change, files saved while git works. daemon: a nested `rasp.toml`.
- ci: the inputs `trust-local`, `trusted-users` and `strict` and the output `passed-locally`. `--affected` works without a workspace, two pages said that it fails.
- local-ci: only the first of more than 8 matrix legs is imported, merge queues, steps that report to a service. pipelines: what `creates` needs.
- init, hook, agents and mcp: opencode and Qwen Code, three skills, comments in JSON are kept, the file for Copilot's MCP server, protocol versions, four MCP tools and two result keys.
- configuration: overrides change options too, their globs start at the folder of the config, `rasp-ignore` needs `custom/<id>`.
- cache and performance: clang-tidy is cached, Terraform and Protocol Buffers formatting is not, `dart format` is no longer run.
- deadcode, doctor and audit: 22 corrections, among them the scoring of rules that are off and the names of categories.
- grep, files, loc, i18n, workspaces, new, schema, plan, hooks, languages, raspignore, overview, switching and the README: exit codes, last output lines, samples and lists of built-in languages.

Nothing had to change in the README of the VS Code extension, docs/upstream-oxc.md, and the pages for env, config, explain, rules, lsp, run and tasks. There are no man pages, and no completions other than those that `rasp grep --generate` makes.

## Faults of the program that are left

These are outside the files of this task. The first five matter before a release.

1. `rasp check` and `rasp spell` panic with 101 when the system refuses threads (`RUST_MIN_STACK=281474976710656 rasp check`). `fmt` and `lint` exit with 2. land-58 starts all threads in one place and should fix it. So the pages promise nothing for `check` and `spell`.
2. The MCP tool `lint` ignores `dry_run` and writes the files, and plugin/skills/rasp/SKILL.md tells agents to pass it for a preview. Either refuse the argument, or write in the skill: "`fix`, `format` and `lint` with `fix: true` write files: for `fix` and `format`, pass `dry_run: true` first to see the diff."
3. `rasp-ignore custom/my_rule` silences every rule on the line when the id has an underscore (`suppressions()` in src/engine.rs drops the word, and no name means all).
4. `rasp check --rule custom/<id>` checks nothing and exits with 0. Only `--rule <id>` works.
5. `rasp deadcode --include bogus` finds nothing and exits with 0, and `-W nope` reports every workspace. Both also in 0.1.6.
6. `rasp fmt --range-start 9 --range-end 12 a.py` formats the whole file. The page and the help say so now. Also in 0.1.6.
7. `rasp fmt --range 2-2 --check a.js a.py` drops a.js without a word.
8. `rasp lint --fix` says 0 fixes in JSON and MCP although it fixed something, and counts edits instead of problems for ShellCheck.
9. `rasp lint --output-format rdjson` or `azure` with a JavaScript file exits with 1 and "not a known format"; it should be 2. `-f agent` and `-f checkstyle` print two reports when another linter has files too.
10. The MCP tool `ci` returns no findings for a failed built-in task. Its description, and with it the page, promise the end of the output.
11. `[audit.web.static.rules]` accepts any name, `rasp audit web EMPTY --static-only` passes on 0 pages, `runs = 0` counts as 1.
12. `rasp hooks run foo` exits with 0. `rasp run check --affected=nope` exits with 0 when `check` is cached.
13. `rasp doctor packs show` prints `warn` for a custom rule without a level, the doctor reports it as an error.
14. `[fix] include = ["licences"]` does not cover a file named `LICENSE`. `type = "tuple"` in `[[schema.rules]]` is always refused.
15. `RASP_OFFLINE=0` counts as offline for downloads.
16. install.ps1 needs `v0.1.6` and fails for `0.1.6`; install.sh takes both (read, not run). It also ignores `RASP_NO_MODIFY_PATH`. The README says so now.

Texts outside the files of this task that are wrong:

- plugin/skills/rasp-setup/SKILL.md, step 5: with an old script in `.git/hooks` it must be `rasp hooks install --force`.
- DIVERGENCES.md, on `.swiftformat`: `fmt --check` exits with 0 there and names the files. Only a strict run exits with 2.
- crates/rasp-rustfmt/PARITY.md: `rasp fmt` on a file that is not UTF-8 exits with 0 and a warning. `--check` and strict runs exit with 2.
- `RASP_LIGHTHOUSE` runs another Lighthouse. Only tests use it, so it stays undocumented.

After the release, the section "Changes after 0.1.6" of the CI page, and the same tables of the check, fmt and spell pages, can name 0.1.7.

## Checks

On Linux with Rust 1.100.1, on the pushed tree.

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: pass.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`: passes with an empty stand-in for the C compiler, so no C code was compiled for Windows.
- `cargo test --workspace --no-fail-fast`: 8890 tests in 715 test programs. 8792 pass and 13 are marked ignored. Of the 98 that failed, 95 need a tool of CI that this machine lacks or has in another version (knip, vulture, prettier 3.10.3, oxlint, ruff, fd, ripgrep with PCRE2). They pass with the versions of CI installed. What is left:
  - `help` and `help_short` in tests/oxlint_parity.rs: oxlint came from npm here, whose usage line has no program name. Nothing else differs.
  - `the_fast_commands_do_not_load_the_formatters_and_the_linters` in tests/startup.rs fails now and then. `rasp loc` may touch 250 memory pages more than `--version`. A debug build of the base has about 234 and goes over the limit in 4 of 50 tries, this branch has about 245 and goes over in 8 to 14 of 50. A plain copy of the same program has 131 and 139, so most of it depends on how the file lies in the cache. The test is not changed. If CI fails on it, run it again.
- As a user that is not root: tests/honest_files.rs and 19 more test files that take a permission away or are about files that cannot be read. All pass but `rustup_installs_no_toolchain_unless_asked` in tests/rust_unchecked.rs, which starts the cargo that built it, below /root here. It passes as root.
- `python3 scripts/bench.py count --limit 3` against a build of the base: no command needs more than 0.8% more instructions (`lint one`), the binary grows by 7 KB.
- `rasp --deny-warnings` and `rasp fmt --check` on the repository: pass.
- The site builds 262 pages without a dead link. All pages that changed, the 185 of the doctor rules among them, were opened in Chromium at 1440 and 390 px: no sideways scrolling, no script error, no missing file. 185 of the 186 tests of the site pass, the last needs WebKit, which is not installed here.

## Not checked

- macOS and Windows: read only.
- Installs through package managers, install.ps1, the apt, rpm and apk repositories, and the container image.
- Real check runs, comments and commit statuses on GitHub, the reusable workflow, and GitLab. They were compared with action.yml and the source.
- How the coding agents and the editors themselves behave with the files rasp writes.
- A Dart SDK, and plugins for RuboCop, tflint and buf.
- The benchmark numbers, which were left alone.

FIX READY 63fe9a57bbcbdbb7280a07bc8ecf990f229b73b8
