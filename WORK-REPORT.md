# Review of the cache, the inputs of a task, workspaces and rasp watch (RCA1)

Read: the eight repairs in this area on `settings-with-review` (de3b7e760), and how a task finds its inputs when a package manager points to another folder. This branch stands on de3b7e760.

## Verdict

Draft, the last checks are running, nothing of this area is open in them. **It can go out with the commits of this branch. Without 00f1e0b7a a `lint` step stays green although something is broken, which 0.1.10 does too.**

**For 0.1.11:** the first finding below (`lint`, `fmt` and `schema` steps stay green although something is broken) is in 0.1.10 too. Its commit, 00f1e0b7a, applies without a conflict to `release-0.1.11` (0e8ef11b4) together with its tests. It was not built there.

## The commits that were reviewed

The hashes of the order are not in the repository any more, because the commits were moved. They were found by their titles on `wip-review-one-settings-file`. To see the tests fail, a program was built with these repairs taken out of `src`: 8 of 8 tests failed, and nothing else in those three test programs except the flaky test named below.

| Commit | What it repairs | Test fails without it | Right? |
| --- | --- | --- | --- |
| 67d718b8 | uv sources and lock file read once | yes: 250, 500, 1,000 packages take 0.14, 0.48, 1.96 s without it and 0.03, 0.03, 0.04 s with it | right, but `override-dependencies` was missing, finding 5 |
| 1daf4403 | licences checked again although package.json is the same | yes, `another_license_of_an_installed_package_is_seen_in_the_next_run` | not whole: `rasp run check` still said cached |
| 276b500f | licences read from any folder | yes, `the_licenses_of_a_project_are_read_from_any_folder` | right |
| 6c80b90b | patched crates and crates of another workspace | yes, `a_crate_of_another_workspace_and_a_patched_crate_count` | not whole: findings 6 and 7, and it read the other workspace again for each crate |
| 66528303 | folders that replace a package | yes, `a_folder_that_replaces_a_package_counts` | not whole: findings 3 and 4 |
| 90327b1f | packages inside a folder that is named | yes, `a_named_folder_counts_with_the_packages_inside_of_it` | right, but the other direction was missing, finding 8 |
| 1bc4864e | rasp watch and turbo.json | yes, `a_turbo_json_reaches_the_scripts_below_it` | right, also tried with the program: turbo.json in the root, script in a package |
| e3fc3db7 | tests for faults that no test noticed | yes, for the faults of this area: `the_source_of_a_package_wins_over_the_one_of_the_root` and `a_folder_that_a_dependency_names_counts_too` fail when the fault is put in | right, but `a_byte_mark_moves_no_finding_in_a_page` compared run times and failed now and then |

## What was wrong and is repaired

One commit for each finding, the serious ones first. Each was shown with a built program: run the task, change one file, run it again. Every new test fails with the program from before. "0.1.10" says what the released program does.

1. **A built-in step stays green after a file beside the project breaks it** (00f1e0b7a, critical, also in 0.1.10). `app/rasp.toml` in a repository, a `lint` step, and a change outside of `app/`: `rasp lint` exits with 1, `rasp run lint` says cached and exits with 0. Shown for a crate behind `path = "../lib"`, a Go module behind `replace`, `extend` of Ruff, `extends` of oxlint, `inherit_from` of RuboCop, an import of a script, the config of Checkstyle, a link to a page, and a local `$schema`; for the `fmt` step with `extend` of Ruff and a shared Prettier config. Only shell, C, Terraform and Protocol Buffers were followed. Tests: `a_step_of_a_project_runs_again_when_a_file_beside_the_project_breaks_it`, `a_lint_step_counts_what_each_language_reads_beside_the_project`.
2. **`rasp run check` keeps the answer about licences** (d9bd33315, high, the rule is not in 0.1.10). Another licence in node_modules, same package.json: cached. Test: `another_license_of_an_installed_package_is_seen_by_the_next_task`.
3. **Replacements of pnpm and by reference** (1f89148e4, high). `overrides` in pnpm-workspace.yaml and `"left": "$left"`: a change in the folder left the task cached, `rasp plan` said cached and `--affected` named nothing. Test: `a_replacement_in_the_pnpm_workspace_or_by_reference_counts`.
4. **A folder that only the root names** (980a21187, high). npm links `"left": "file:./vendor/left"` of the root into a package that asks for `"left": "1"` (tried with npm): cached. Test: `a_folder_that_only_the_root_names_counts_for_every_package_that_uses_it`.
5. **`override-dependencies` of uv** (48c6f712e, high). With a path in the sources of the root (tried with `uv lock`): cached. Test: `a_folder_that_overrides_a_package_of_uv_counts`.
6. **A crate whose workspace is around or beside the one of rasp** (1af49a20a, high). The workspace above the folder of rasp and `package.workspace` were not found: cached. And the manifest was parsed again for each crate: 200, 400, 800 crates took 0.061, 0.185, 0.689 s, now 0.026, 0.033, 0.050 s. Tests: `a_crate_follows_its_own_workspace_wherever_that_is`, `the_crates_of_another_workspace_are_read_in_proportion_to_their_number`.
7. **Every way of Cargo to replace a crate** (e8d237899, high). `[patch]` and `paths` in .cargo/config.toml, `[replace]`, and a patch that only a crate outside of the workspace needs (tried with cargo): cached. Test: `a_patch_in_the_cargo_config_and_one_behind_another_crate_count`.
8. **A folder inside a package that names one outside** (268ec2dfd, high). Cached, for package.json and for uv. Test: `what_a_folder_inside_a_package_names_counts_too`.
9. **A folder behind a symbolic link** (040f5fb01, medium). `rasp run` was right, `--affected` named no package, so CI skipped the tests and rasp watch started nothing. Test: `a_folder_behind_a_link_is_affected_too`.
10. **A flaky test** (6cb87279a). `a_byte_mark_moves_no_finding_in_a_page` compared "24ms" with "25ms".

