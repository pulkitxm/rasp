# Review of the cache, the inputs of a task, workspaces and rasp watch (RCA1)

Read: the eight repairs in this area on `settings-with-review` (de3b7e760), and how a task finds its inputs when a package manager points to another folder. This branch stands on de3b7e760.

## Verdict

**It can go out with the commits of this branch. Without 00f1e0b7a and a2682aca9 it cannot, because a `lint`, `fmt` or `schema` step says cached and green after a shared config, crate, module or script beside the project broke it. 0.1.10 does the same.**

**For 0.1.11:** finding 1 is in 0.1.10 too. 00f1e0b7a applies without a conflict to `release-0.1.11` (0e8ef11b4). Take it only together with a2682aca9: on its own it makes a `fmt` step over packages run again in all of them after a change in any JSON or TOML file. Neither was built on that branch.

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

One commit for each finding, the serious ones first. Each was shown with a built program: run the task, change one file, run it again. The new tests fail with the program from before, see the checks. "0.1.10" says what the released program does.

1. **A built-in step stays green after a file beside the project breaks it** (00f1e0b7a, critical, also in 0.1.10). `app/rasp.toml` in a repository, a `lint` step, and a change outside of `app/`: `rasp lint` exits with 1, `rasp run lint` says cached and exits with 0. Shown for a crate behind `path = "../lib"`, a Go module behind `replace`, `extend` of Ruff, `extends` of oxlint, `inherit_from` of RuboCop, an import of a script, the config of Checkstyle, a link to a page, and a local `$schema`; for the `fmt` step with `extend` of Ruff and a shared Prettier config. Only shell, C, Terraform and Protocol Buffers were followed. Tests: `a_step_of_a_project_runs_again_when_a_file_beside_the_project_breaks_it`, `a_lint_step_counts_what_each_language_reads_beside_the_project`.
   **Repaired again in a2682aca9**, because the first repair was too wide and too narrow. Too wide: in a repository with `workspaces = true`, one changed translation file ran the `fmt` step of every package again, and a new file anywhere ran the `lint` step of every page again. Too narrow: a config ending in `.jsonc`, a project with only CSS, an import of `.prettierrc.mjs`, a config that git ignores, a config outside of a repository, and `.cargo/config.toml` above the project were still missed. Now a step follows the files that a config names, one after the other, wherever they lie, and looks whether the files exist that a page links to. Tests: `a_config_counts_every_file_that_it_names_wherever_that_lies`, `a_config_follows_the_configs_that_it_names_and_ends_in_a_circle`, `packages_stay_cached_when_a_file_changes_that_none_of_them_reads`, `a_page_counts_whether_the_files_beside_the_project_that_it_links_to_exist`.
   **And in a19d0fb64** for a Node script without an ending: `a_script_without_an_ending_counts_the_scripts_beside_the_project`.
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

- A `lint` step of a project in a folder of a repository counts every script, crate, module or page of its languages in the repository, not only those that are imported. It runs again too often rather than too rarely. With 20,000 scripts beside the project a cached step takes 0.13 s in place of 0.04 s, in a debug build.
- Settings are searched for names of files, not understood. A name that is no file costs one look at the disk, and a file that is named but not read makes the step run once more.
- A folder around the workspace (`link:../..`, `path = ".."`, such as `fuzz/` of a crate) still does not count. A test of the branch asks for that, because everything would count otherwise. The docs say it now.

## Still open

