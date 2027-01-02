# Work report: agents use rasp (AGT)

Branch `agents-use-rasp`, based on `one-settings-file-and-more-rules` at 5a9b02bf. 23 commits, each one clear step.

## Method

rasp from the base ran on 40 public projects it had never seen, with only the skills, `--help` and the MCP server as a guide: click, flask, requests, httpx, typer, django-rest-framework, express, axios, got, chalk, zustand, swr, pinia, react-i18next, svelte-hmr, vite-plugin-react, changesets, docusaurus, starlight, gin, cobra, bubbletea, fd, ripgrep, mini-redis, json, cJSON, hiredis, gson, okio, Alamofire, sinatra, Slim, terraform-aws-vpc, dart http, minima, n, nvm, ohmyzsh and a plain HTML site. kubernetes (32,134 files) served as the huge project.

- On 38 projects (nvm and ohmyzsh only had the first look): import of the CI, format, lint, check, config and hook migration, `init --local-ci`, `init --agents`, `init --ci github`, `tasks`, `plan`, deployments, and ten MCP calls next to the command each stands for. Errors and warnings of `check` and `lint` were equal in the server and the command on all 38.
- 92 MCP calls with wrong arguments on click. 12 kinds of calls cancelled after 80 ms on docusaurus: the server answered a ping in at most 0.01 s, the next call worked. A cancelled `lint` with `fix` finishes its writes before the next call starts.
- Five calls at once on axios, three of them writing, twice: the result is byte for byte that of the same calls one after another. Seven read-only calls at once gave equal answers.
- A made-up deployment on express: plan, refusals, deployment, failed check, way back, as an agent and through MCP.
- Bad and good commits and a push through the installed git hooks on click.

## What was wrong and is repaired

Skills and setup

1. `rasp init --agents` did not know the skills of 0.1.9 and 0.1.10 and left them as they were with "already configured, nothing changed". After an update to 0.2.0 agents would have read texts about settings that moved. The six files are known now, and `scripts/bump-version.sh` records the files of each new version.
2. The same command was silent about any file that differs from its own. It names the file now and says how to get the current one.
3. The setup skill ran `rasp fmt` before the fixes. In 9 of 38 projects files were left unformatted. In the new order 34 of 38 pass `rasp fmt --check`; the other four (Alamofire, hiredis, httpx, okio) hold only files that rasp cannot format.
4. The first look of that skill printed up to 1.8 MB. It uses `-q` and `-l` now. The CI skill names `rasp run ci --quiet`, which prints one line for each task.
5. The rasp skill sent ids of `[[custom]]` rules to the wrong command, and the CI skill was wrong about what the commit hook runs.
6. The `setup-rasp` prompt of the MCP server contradicted the setup skill.
7. The text at the start of an agent's work said that edited files are checked. The hooks run only `rasp check`, not lint or format, and the text says so.

Commands

8. `rasp fmt` and `rasp check --fix` undid each other on `.hbs` and `.handlebars` files without end.
9. `rasp explain` did not know ids that rasp itself prints, such as `hadolint/DL3008`, `typos`, `custom/...`, `oxlint/TS/18007` and `ruff/invalid-syntax`. All 365 ids that `check`, `lint` and `spell` printed on the 38 projects were asked for: with the first commit 363 had an answer, the last two are in tests/rule_ids.rs now.
10. The fmt task of `rasp ci` printed whole diffs of Python files and every other file twice. django-rest-framework: 2,015,674 bytes before, 140,472 after the first of two commits. Python files with invalid syntax are now listed as not checked.
11. When a deployment's `env_file` was not ignored by git, `rasp deploy` said "commit or stash" that file, which holds secrets. It now says to ignore it and never to commit it.
12. A deployment in a repository without a branch main did not say how to name the right one.
13. The plan of a deployment told an agent to start what it may not start.
14. `rasp init --local-ci` exited with 1 without a reason when no job of the CI can run here.

MCP server

