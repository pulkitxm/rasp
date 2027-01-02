# Work report: YML2, YAML and Markdown rules, second part

## Base

Built on `one-settings-file-and-more-rules` at 5a9b02bf. The 18 commits of yaml-lint and markdown-lint are on top of it, in that order and apart, then the 7 commits of this task.

## What was wrong and what changed

- **Wording.** The new messages of markdown-lint-next are in the commit that checks YAML files, the two lists of what is missing are in the commit of the docs pages. No commit holds the old words: 15 old texts were looked for in every commit, none was found.
- **Schema commands.** `schema check` and `schema tables` built the schema of every YAML and Markdown rule. They now build it only for a config that names the table. `rasp schema` prints the same as before.
- **Rules that are off.** With both default YAML rules off, every YAML file was still read and parsed. Now no file is read.
- **Cost per YAML file.** The search for words in a path was prepared again each time, the name was worked out twice, and rule levels were looked up in a tree for every node.
- **`rasp lint` with a full cache.** The names of all files went into two sets in every run, taken apart folder by folder, to leave out excluded files. They are now hashed as they are.
- **Windows.** `another_folder_in_the_place_of_a_known_one_is_noticed` failed because of a handle of our own, not because of the virus scanner. The notify crate closes its folder handles on its own thread some time after a watcher is dropped, and Windows does not rename a folder while a handle below it is open. A listener now takes every folder back before it goes, and notify answers that only when the handle is closed. The old test is unchanged, a new one moves a folder 50 times right after a listener is gone.
- **Found by the comparison.** MD003 took `### #import and #include` for a closed heading. MD020 and MD038 named a column that was off. A YAML flow list at the margin was reported on every line, and a missing `---` was named at the value and not at the start of the line. All repaired, with recorded texts of the official programs as tests.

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
| schema check | +5.3% | +0.3% |
| schema tables | +18.3% | +0.5% |
| lint warm | +4.5% | +2.8% |
| lint cold | | -1.5% |
| lint | | -3.3% |
| fmt warm | | -6.4% |
| fmt rust | | -8.8% |

Every other command is between -9.8% and +0.9%. The program has 200,468,984 bytes, the base 199,063,712 (+0.7%). `lint warm` is the one closest to the limit: 112 of its files are YAML, which the base does not look at.

## Comparison with the official programs

35 public repositories, 5,233 Markdown and 3,206 YAML files, settings moved with `rasp config migrate`.

- markdownlint 0.42.2, the version that the docs page names, with three configs: 131,443 findings are the same, 7 only there, 8 only in rasp with every rule at its defaults; 438,109, 19 and 25 with a strict config; 382,596, 13 and 24 with a third one.
- markdownlint 0.40.0 with the defaults: 131,434 the same, 19 only there, 19 only in rasp before the repairs above. With the strict config rasp names about 1,000 places more than 0.40.0 (MD022, MD052, MD054), and 0.42.2 names them as well: the rules changed between the two versions.
- yamllint with `extends: default`: 97,462 findings are the same, 6 only there, 6 only in rasp, in the files that both can read. 16 files are templates or hold an alias that is not YAML, and rasp names them as skipped. 37 files are an error in yamllint alone, because it reads YAML 1.1.
- Each difference that is left is named on the docs page, under "What is different". Three bullets are new on the Markdown page and two on the YAML page, and three that were there say more than before.
- Messages: 802 messages of rasp (51 kinds) against 739 of yamllint (74 kinds), from the 3,206 files and 47 settings on the recorded texts. None is equal, and none is similar at 0.75 or more. yamllint was only run, its source and docs were not opened.

## Tests

- `cargo fmt --all --check`, and `cargo clippy --all-targets -- -D warnings` for each of the 25 commits alone: fine.
- `scripts/clippy-elsewhere.py`: every target for Windows and macOS is fine. A plain `cargo check` for Windows stops in this container at the C code of `psm`, the script exists for that.
- `cargo test --workspace`: 945 test programs, run one by one. 16 of them failed at first, because knip, vulture, ripgrep, ruff, oxlint and Prettier were missing or had another version. With the versions of `scripts/install-parity-tools.sh` all 16 pass.
- honest_languages with the official Dart 3.14.4: passes.
- 48 test programs that take a permission away, and the unit tests, as a user that is not root: all pass but `rustup_installs_no_toolchain_unless_asked` in rust_unchecked, which starts the cargo of the build, and that one is in the home of root here. It passes as root.
- The docs examples pass, `rasp schema` equals `schema/rasp.schema.json`, the site builds.

## Open

- The repair for Windows could not be run on Windows. The cause was read in the source of notify 9.0.1. The Windows job of the pull request has to show it.
- `watch a_burst_of_writes_is_one_or_two_runs` was left alone, as asked.

## For the release notes

- `rasp lint` checks YAML files without another program: files that are not valid YAML and keys that are set twice are errors from the start, 27 more rules can be turned on under `[lint.yaml.rules]`.
- `rasp lint` has the 53 rules of markdownlint, off until `[lint.markdown]` turns them on.
- `rasp config migrate` moves `.yamllint` and the markdownlint configs into `rasp.toml`.
- A project with YAML files can see new errors after the update. `yaml/syntax = "off"` and `yaml/duplicate-keys = "off"` under `[rules]` turn the two default rules off.
