# Caches of rasp and states that were there only during a run

Branch `cache-honest`, on top of f9594ca8e (`watch-unseen-states`).

## The cause and the rule

Every faulty cache compared its inputs before and after a run and stored the answer when both looks were equal. A config that was absent, there while the tool ran, and absent again is equal to itself. So is a file that held another text for a while. The wrong answer was then repeated by every later run, until something else changed.

The rule now: an answer is stored only when the inputs are equal **and** nothing shows that they were different in between. When in doubt, nothing is stored; the next run asks the tool again.

What shows it:

- `Quiet` (`src/cache/quiet.rs`) looks at a set of places, existing or not, before a tool starts. On Linux it listens to the folders (inotify), so an unrelated file in the same folder does no harm. Elsewhere, or when listening is refused, it compares the times of the files and folders.
- `Later` (same file) asks afterwards whether a place changed since a moment: the time of the last status change of a file, and the time of the folder for a name that is absent. It serves runs that take less time than a listener costs, and inputs that are known only after the run.
- `Scene` (`src/pipeline/scene.rs`) does the same for the files and folders of a pipeline task, where the set of names is open.

The moment is the coarse clock of the kernel on Linux, the same clock that dates files, so a write of the same size within one tick after the look counts as a change. Elsewhere 16 ms are added.

## All caches

"Transient" means: could a file, config, ignore file or tool that changed only during the run end in a stored wrong answer on f9594ca8e?

| Cache | Key | Read | Transient on the base | Now |
| --- | --- | --- | --- | --- |
| Linters that are separate programs (`src/tools/lint_cache.rs`) | text of the file, options, version and stamp of the tool, text of every config that applies, files that the file reads | before the tool starts | **yes** (F1, the known fault) | fixed |
| clang-tidy (`src/tools/cfamily.rs`) | text, compile command, configs, every header, the files that include a header | before the tool starts | **yes** (F2) | fixed |
| Formatters that are separate programs, rustfmt, mago, clang-format (`src/fmt/external_cache.rs`) | text, tool, options, configs | before the formatter starts | **yes** (F3) | fixed |
| Config of oxlint written in JavaScript (`src/oxlint/config.rs`) | texts of the config and of every file that it loaded, lockfiles, runtime | after the config ran | **yes** (F4) | fixed |
| Whole runs (`src/memory.rs`) | stamps of all files and folders, configs around the project, index of git | before and after the run | **yes** (F5), for configs above the project | fixed |
| Daemon (`src/daemon`) | stamps and names of the whole tree, ignore files above it | swept before and after the shadow run | **yes** (F6), for ignore files above the project | fixed |
| Tasks of `rasp run` and `rasp ci` (`src/pipeline/cache.rs`) | digest of every input, command, `rasp.toml`, variables, keys of the tasks before it | before and after the task | **yes** (F7) | fixed |
| Setup tasks (`src/pipeline/setup.rs`) | as above, and size and time of what they create | before and after the task | **yes** (F7) | fixed |
| Audit of pages (`src/audit/store.rs`) | page, every file and address that Chrome asked for, settings, tool | digests after the measurement | **yes** (F8), for a file moved away and back and for a name that was absent | fixed |
| Spelling (`src/spell.rs`) | text of the file, config and its path | the config was read once to apply it and once for the key | **yes** (F9) | fixed |
| ruff, one file (`crates/rasp-ruff`) | stamp of the file, settings, which imported modules are part of the project | the modules were looked up apart from ruff | **yes** (F10) | fixed |
| Result recorded for a commit, `rasp ci --record` (`src/ci/record.rs`) | tree of the commit, pipeline, version | git status before and after | **yes** (F11) | fixed |
| Rules inside rasp for `rasp check`, i18n | text of the file, settings that rasp itself parsed | the text that is judged is the text that is hashed | no | unchanged |
| Built-in formatters (biome, oxc, ruff and others) | text, parsed options | the options come from the parsed config, not from a second look | no | unchanged |
| `ResultCache` itself (`src/cache.rs`) | digest of the text; a stamp only stands for a text once it is 2 seconds old | with each file | no; a write of the same size within one tick is read again | unchanged |
| Deadcode | keeps no answers on disk; only the memory of whole runs covers it | | no | unchanged |
| Managed tools (`src/tools/managed.rs`, `install.rs`) | name, version, checksum of the archive | the checksum is taken of the bytes that are unpacked, then the folder is renamed into place | no | unchanged |
| JSON schemas that were downloaded | address, time | the answer is the text that was read | no | unchanged |
| Target folder of cargo in the cache | cargo's own | | cargo decides | unchanged |