15. `explain`, tool and prompt, did not know the ids of `lint`, `spell` and custom rules.
16. `deadcode`, `i18n_check`, `i18n_missing`, and with `changed: true` or excluded files also `check`, `lint`, `spell` and `format`, answered as for a clean project when they had looked at nothing. `note` says why.
17. `skipped` was described as left out on purpose, although it also names files that should have been checked. Each entry carries `byDesign`.
18. `skipped` and `left_out` were cut at 50 without a word, `failed` and `left_alone` never. All stop at 50 and `<list>_omitted` counts the rest.
19. `unsafe_fix` was in no schema, so `fixable: true` after `fix: true` invited another call. Wrong `jobs` were answered with a locale as the example.
20. `deploy` ignored `rollback` next to `dry_run` and returned the wrong plan.
21. `i18n_missing` returned 168 KB on kubernetes. It stops at about 40 KB.
22. An empty path stood for the whole project, also for `fix` and `format`, which write.

## Tests and measurements

- The whole workspace: 940 test programs, 12,559 tests passed, 32 ignored (they ask for a long run, valgrind or a live page). They ran three at a time, each in the folder of its package, as `cargo test` starts them one after another and would have needed hours here. The comparison tools came from `scripts/install-parity-tools.sh` at the versions of the CI, except swift-format, SwiftLint, dnf, Go, mago, lychee, RuboCop and tokei, which were not installed from there, so comparisons with these eight prove nothing here. `cargo test --workspace --doc`: 37 runs, green.
- One program failed at first, `kept_files_lists`, and was right to: see Decisions. After the repair it and `check_fix_spaces` are green (18 and 5 tests).
- 44 test programs that take a permission away, `honest_files` (30 tests) and `mcp_unread` (13) among them, ran again as a user that is not root, all green.
- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings` are clean.
- Windows: `cargo check --target x86_64-pc-windows-msvc` cannot run here, because the C compiler of this machine cannot assemble the crate psm for Windows. Instead `scripts/clippy-elsewhere.py`, as in the CI, ran for that target over all targets and is clean. macOS was not checked.
- New tests are in agents, rule_ids, mcp_unread, pipelines, deploy, i18n, ci_hooks, check_fix_spaces and in the program itself (the setup prompt).
- `scripts/bench.py count`, built as in the job "No command gets slower": all 31 commands within 0.1 % of the base, at most +0.1 % (`check cold`, 37,355,949 to 37,394,766 instructions, and `lint one`). The binary grows from 199,063,712 to 199,110,680 bytes.
- The five tests of `hard_inputs` that count instructions, with the optimized build: green.

## Decisions

- `rasp explain` of an id of another linter still exits with 2, as tests/rule_ids.rs asks; only the message is new. The MCP tool answers such an id as a success, because an agent can use the pointer.
- `rasp deploy --dry-run` still exits with 0 for an agent that may not deploy, as tests/deploy.rs asks.
- A released version's skills are recorded when `scripts/bump-version.sh` runs. If the version of 0.2.0 was already set without this change, run the script once more with the same version, or the skills of 0.2.0 stay unknown to 0.2.1.
- `tests/kept_files_lists.rs` proved that a page about a licence is fixed with a missing last newline, also for a `.hbs` file. `rasp fmt` takes that newline away again, so this one case proves the same with trailing blanks now. The other three cases are as they were.
- The two commits about `rasp explain` stay apart, as the second came from the measurement after the first.

## Still open

- The branch `wip-agents-use-rasp` could not be deleted: this environment answers the deletion with HTTP 403. It points to the same commit as `agents-use-rasp` and can go.
- `rasp lint` on the whole of kubernetes, or on its `cmd` folder, takes more than 50 seconds offline, so an MCP client may give up. The server sends no progress. Smaller paths answer in seconds.
- ShellCheck, run by `rasp lint` on the scripts of nvm, took 9 GB of memory and more than 2.5 minutes. Not in this area.
- `rasp lint` prints every finding, 1.2 MB on okio. `-q` is the short form; a limit for terminals would be a new feature.

## For the release notes

- `rasp init --agents` brings the skills of 0.1.9 and 0.1.10 up to date, and names a file it keeps.
- `rasp ci` lists each unformatted file once and no longer prints the diffs of Python files. Set `args = ["--diff"]` on the task to get them back.
- `rasp explain` prints the rules of `[[custom]]` and points to the right place for every other id.
- The MCP server says when it looked at nothing, counts what it left out of each list and explains the id of every finding.
- `rasp deploy` never suggests to commit the file with the secrets.
- `rasp check` no longer asks for a last newline in Handlebars files, which `rasp fmt` removes.

READY 1c8085eea395cef43d5c8780c6d16af9b6bf4d6d