Findings 3 to 9 in 0.1.10: no folder outside of the workspace counts there, and its docs say so. That is a missing feature there, not a fault that 0.1.11 has to repair.

## Compared after every change

26 projects with a far folder, for npm, pnpm, yarn, Cargo, Go and uv: `rasp run`, `rasp plan` and `rasp workspaces --affected` gave the same packages in all of them but one, which is open below. 24 projects with a built-in step and two more for `fmt`: the step gives the exit code of the direct command in all of them. `rasp watch` was tried with eight projects: it reports the new finding whenever the changed file lies in the watched project.

## Decisions

- A built-in step in a folder of a repository counts every file of its languages in the repository, not only those that are named. It runs again too often rather than too rarely. With 20,000 scripts beside the project a cached `lint` step takes 0.18 s in place of 0.04 s, in a debug build.
- A folder around the workspace (`link:../..`, `path = ".."`, such as `fuzz/` of a crate) still does not count. A test of the branch asks for that, because everything would count otherwise. The docs say it now.

## Still open

- **Files that git ignores.** A `lint` or `schema` step stays cached after a generated file that git ignores has changed, such as a config behind `extends`, an imported script or a local schema. 0.1.10 does the same. The docs name it under "A task hits the cache when it should not", with the way out: name the file in `inputs`. They now say it at the built-in steps too. A repair for the schema step was tried and taken back, because it would take the cache away from those who follow that advice.
- **Files outside of the repository**, such as a second checkout beside it, count for tasks over workspaces but not for built-in steps.
- **rasp watch sees only files in the project.** A config or a page above the project that is no config of rasp is not watched. The docs say that changes outside are ignored.
- **Go before 1.17**: a go.mod that does not list an indirect module, which go.work replaces with a folder. The task stays cached.
- **`[patch]` in a .cargo/config.toml above the workspace** is not read. Cargo reads it.
- **poetry, composer, Gradle, Maven, Bundler, pub and Swift** have no kind of workspace in rasp, so a `run` task does not follow their path dependencies. Name the folder in `inputs`.
- **Many overrides times many packages** in package.json: N of both take 0.16, 0.59, 2.6 s when N doubles. Real projects have few overrides.

## For the release notes

- A `lint`, `fmt` or `schema` step of a project in a folder of a git repository runs again after a change in a file beside the project that it can read. It was shown as cached before.
- Tasks over workspaces also follow folders behind `overrides` in pnpm-workspace.yaml, `$name`, `override-dependencies` of uv, `[patch]` and `paths` in .cargo/config.toml, `[replace]`, `package.workspace`, and folders that only the root package.json names.
- `--affected` finds the packages that use a folder behind a symbolic link.

## Checks

Done and clean: `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `scripts/clippy-elsewhere.py` for Windows and macOS, every test program of this area (caches, pipelines, workspaces, watch, daemon, the unit tests of rasp), the tests about unreadable files without root, and the new growth test. All growth tests pass with an optimised build. 545 of 813 test programs are through without a failure. Still running: the other test programs and the count of instructions.
