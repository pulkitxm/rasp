# Work report: YML2, YAML and Markdown rules, second part

## Base

Built on `one-settings-file-and-more-rules` at 5a9b02bf. The 18 commits of yaml-lint and markdown-lint are on top of it, in that order and apart, then the 10 commits of this task.

While this task ran, a file READ-FIRST.md with seven findings of an independent reader was pushed to the wip branch. Its findings are answered below. It also asked to move the work onto `settings-with-all-reviews`. The brief of this task names another base, so the work stays where the brief puts it, and the conflicts of such a move are listed under "Open".

## What was wrong and what changed

- **Wording.** The new messages of markdown-lint-next are in the commit that checks YAML files, the two lists of what is missing are in the commit of the docs pages. No commit holds the old words: 15 old texts were looked for in every commit, none was found.
- **Schema commands.** `schema check` and `schema tables` built the schema of every YAML and Markdown rule. They now build it only for a config that names the table. `rasp schema` prints the same as before.
- **Rules that are off.** With both default YAML rules off, every YAML file was still read and parsed. Now no file is read.
- **Cost per YAML file.** The search for words in a path was prepared again each time, the name was worked out twice, and rule levels were looked up in a tree for every node.
- **`rasp lint` with a full cache.** The names of all files went into two sets in every run, taken apart folder by folder, to leave out excluded files. They are now hashed as they are.
- **Windows.** `another_folder_in_the_place_of_a_known_one_is_noticed` failed because of a handle of our own, not because of the virus scanner. The notify crate closes its folder handles on its own thread some time after a watcher is dropped, and Windows does not rename a folder while a handle below it is open. A listener now takes every folder back before it goes, and notify answers that only when the handle is closed. The old test is unchanged, a new one moves a folder 50 times right after a listener is gone.
- **Found by the comparison.** MD003 took `### #import and #include` for a closed heading. MD020 and MD038 named a column that was off. A YAML flow list at the margin was reported on every line, and a missing `---` was named at the value and not at the start of the line. All repaired, with recorded texts of the official programs as tests.

## The seven findings of the reader

1. **Broken YAML with a template mark ended green.** True, also with `--strict`. A broken file is now a template only when `{{`, `{%` or `<%` stands in the place of a value or a line. Marks in quotes, in `|` texts, in ordinary comments and in `${{ }}` no longer hide the error. In the 3,206 files of the comparison this brought one to light: `examples/alertmanager-config-with-template.yaml` of kube-prometheus, which yamllint refuses as well.
2. **Files that other programs read were errors.** True for a flow list or a quoted text that is indented too little. Decision: a warning that says "not every program reads this YAML", given when libyaml reads the whole file. What libyaml refuses as well stays an error.
3. **`comments` and `braces` contradict `rasp fmt`.** True. Decision: the defaults stay those of yamllint, because a config moved from `extends: default` must mean the same as before. The docs page names both options and where to set them, and a test proves that what `rasp fmt` writes passes the layout rules with them. A list in brackets that `rasp fmt` spreads over lines after a `- ` or around a comment stands deeper than `indentation` expects; yamllint says the same, and the docs page names it.
4. **Projects can fail after the update.** True and wanted, see the release notes below.
5. **Conflicts with the other settings branch.** See "Open".
6. **A control comment such as `# {{ if .X }}` turns off the checks of the file.** Left as it is: both branches of an `if` may set the same key, and a test names that on purpose.
7. **Quadratic spots.** True for MD034 and MD044, repaired. A page with 20,000 open tags and links needed 5.7 seconds, now 0.5; 20,000 names on one line needed 1.4, now 0.5. `record.rs` of the Markdown parser was measured with up to 20,000 links, footnotes and open brackets and grows in proportion. 20,000 tags with links on one single line still need 1.5 seconds, 10,000 need 0.5.

Found while repairing these: the YAML rules stopped at 500 levels of nesting, and a build without optimization (plain `cargo test`, not the one of CI, which takes `.github/tests.toml`) ended with a stack overflow before that. A release build had room for twice as much. The limit is now 250 levels, and a test tries six shapes up to 100,000 levels.

## The six times from the task

56.9 to 366.2 million instructions: about 267 million of them are the one download of ShellCheck that the first `rasp lint` on a machine makes, with either program. The rest is real work: `yaml/syntax` and `yaml/duplicate-keys` are on from the start, so every YAML file is read and parsed once and comes from the cache after that. Decision: these two stay on, because broken YAML and a key that is set twice are errors in any project, and the docs page says so. Everything that is off reads nothing.

Millions of instructions of `rasp lint --quiet` with one thread, base and now:

| Project | Base, empty cache | Now, empty cache | Base, full cache | Now, full cache |
| --- | --- | --- | --- | --- |
| 1000 small YAML files | 77.0 | 115.4 | 77.1 | 86.2 |
| The same, both rules off | 77.0 | 77.9 | 77.1 | 77.9 |
| 107 YAML files of kube-prometheus | 38.1 | 62.9 | 13.7 | 17.4 |

The base checks 4 files of the last project, rasp now checks 109. The base does not know the setting that turns the rules off, so the second row shows the base without it.

## Speed and size

`scripts/bench.py count --limit 3`, both programs built as in the job "No command gets slower", ends with exit code 0:

| Command | Before this task | Now |
| --- | --- | --- |
| schema check | +5.3% | +0.2% |
| schema tables | +18.3% | +0.4% |
| lint warm | +4.5% | +2.7% |
| lint cold | | -1.5% |
| lint | | -3.2% |
| fmt warm | | -6.4% |
| fmt rust | | -8.8% |

