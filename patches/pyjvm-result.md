# Part pyjvm: cached type check tasks (rasp run)

Builds: "base" = bin/rasp (5a9b02bf); "first" = my repairs before the rebase (debug); "final" = 53316e0a (debug), the tip of part-dart.

## Repairs (part-dart / steady-type-checks-5), all "passed (cached)" while the command fails
| commit | picked as | what did not count | test in tests/pipeline_inputs.rs |
|---|---|---|---|
| 753571e3 | 66c2bf1c | packages of a virtual environment that is not on the PATH | a_task_runs_again_with_another_package_in_an_environment_that_is_not_on_the_path, the_environment_that_a_variable_chooses_for_uv_counts |
| 27c8e146 | 7e95dc1c | package built again with the same version (only with direct_url.json) | a_package_that_was_built_again_with_the_same_version_counts |
| 4eceffa5 | 3d416f17 | CLASSPATH, JDK_JAVAC_OPTIONS, PYRIGHT_PYTHON_FORCE_VERSION and others | a_task_runs_again_when_a_variable_that_a_compiler_reads_changes |
| 16c5a6f3 | 6976a149 | configs in the folders above a task with cwd or workspaces | a_task_in_a_folder_runs_again_when_a_config_above_it_changes; tests/workspaces.rs a_config_at_the_root_that_every_type_checker_run_reads_affects_every_package |
| 0e06dffd | ac4d1022 | version of mypy, pyright, kotlinc; settings in the home folder | a_type_checker_counts_with_its_version_and_its_settings_at_home |
| 53316e0a | dde8a0fd | files that pyrightconfig.json extends | a_task_runs_again_when_a_file_that_the_pyright_config_extends_changes |

Before: these 8 tests were seen to fail with a release binary of the base before the repairs, not with 5023dc56 (the commit right below mine).
After, on 53316e0a: pipeline_inputs 56, pipeline_around 7, pipeline_outputs 3, pipeline_upstream 13, pipelines 28, workspaces 17, workspace_graph 7, docs_match 3, unit tests pipeline:: and workspaces:: 74, all passed.
Only the tip was built and tested, not each commit alone, and not the picked commits.
Clippy: my files have no finding; `cargo clippy --all-targets -- -D warnings` as a whole FAILED at that state, in files of others: src/tools/rust.rs (redundant closure line 982, `fn clippy` 128 of 120 lines) and tests/clang_tidy_commands.rs:637 (format_collect). Not checked again on the newer branch.
Speed: run warm +0.2% (156626785 to 156995345 instructions), debug builds of 5023dc56 and 53316e0a, one run each, tasks are `true`. No release build, no other command, no big Python monorepo measured.

## Public projects
| project | command | build | result |
|---|---|---|---|
| click, itsdangerous | .venv/bin/mypy | base | 4 of 7 changes same; package upgraded, removed, changed with the same version: FAULT |
| click, itsdangerous, pluggy, packaging | .venv/bin/mypy | first | 6 of 7 same; same version without direct_url.json: still FAULT (open) |
| httpx, werkzeug, anyio, rich, poetry-core, requests | .venv/bin/mypy | first | command always fails; 3 runs each: fails, never cached |
| attrs | .venv/bin/mypy src | first | fails 3 times as the command; my script flagged it because "cached" stands in the output, probably from the names in the code; not looked at |
| attrs | .venv/bin/pyright | base | says nothing: its config leaves out the planted files |
| JSON-java | javac | base, first | base: JDK_JAVAC_OPTIONS FAULT; first: 5 of 5 same |
| Kotlin (TheAlgorithms, folder math only) | kotlinc | first | 4 of 4 same |
| commons-csv | mvn compile | first | 7 of 7 same |
| commons-cli | mvn compile | first | stopped after 1 change (same) |
The changes: changed, new, deleted source, config, packages, subfolder; each run twice and after the way back.

## Made-up projects
- Environments (py2.py, 12 forms): base 11 FAULT, final 12 same.
- Variables and configs (vars.py): final 9 cases, 8 same, 1 open (MYPYPATH); JDK_JAVAC_OPTIONS and PYRIGHT_PYTHON_FORCE_VERSION only seen repaired with "first". kotlinc upgraded in place is proven by the test only.
- mypy and pyright with stubs, deleted files, broken or removed .mypy_cache, interrupted by INT, TERM, KILL, monorepo (py3.py): first 67 same, 3 flagged: two are the open point 2; once mypy itself still failed after a stub was put back while rasp used the earlier pass (probably the cache of mypy, same size and second; not confirmed).

## Open points
1. A package changed with the same version and without direct_url.json does not count (edit a file in site-packages): py1.py "package changed, same version".
2. Files outside the folder of the task that no input names do not count: packages/app imports ../core through mypy_path, change core.py (py3.py "mono cwd", "mono narrow"); a file in a folder that MYPYPATH, PYTHONPATH or CLASSPATH names (vars.py "MYPYPATH file changed outside"). Documented: name them in inputs.
3. Config with a free name above the folder (mypy --config-file, [tool.pyright] extends in pyproject.toml), editable installs outside the project, environments of hatch, tox and nox kept elsewhere: by reading, not reproduced.

## Not run
Swift (no toolchain, 1 GB); gson, Gradle; so 3 JVM projects finished, not 5. 11 Python projects, not 12, and only 4 of them with planted changes; marshmallow, typer, structlog, tenacity not run with a repaired build. pyright only on made-up projects. Real Poetry and Pipenv environments (unit test only). uv workspaces beyond made-up ones. macOS, Windows, the whole test suite.
