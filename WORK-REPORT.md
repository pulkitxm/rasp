# Work report: the website for 0.2.0 (DOC)

Base: `one-settings-file-and-more-rules` at `5a9b02bf`.

## What was wrong

- The pages of the 77 rules for CSS, HTML and JSON showed no example that was run, and the 79 rules from Biome had no page at all.
- Examples showed `.prettierrc`, `[tool.ruff]` and other files of other tools, although `rasp.toml` holds these settings now.
- The roadmap had no section for 0.2.0 and none for 0.3.0. It called `rasp deploy` new, but 0.1.9 had it.
- Pages contradicted each other about which files `rasp lint` leaves out.
- About 20 outputs and statements did not match the program.
- The pages were long, said the same thing in several places, and often started with the rare case.
- Link texts such as "evidence" did not say where they lead, and a few anchors were dead.
- `rasp explain biome/use-while` sent the reader to another website, and the links in a SARIF report pointed to anchors that do not exist.

## What changed

- **Rule pages.** All 94 rules of `rasp check` and all 79 rules from Biome have a page: what it finds, a wrong and a right example, the output, the options, and how to turn it on or off. The examples are data in `site/src/data/rule-examples.json` and `site/src/data/biome-rules.json`.
- **Guides and command pages.** Each one starts with what it is for and the normal case, then the details. Examples use `rasp.toml`.
- **Roadmap.** What 0.2.0 brings, the seven points of 0.3.0, the finish lines for 1.0, and ideas without a version.
- **Skills.** `rasp-config`, `rasp-setup` and `rasp-migrate` name `rasp.toml` as the only settings file. `preset = "strict"` does not turn on most rules for CSS, HTML and JSON, and the skill says so now.
- **The lists of the independent reader.** Two commits on the work branch brought 37 points about the docs. Each was checked by a run or, for a few such as `record` and `--follow`, in the code. Some were right here already, and the others are corrected, apart from those under "Left for others".
- **Two links in the program.** `rasp explain` and the reports of `rasp lint` link to our page of a rule from Biome. A SARIF report of `rasp check` links to the page of each rule.

## What proves it

- `tests/rule_pages.rs` is new. It runs all 173 pairs of examples, each in a project of its own, and compares them with the pages. It fails when a rule has no page, when the wrong example shows something else, and when anything is found in the right one.
- `tests/config_schema.rs` checks every `rasp.toml` block on every page against the schema, and now knows the new pages too.
- `tests/docs_examples.rs` runs the recorded examples again. The projects for TypeScript, Python and the parser setting have only `rasp.toml` now and print the same findings as before.
- "Getting started" and "Project health" were replayed from the first line to the last. Every output was the same, apart from times and the number of cores.
- About 800 more commands from the guides were run in projects made for it.
- The layout audit of `site/tooling` went over all 425 pages at 1440 and 390, light and dark: 0 faults, also on the final pages after the last corrections. A search for dead links and dead anchors over the built site found none.
- `scripts/bench.py count`, built as in the job "No command gets slower": of 31 commands none needs more than 0.7% more instructions than the base. The limit is 3%. The binary grows by 15 KB, less than 0.01%.
- `cargo clippy --all-targets -- -D warnings` and `cargo fmt --all --check` are clean. `cargo check --all-targets --target x86_64-pc-windows-msvc` passes. No compiler for C that targets Windows is here, so stand-ins answered for the C sources; all Rust code was checked.
- `cargo test --workspace --no-fail-fast`: 12,448 tests passed in the first run and 98 failed. 97 of them compare rasp with official tools that were not installed here. They pass with the versions of `scripts/install-parity-tools.sh`. One was `tests/check_cli.rs`, which expected the old link in a SARIF report. It now checks the whole new address and passes.
- After the last corrections, ten test files about the docs, the skills and the rules ran once more: 97 tests, all pass. Lighthouse ran again on the 16 corrected pages: 32 runs, all 100.
- As a user that is not root, `tests/honest_files.rs` passes, 30 of 30, and so do the 33 other test files that take a permission away. One test of them, `rustup_installs_no_toolchain_unless_asked`, could not run that way, because the path to the `cargo` of root is compiled into it. It passes as root.
- Lighthouse of `site/tooling` ran on all 425 pages, as mobile and as desktop: 850 runs, all 100 in performance, accessibility, best practices and SEO. Two of them, the pages about translations and languages on mobile, had 99 in performance while the tests ran beside them, and 100 on the quiet machine.
- The 15 skills were installed with `npx skills add` from this checkout into an empty project. All commands in them were run there, and those that need files also in a small monorepo. No command and no option is unknown.

## Decisions