Variables of the environment belong to the process, so they cannot change during a run.

## Faults, before and after

All tests are in `tests/cache_honest` unless another file is named. They do not depend on chance: a fake tool, or rasp itself in a debug build, stops at a named point until the test lets it go on. "Before" was measured by running the same tests on f9594ca8e, with only the stops added to it.

| Fault | What happens during the run | Before: the next runs | After | Test |
| --- | --- | --- | --- | --- |
| F1 | `.shellcheckrc` comes and goes; a file that a script reads comes and goes | repeat a finding that no file explains | ask the tool again | `linters::a_config_that_was_there_only_during_the_run_is_forgotten`, `linters::a_file_that_another_one_reads_was_there_only_during_the_run` |
| F2 | `.clang-tidy` or a header comes and goes; a header or the file itself holds another text | repeat the finding | ask again | the 4 tests `clang_tidy::*_is_forgotten` |
| F3 | `.editorconfig` comes and goes, or changes for good | call the file unformatted, or formatted the old way | format again | `formatters::a_config_that_was_there_only_during_the_run_is_forgotten`, `formatters::a_config_that_changed_for_good_during_the_run_is_seen_by_the_next_one`; units in `external_cache.rs` for rustfmt, clang-format, mago |
| F4 | a file that `oxlint.config.ts` loads holds another text | lint with a config that no longer exists | load the config again | `oxlint_config::a_file_that_the_config_loads_held_another_text_only_during_the_run` |
| F5 | a config above the project comes and goes | "no problems" for a file with a problem | run again | `whole_runs::a_config_above_the_project_that_was_there_only_during_the_run_is_forgotten` |
| F6 | `.gitignore` above the project comes and goes during the run in the background | the daemon answers without the files that were hidden | the answer is dropped and asked for again | `daemon::server::tests::an_answer_is_not_kept_when_a_folder_above_had_rules_for_a_moment` |
| F7 | an input holds another text, comes and goes, or is away; `rasp.toml` holds other settings; an output of an earlier task changes, for good or for a while | a failing task is shown as cached and passed, in CI too | the task runs again, and rasp says which file it was | the 6 tests `pipelines::*` that end in `forgotten` or `runs_again` |
| F8 | a file of a page is moved away and back, or a name that was absent is there for a while | reuse the wrong scores | measure again | `audit::store::tests::a_page_that_was_another_one_for_a_moment_is_in_doubt` |
| F9 | `_typos.toml` goes away between the two looks of rasp | "no problems" for a typo | the run stores nothing | `spelling::a_config_that_was_gone_before_its_name_was_noted_is_forgotten` |
| F10 | a module `shop.py` is there only while imports are sorted | `ruff/I001` for sorted imports | the file is linted again | `modules::a_module_that_was_there_only_while_imports_were_sorted_is_forgotten` |
| F11 | a tracked file, `rasp.toml` or an untracked file is another one for a while | the commit is recorded on GitHub as passed | "this result is not recorded: tea.txt was not the same all through the run" | `tests/ci_record.rs`, `a_pass_over_files_that_were_others_for_a_while_is_not_recorded` |

On the base 18 of the 26 tests in `tests/cache_honest` fail, and the new one in `tests/ci_record.rs`. For F7 I took the check of the new message out of the base copy, to see that the wrong answer itself is repeated: it is, in all 6. The 8 that pass on the base are the ordinary runs, and two cases that the base handled already (text of a shellcheck config, text on stdin).

F6 and F8 are tested where the daemon and the audit decide about storing, not through a whole run. The test of F6 fails on the base. For F8 I asked `changed_since` of the base about a page that was moved away and back, and about a file that came and went: it saw neither.

A file that is written again with the same size within one tick: `cache::quiet::tests::a_change_in_the_tick_of_the_clock_of_the_first_look_is_in_doubt` and `a_file_that_held_another_text_is_noticed`.

## Numbers

`scripts/bench.py count --limit 1`, set up as in the job "No command gets slower", base f9594ca8e against the branch:

```
command                     base            head   change
start                    2144892         2147751    +0.1%
check cold              35635244        35648640    +0.0%
check warm              16381066        16386763    +0.0%
fmt cold               358335939       358478836    +0.0%
fmt warm                32160661        32147901    -0.0%
fmt rust                33753977        34000725    +0.7%
lint cold              172697317       173423539    +0.4%
lint warm               57030770        57004693    -0.0%
spell cold             309045304       309259282    +0.1%
spell warm             208891906       209019995    +0.1%
grep                    12101907        12105113    +0.0%
files                   14476521        14452436    -0.2%
loc                     22271655        22273975    +0.0%
lint                   150122857       150096797    -0.0%
lint one                 4343341         4342519    -0.0%
long line              159241449       159241447    -0.0%
python lint cold       574273891       574508464    +0.0%
python lint warm        20423994        20425746    +0.0%
python fmt cold        704733212       704975412    +0.0%
python fmt warm         15557571        15559632    +0.0%
binary bytes           163048992       163354008    +0.2%
```

The first version needed 16.5% more for "fmt rust" and 2.6% more for "lint cold". Three things brought it down: the maps of `Quiet` compare whole names instead of the parts of each path, the lookup of the rustfmt settings that makes the key also gives the places to watch, and the times that the first look noted anyway show what happened before it. The binary was built from a3d7f1b, the commit before the last one. The last one changes a condition that is compiled only for systems other than Linux, and a wait in a test.

A second run after an ordinary first one: the test `what_an_ordinary_run_found_is_taken_from_the_cache` (linters, formatters, clang-tidy), `a_config_of_an_ordinary_run_is_taken_from_the_cache`, `what_an_ordinary_run_found_is_remembered`, `what_an_ordinary_task_leaves_and_takes_away_keeps_its_answer`, each with a tool that counts its calls. I also ran both binaries twice over 115 files of this repository plus a Dockerfile, a C, a Kotlin and a shell file, and listed with strace every program that was started:

| | base, run 1 | base, run 2 | branch, run 1 | branch, run 2 |
| --- | --- | --- | --- | --- |
| `lint --no-fix` | cargo, clang-tidy, 2 java, lychee, 2 shellcheck | cargo, java, shellcheck | the same | the same as base, run 2 |
| `fmt --check` | 2 java, 4 shfmt | java | the same | the same as base, run 2 |

Time of a repeated run, 15 runs each, taking turns, on a busy machine, median: lint 180 ms and 182 ms, fmt 51 ms and 48 ms.

## Decisions

- A task that itself creates and deletes a file that its inputs match, and that git does not ignore, is not cached any more. rasp names the file: "X is not cached: files it reads changed during the run (path)". A line in `.gitignore` or a `!pattern` in the inputs solves it. `rasp ci --record` refuses in the same way. Temporary names of editors, `sed -i` and rasp do not count.
- On Linux, a file that a task writes again exactly once with the text it had does not stop the task from being cached: no other text was there to be read.
- Only the outputs of the task itself are left out of the check. An output of an earlier task counts as an input.
- A folder that may not be listened to (`/home` without read permission, a network folder) is judged by its times. The other folders are still listened to. My first version gave up listening altogether; the run without root showed that this let a config that came and went pass.
- A lint of a Rust package without a lockfile lets cargo write `Cargo.lock` and takes it away afterwards. A pipeline must not take this for a doubt, or such a task would never be cached. The rasp inside the task now tells the pipeline through a file (`RASP_PASSING_FILE`, `src/cache/passing.rs`) which files it took away, and a file counts as harmless only when it came and went exactly as often as was told. `tests/honest_lint_real.rs`, `a_pipeline_remembers_a_clean_run_and_none_that_waits_in_any_format`, found this. It is one changed line in `src/tools/rust.rs`.
- Results are kept without starting a thread pool of their own. My first version did start one, and `rasp fmt` then ignored the limit of 64 threads and crashed where no thread can be started. `tests/refused_threads.rs` and `tests/fmt_nesting.rs` found this.
- NOTES.md was forbidden on the branch, so these decisions are here.

## Checks