The numbers are from the commit before the last one, which changes one constant. Every other command is between -9.8% and +0.9%. The program has 200,490,120 bytes, the base 199,063,712 (+0.7%). `lint warm` is the one closest to the limit: 112 of its files are YAML, which the base does not look at.

## Comparison with the official programs

35 public repositories, 5,233 Markdown and 3,206 YAML files, settings moved with `rasp config migrate`.

- markdownlint 0.42.2, the version that the docs page names, with three configs: 131,443 findings are the same, 7 only there, 8 only in rasp with every rule at its defaults; 438,109, 19 and 25 with a strict config; 382,596, 13 and 24 with a third one.
- After the last two commits the first and the third config and the YAML files were compared once more: the Markdown numbers are the same, among them 595 findings of MD034 and 1,868 of MD044. Of 99,984 YAML findings one became a warning and one is new, both named above.
- markdownlint 0.40.0 with the defaults: 131,434 the same, 19 only there, 19 only in rasp before the repairs above. With the strict config rasp names about 1,000 places more than 0.40.0 (MD022, MD052, MD054), and 0.42.2 names them as well: the rules changed between the two versions.
- yamllint with `extends: default`: 97,462 findings are the same, 6 only there, 6 only in rasp, in the files that both can read. 15 files are templates or hold an alias that is not YAML, and rasp names them as skipped. 37 files are an error in yamllint alone, because it reads YAML 1.1.
- Each difference that is left is named on the docs page, under "What is different". Three bullets are new on the Markdown page and two on the YAML page, and three that were there say more than before.
- Messages: 802 messages of rasp (51 kinds) against 739 of yamllint (74 kinds), from the 3,206 files and 47 settings on the recorded texts. None is equal, and none is similar at 0.75 or more. yamllint was only run, its source and docs were not opened.

## Tests

- `cargo fmt --all --check`, and `cargo clippy --all-targets -- -D warnings` for each of the 28 commits alone: fine.
- `scripts/clippy-elsewhere.py`: every target for Windows and macOS is fine. A plain `cargo check` for Windows stops in this container at the C code of `psm`, the script exists for that.
- `cargo test --workspace`: 945 test programs, run one by one on the commit before the last, built without the settings of CI. 16 need knip, vulture, ripgrep, ruff, oxlint and Prettier and pass with the versions of `scripts/install-parity-tools.sh`. One, lint_scripts_in_other_files, met the stack overflow above. After the last commit, which only changes the limit and its tests, that one passes, and so do nested_files, config_migrate, config_schema, docs_examples, lint_yaml, lint_markdown, docs_match and the unit tests of the YAML and Markdown rules.
- honest_languages with the official Dart 3.14.4: passes.
- 48 test programs that take a permission away, and the unit tests, as a user that is not root, before the last three commits, which change nothing about permissions: all pass but `rustup_installs_no_toolchain_unless_asked` in rust_unchecked, which starts the cargo of the build, and that one is in the home of root here. It passes as root.
- The docs examples pass, `rasp schema` equals `schema/rasp.schema.json`, the site builds.
- Before the last three commits: the 1,394 unit tests of a build without the optional languages pass, and so do the tests that hard inputs take instructions in proportion to their size.

## Open

- The repair for Windows could not be run on Windows. The cause was read in the source of notify 9.0.1. The Windows job of the pull request has to show it.
- Merging with `settings-with-all-reviews` (8274f3c7) has text conflicts in `Cargo.toml`, `src/cli.rs`, `tests/config_migrate.rs`, `site/src/data/guides/config.ts` and `site/src/pages/docs/overview.astro`; with `settings-with-review` only in `src/cli.rs`, `tests/config_migrate.rs` and the overview. Keep both sides, with the names of the tools in the same order in the help, the overview and the "Found no" message.
- A conflict that git does not show: the list `OTHERS` in `src/migrate/mod.rs` of those branches names the configs in folders that were not moved. Add `.yamllint`, `.yamllint.yaml`, `.yamllint.yml`, `.markdownlint.jsonc`, `.markdownlint.json`, `.markdownlint.yaml`, `.markdownlint.yml`, `.markdownlintrc`, `.markdownlint-cli2.jsonc` and `.markdownlint-cli2.yaml` to it, otherwise `apps/x/.yamllint` is passed over without a word. The list does not exist on the base of this branch.
- `watch a_burst_of_writes_is_one_or_two_runs` was left alone, as asked.
- `wip-yaml-and-markdown-rules-2` could not be deleted: GitHub access of this session answers a deletion with 403. Nothing is only there but READ-FIRST.md, which is answered above, so it can be deleted.

## For the release notes

- `rasp lint` checks YAML files without another program: files that are not valid YAML and keys that are set twice are errors from the start, 27 more rules can be turned on under `[lint.yaml.rules]`.
- `rasp lint` has the 53 rules of markdownlint, off until `[lint.markdown]` turns them on.
- `rasp config migrate` moves `.yamllint` and the markdownlint configs into `rasp.toml`.
- A project with YAML files can see new errors after the update. `"yaml/syntax" = "off"` and `"yaml/duplicate-keys" = "off"` under `[rules]` turn the two default rules off, the quotes are part of the lines. A file that is broken on purpose, such as a test fixture, can be left out with `exclude` under `[lint.yaml]`. With `--strict`, a YAML file that rasp cannot read, or that is nested more than 250 levels deep, fails the run too.

READY 2a75adfa10e9e2b44e0f7668e262c4c23d78cfdd