- The checks of the docs ran on a debug build of the base. The release build needs more than 10 GB of memory in its last step and was stopped for lack of it, because a second build ran beside it. That was my mistake. No time was measured, and no number about speed was changed.
- A mistake of mine: one push with force at 10:38 UTC took the two commits of the independent reader, `2712d1cf` and `cb15a108`, off the work branch. They were put back unchanged within minutes, and this work goes on from them. Nothing is lost.
- `wip-docs-for-0-2-0` could not be deleted: the environment of this session refuses that with a 403. It points to the same commit as this branch and can be deleted.
- The output on a rule page leaves out the last line with the count and the time.
- Three rules from Biome have a twin that is on by default. Their pages show both findings and say so.
- Wrangler, other hosts and GitHub were replaced by stand-ins.

## Faults of the program, found on the way and not repaired here

Most important first. The first three were seen again in a run of their own.

1. `rasp lint --staged` lints JavaScript and TypeScript files that `[files] exclude`, `.raspignore` or `vendor` leave out, and then says `Linted 0 files`. The same was seen with `--changed` and `--affected`. The pages of `rasp lint`, `.raspignore` and the configuration say so: take these sentences out when it is repaired.
2. `rasp deadcode` accepts a table in `rasp.toml` that does not exist, such as `[fmtt]`, and exits 0. It also does not read `[files] exclude`. "What is rasp" names the first.
3. `rasp deploy NAME --rollback` without an earlier release runs the `rollback` command with an empty `RASP_DEPLOY_COMMIT` and says that it worked. After a rollback, `rasp deploy --if-new` says that the newer commit is out already.
4. `rasp lint --help | head -2` ends with `rasp crashed`, `Broken pipe`.
5. `rasp deploy --dry-run` says "this is the first release" when there is exactly one good release.
6. `rasp lint` reads `node_modules`, `build` and `target` unless git ignores them. `rasp check` and `rasp fmt` do not.
7. Outside of git, `rasp lint` and `rasp fmt` do not read `.gitignore` for Python.
8. `rasp spell` can name several corrections for one word in a different order from run to run. Three runs of mine gave the same order.
9. `rasp explain` does not know `hadolint/DL3006`, `shellcheck/SC2086` and `clippy/needless_return`, which `rasp lint` reports.
10. The hint for a SQL file that does not parse names `.sqlfluffignore`, and the hint for a `.swiftformat` names `.swift-format`. Both should name `rasp.toml`.
11. Messages of the rules from Biome can ask to replace nothing with a text, where they should say what to insert.
12. `rasp config migrate` writes the settings of Black, isort and Flake8 to the config of ruff, not to `rasp.toml`.
13. `rasp config migrate --remove-sources` deletes a `.prettierrc` that has `plugins`, and lists them as `left out`. They should keep the file. The pages warn of it.
14. `rasp config migrate` does not name a `prettier.config.js`. It says that it found no config.
15. `rasp env check` says `no problems` when there is no env file, so the `env` task passes in hosted CI without checking a value.
16. `rasp i18n check` exits 0 when it finds no locale files, and only the pretty format says so.
17. A `[lint.javascript]` in a package does not merge with the one above it, unlike every other table. Rules from the root are lost without a word.

## Left for others

These points of the independent reader are about pages of other sessions:

- `pipelines.astro`: one paragraph says that folders outside of the workspace do not count, and the next says that they do. `overrides`, `resolutions` and `[patch]` count too.
- `pipelines.astro`, `serves`: it fails when something answers at the address already and gives up after 120 seconds. It takes no `setup`, `inputs`, `outputs` or `cache = true`. The page about deployments says so now.
- `i18n.astro` and the guide of `rasp i18n`: `no locale files found` exits 0, and formats other than `pretty` do not print it.

## Still open

- There is no table in `rasp.toml` yet for RuboCop, clang-format, rustfmt, the editorconfig of ktlint, mago, SwiftLint, ShellCheck, hadolint and sqruff, and for Python and Rust in `rasp deadcode`. The pages say so where it matters.
- The roadmap names for 0.2.0 only what the base has. YAML, Markdown, links, PHP, shell, translations and pipelines have to be added in `site/src/pages/docs/roadmap.astro` under `#version-0-2` when those branches are merged.
- Conflicts are likely with branches that change `site/src/data/rules.ts`, `overview.astro`, `configuration.astro`, `raspignore.astro` and the guides of `check`, `config`, `lint` and `plan`.
- Not run: Dart with an SDK, an installed RuboCop, tflint, buf, rules that need types, the install scripts, `rasp doctor update` (the host is blocked here), and the plugins of the editors. Those facts stayed as they were.
- The layout audit ran in Chromium only. Firefox and WebKit are not installed here.

## For the release notes

- Every rule of `rasp check` and every rule from Biome has a page with a wrong and a right example, and a test runs them.
- `rasp explain biome/...` and the findings in GitHub code scanning link to these pages.
- The website shows `rasp.toml` as the only settings file.

READY f0696e0eacca76e06f8622867046f26d4c48869f
