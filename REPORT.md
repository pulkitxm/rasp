# LO1: leftovers of the formatter branches

Base: `origin/main`. Every branch of the list was sorted by comparing its tests with those of main and running the ones main does not have. Where the two disagree, the official tool decided, then `DIVERGENCES.md` and the `PARITY.md` of the crate.

## Verdicts

- wip-prettier-zero-2: done. Came over: the fixes for comments, ignored code, type casts, member chains, templates and Jest tables in `rasp-oxc-formatter`, `experimentalTernaries` (port with Prettier's licence), a byte order mark before a hashbang, 170 tests (`fmt_js_comment_places`, `fmt_js_prettier_layout`, three in `fmt_js_layout`) and the entries in `DIVERGENCES.md` that are still true. 74 of its tests already pass on main. Dropped, 34 tests: 26 about comments between the name, the `(`, the `)` and the `{` of a function, in `catch` or `finally` and beside arguments with a type comment, because the tests of main check the same places against Prettier with other examples and both cannot hold at once (no comment is lost, the second run is stable); a comment before a lone `;` (main prints it like Prettier after a type alias); two spaces before a comment behind `=` (main prints one on purpose); a line comment in the name of a tag (main keeps the tag as written on purpose); 20000 calls on one line (main skips such a file as minified); four comments in brackets or parentheses of types and ignored code, where main keeps the comment nearer to its code.
- wip-fuzz-formatters: done. Came over: the fuzz harness `src/fmt/fuzz*` with its saved files in `tests/fixtures/fuzz*`, and the checks and fixes it asked for in Rust, Python, Swift, CSS, Markdown, YAML, Terraform, Protocol Buffers and JavaScript. Dropped: the weekly GitHub workflow (it would fail on every new nonsense input), refusing `static const` and `...a?` in TypeScript (main prints what Prettier prints), line endings inside Protocol Buffers comments (main does what buf does), a line break before `fmt: on` that main already has.
- fuzz-formatters: done. The older state of wip-fuzz-formatters, same verdict.
- fuzz-panics: done. Main has the fixes. Dropped: a class without a name and the place of `/** @type */` before a union, where main prints what Prettier prints.
- wip-markup-ready-2: done. Came over: spaces beside comments, `select` and `textarea` in HTML, Vue and Astro, pages of Astro that render the same (39 tests that need no Astro), line comments in Vue, SCSS and Less values. Dropped: `8.` to `8`, the space in `($a) and ($b)`, `2-- @a`, `$p + 50% {`, `1 /**/--1`, `// c` in a custom property and `:extend(// c` (main prints what Prettier prints), `{#await}` with an empty `then` and `{#each (a = b), i}` (as Prettier), `^5||^6||^7` as the Astro version (main takes the newest on purpose).
- triage-new-g4: done. Came over: MDX (admonitions, tables, attribute lines), the Terraform layout, directive comments such as `@ts-ignore`, CSS media ranges, SCSS signs. Dropped: the wording of one MDX message.
- triage-new-g4-2: done. Same as triage-new-g4. Dropped: `lint_only_follows…` (records about an old session) and `a_report_file_names…` (main refuses that on purpose).
- triage-new-g3: done. Main has it. Dropped: a comment of several lines before a later member of a union, where main now prints what Prettier prints.
- wip-wip-pr-fixes-2-g4: done. Came over: the ignore comment behind a statement. Dropped: two cases of an ignored type with a leading `|`, where main prints what Prettier prints.
- fix-808: done. Main has it.
- fmt-svelte-template-text: done. Main has it.
- svelte-template-block-comment: done. Main has it, see `fmt_markup_template_lines`.
- fix-infra-parser-other-language: done. Dropped: main follows Prettier for `parser` in `overrides` on purpose.
- port-kotlin-ready: done. It is an ancestor of `kotlin-ready`, which holds everything. Delete it only while `kotlin-ready` exists, since `rasp-kotlin` is not in main.
- wip-infra-parked-3: done. Came over: file names that look like options, SARIF regions, Ruff configs that cannot be read, YAML ignored blocks and empty values. Dropped: a growth test of `fmt` ranges, failures of lint engines, broken workspaces and tflint parity (main has its own tests for them), file names that are not Unicode (main warns on purpose), a file named exactly `--fix`, environment variables that are not Unicode, long actionlint scripts on Windows.

## Faults and fixes

Faults of main that this branch fixes:

- JavaScript and TypeScript: comments in parentheses, in front of `!`, `.` and `[`, beside JSX, in unions, in type arguments and behind `export` moved to another node or changed the layout. `@ts-ignore` and `@ts-expect-error` lost the line they stand for. An ignored node lost the parentheses it needs. A `/** @type */` cast lost its meaning beside another comment. A file with a byte order mark and a hashbang was not formatted.
- CSS, SCSS and Less: signs, `url()` with spaces or comments, escapes at the end of a line and media ranges changed their meaning. rasp now refuses a style sheet whose signs it would change.
- HTML, Vue, Svelte and Astro: spaces that the page shows were dropped or added beside comments, fragments, slots, `select`, `textarea` and `pre`, and a style or script in the older Astro compiler could be cut.
- Markdown and MDX: lists beside template tags, footnotes, attribute lines, admonitions and tables changed the page. A run of more than about 5000 `*` or `_` ended `rasp fmt` with a stack overflow, now the file is refused as too deep.
- YAML, TOML, JSON and GraphQL: empty keys and values, blocks behind an ignore comment, byte order marks.
- Terraform: comments and heredocs are laid out like `terraform fmt`.
- Go: a file is refused when formatting would wake a build constraint that has no effect.
- Rust: a type argument that is lost in a macro is noticed.
- Python: ruff's output is refused when it would move a comment or change a string.
- Every other formatter (shfmt, swift-format, dart, rustfmt, mago, rubocop, ktlint, google-java-format): the output is refused when a comment is lost or takes code in.
- Command line: a file named `-x.py` or `@x.js` is a file and no option, a SARIF region never starts at line 0, a Ruff config that cannot be read is named beside the Markdown files whose Python stays as written.

Choices:

- Where an old test and a test of main ask for different places of a comment in the head of a function, main's test stays.
- A Ruff config that cannot be read, in a folder that only the global ignore file hides, still counts as a failure, because a test of main asks for it.
- For Ruby only a lost comment between the bars of a block is refused. Cops of a project may remove comments on purpose.
- Comments that rustfmt rewrites because an option asks for it (`normalize_comments`, `normalize_doc_attributes`, `format_code_in_doc_comments`) are not taken for lost.
- The commits are split by format, not by single fault. The old branches fix many faults in the same functions, and the shared printer changes its interface once for all formats, so the commits build only together.

## Other work at the same time

- #1017 landed in main while this ran and brought the same fixes for `select`, `textarea` and gaps beside comments. The merged state has them once, main's tests for them pass.
- The open pull request #1003 (`docs-fmt-far`) works on the documents and scripts of the same formatters. A trial merge with it had no conflict.
- A trial merge with `infra-far` had conflicts only in proto files that this branch does not touch.

## Checks

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: clean. The vendored crates as CI checks them (`-p 'rasp-oxc-*' -p rasp-oxlint`): clean.
- `cargo test --no-default-features --bin rasp`: 1115 passed.
- `python3 scripts/clippy-elsewhere.py`, the check for Windows and macOS of this repository: clean. `cargo check --target x86_64-pc-windows-msvc` alone stops in the crate `psm`, which needs the compiler of Microsoft.
- Every new and changed test file ran 30 times on busy cores, beside release builds or the full test run: no failure.
- Speed: every command within 3 percent, the most is `fmt cold` with 1.5 percent more instructions.
- As a user that is not root: honest_files, fmt_unchecked, hostile_trees, java_closed_files, left_files_fail, lint_locked_folder, mcp_unread, proto_bare_system, ruby_built_in, scoped_files, unchecked_files, ci_linters, ci_unchecked, cache_clean_together, daemon, rust_killed_fix and the tests of rasp-write pass. Two of the 70 tests of rust_unchecked fail there only because that user could not reach cargo in `/root` or download lychee.
- 443 small pages of Astro (218 of them change when formatted) were rendered with Astro 7 before and after formatting. The only difference is white space inside one script, whose code stays the same.
- `cargo test --workspace --no-fail-fast` on the merged state: 749 groups of tests passed and one test failed in each of three others. `rust_comments_that_an_option_rewrites_are_not_lost`, a new test, now drops the variable `RUSTUP_TOOLCHAIN` that cargo sets. The other two came from the setup of the container: a `dnf` that could not start with its Python, and an empty entry in `PATH`. All three targets pass since then, and only that test file changed after the run.

## What could not be tried

- macOS and Windows themselves, only the check above with stand-ins for their compilers.
- swift-format, which is not in this container. The guard for lost comments is tested with other tools.
- Deleting `wip-leftover-formatters`: the server refused it with 403, as this session may push branches but not delete them. The branch holds only an older state of this one and can be deleted.

## What the random search still finds

The harness in `src/fmt/fuzz*` runs a fixed number of cases with a fixed seed in the normal tests. Its long mode, which is ignored by default, still finds input that nobody writes: CSS `@\` before a line break, `;` and a lone carriage return in strings of a Dart enum, and Markdown such as `{{}}` followed by spaces and `:`, `-->` before `-|`, or an open `[^`. The long modes for Ruby, Rust and Terraform fail too. None of these is a fault that this branch adds a test for.

FIX READY d53c8f98df402670dc8d89682b09082e37aaa7ad