- **Files that git ignores.** A `lint` or `schema` step stays cached after a generated script, schema or page that git ignores has changed. A config that is named counts now. 0.1.10 does the same. The docs name it, with the way out: name the file in `inputs`. A repair for the schema step was tried and taken back, because it would take the cache away from those who follow that advice.
- **Files outside of the repository**, such as a crate in a second checkout beside it, count for tasks over workspaces and as configs, but not for the code that a `lint` step reads.
- **rasp watch sees only files in the project.** A config outside that a config in the project names starts no run. The docs say it now.
- **Any new file directly in a folder above the project** runs a `lint` step over pages again. That was so before this branch.
- **Go before 1.17**: a go.mod that does not list an indirect module, which go.work replaces with a folder. The task stays cached.
- **`[patch]` in a .cargo/config.toml above the workspace** is not read. Cargo reads it.
- **poetry, composer, Gradle, Maven, Bundler, pub and Swift** have no kind of workspace in rasp, so a `run` task does not follow their path dependencies. Name the folder in `inputs`.
- **Many overrides times many packages** in package.json: N of both take 0.16, 0.59, 2.6 s when N doubles. Real projects have few overrides.

- **A test of de3b7e760 fails without this branch too**: `every_skill_is_short_and_named_after_its_folder`, because `plugin/skills/rasp-config/SKILL.md` has 455 words and 449 are allowed. It is not of this area and was left alone.

## The notes of the second reader

Each point of READ-FIRST.md was tried with a program first. 1, 2, 3 and 4 were true and are repaired. 5 is true for Node scripts and repaired; for shell scripts ShellCheck does not read the other file, so nothing can be stale. 6 was true for configs and is repaired; code outside of a repository is open, see above. 7 was measured, see the decisions: 20,000 files cost 0.09 s, no further change. 11 is in the docs. 8, 9, 10 and 12 are about the release branch and were not looked at. The file is deleted, as it asks.

## For the release notes

- A `lint`, `fmt` or `schema` step runs again after a change in a file that it reads outside of its folder: a shared config behind `extends`, and in a git repository also crates, modules, scripts, pages and schemas beside the project. It was shown as cached before.
- Tasks over workspaces also follow folders behind `overrides` in pnpm-workspace.yaml, `$name`, `override-dependencies` of uv, `[patch]` and `paths` in .cargo/config.toml, `[replace]`, `package.workspace`, and folders that only the root package.json names.
- `--affected` finds the packages that use a folder behind a symbolic link.

## Checks

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and `scripts/clippy-elsewhere.py` (Windows and macOS, all targets) are clean. Plain `cargo check` for Windows stops in a C library here, because this machine has no compiler of Microsoft; the script does the same check without it.
- The whole suite of the package rasp-cli: 812 of 813 test programs pass, with the tools of `scripts/install-parity-tools.sh`. The one that fails is the one about the skill, see above. That run was before a2682aca9 and a19d0fb64. After them all 54 test programs that have tasks, pipelines or a plan in them ran again, with the unit tests of rasp, caches, workspaces, watch and daemon: all pass but the same one.
- **Not run:** the tests of the other crates in `crates/`. The build ran out of memory here. This branch changes no file in them.
- The commits up to 6cb87279a build one by one.
- Without root: `honest_files`, `unreadable_configs`, `scoped_files`, `pipeline_inputs` and `pipeline_around` pass. In `pipeline_upstream` one test, older than this branch, writes to `/tmp/notes`, which belonged to root here. `hostile_trees` did not finish in the time given; as root it passes.
- Instructions, `scripts/bench.py count` against de3b7e760: between -4.8% and +0.6% for every command, `run warm` +0.1%, `plan` +0.2%, size of the program +0.0%. Both programs were built with 16 codegen units for the package rasp-cli instead of the one that CI uses, because that build was stopped for lack of memory three times.
- Growth, with an optimised build: all 7 tests pass. The five that are not about workspaces ran before a2682aca9. The new one fails with de3b7e760: 47 million more instructions, then 425 million more for three times the crates; now 5.9 and 17.5 million.
- Every new test fails with the program from before its repair, but for two that were not tried one by one: `a_folder_that_only_the_root_names_counts_for_every_package_that_uses_it` and `a_script_without_an_ending_counts_the_scripts_beside_the_project`. For both the same case was shown with the program from before.

READY a19d0fb64c6bbf7820f7a7f4aa057810d464ffa3