On the last commit, 259c955:

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo check --all-targets --target x86_64-pc-windows-msvc`: clean. The same check for `aarch64-apple-darwin` is clean too. Both cross checks used stand-ins for the C compiler, because the container has none for these systems.
- The 1293 unit tests of rasp-cli and the test files cache_honest, ci, ci_record, daemon, fmt_cache, fmt_nesting, fmt_second_run, fmt_stable, honest_lint_real, pipelines, refused_threads and startup: all pass.

On a3d7f1b, the commit before it:

- `cargo test --workspace --no-fail-fast`: 8947 tests pass, 1 fails, 13 are ignored by the repository itself. The one is `the_fast_commands_do_not_load_the_formatters_and_the_linters` in `tests/startup.rs`: `rasp loc` touched 251 memory pages more than `rasp --version`, and the limit is 249. **This limit was as tight before**: over 40 runs each of a debug build, `loc` touches 193 more in the median on the branch and 201 on the base, and the worst single run was 259 and 249. The test takes the best of three. It passed 170 of 170 times afterwards, 150 of them under load, and 150 of 150 on the base. It can fail by chance on a busy machine.
- As a user that is not root: honest_files, lint_locked_folder, hostile_trees, scoped_files, java_closed_files, fmt_unchecked, ci_linters, proto_bare_system, left_files_fail, mcp_unread, unchecked_files, ci_unchecked, cache_clean_together, cache_honest, ci_record, daemon and ruby_built_in pass, and so do the units of the caches and the daemon. cache_honest and the units ran again on the last commit. The tests of rasp-write passed on 4087da2; that crate did not change after it.
- Two of the 70 tests of rust_unchecked fail without root, both because of this container: `rustup_installs_no_toolchain_unless_asked` needs the toolchain under /root, and `a_finding_in_included_documentation_is_shown_with_its_crate` needs the certificates that are under /root. As root they pass.

## What could not be tested

- **macOS and Windows.** Nothing ran there. In place of that I built a copy with the listener switched off, with the moment set back by 16 ms and with the notes of rasp's own changes switched on, as on these systems, and ran the units of the caches, daemon, audit store, spelling and pipelines and the files cache_honest, ci, ci_record, daemon, fmt_cache, fmt_second_run, fmt_stable, honest_lint_real and pipelines. What fails there is only what the tests themselves expect of Linux alone: 3 units in `quiet.rs`, 2 tests in `pipelines.rs` and 1 in `ci_record.rs`. In each of them this copy keeps less, never more. This found two mistakes, both corrected: a change in the very moment of the look counted as none, and a test used a project that was younger than 16 ms.
- The clocks and file systems of these systems themselves: times of NTFS, APFS and network folders.
- A whole `rasp audit` with a browser that measures a page while its files change. The decision to store is tested, not the run.
- A real daemon whose shadow run meets such a change. The decision to keep the answer is tested.
- Comparisons with the original tools whose `RASP_PARITY_*` variable was not set compare nothing and still pass: actionlint, buf, checkstyle, go, gofmt, google-java-format, ktlint, lychee, mago, pmd, rubocop, nightly rustfmt, sqruff, swiftlint, swift-format, terraform, tflint.
- CUDA files were linted only as root, because clang-tidy could not be downloaded for the other user.

## For landing

The base f9594ca8e is not in `main` as a commit; its work seems to have landed as #982 (2a97034). A plain merge of this branch into that `main` therefore conflicts in 68 files, 52 of which the base alone brings. The commits of this branch alone, put onto `main` with f9594ca8e as merge base (`git rebase --onto origin/main f9594ca8e`), conflict in one file, `crates/rasp-write/src/lib.rs`. I only computed that merge; the result was neither built nor tested, and the branch is on the base that the task named.

## Limits

- **Without file events** (macOS, Windows, inotify refused or its queue full) a folder tells only that something changed. A new name in a folder explains a change only when it is newer than the last change of that folder before the run. When another program leaves such a new file in the same folder, within 16 ms of the moment the config went, or later in the same run, the config that came and went is not seen. rasp's own changes are told apart, because it notes them.
- There, a pipeline task that writes an input again with the same text is not cached.
- A project with more than 20,000 folders is judged by times in pipeline tasks.
- A change through another hard link outside the watched folders shows in the time of the file, not as an event. The times are always compared too.
- File systems whose server sets the times can date a change before the look.
- A file held open and written for the whole task, whose text was different only in the middle of that one write, looks like one write.
- Files that a setup task created are trusted by size and time, as before.
- Audit: the digest of an address on another server is taken after the measurement. A server cannot be asked what it sent before.
- The version of a tool is known by path, size and time of change. A tool that is replaced between two runs with all three equal is not seen. During a run it is.

FIX READY 259c9552c95665cb3250c9b895682bac571015b8
