# land-64: the train land-59 on top of #982

`land-64` holds land-59 at 561e3a780 (its final state, LAND READY in landnotes-59) and train-ci-parts at 4773365a8, the newest state of #982 when I finished. It contains main at 027838e27. main does not hold #982 yet; when it lands as one squash commit, only the content of this branch over train-ci-parts is new.

land-63 did not exist when I finished, so it is not in here. Its session was still changing code. The section "If land-63 lands first" says how the two go together.

## Conflicts, and how both sides stay in force

| File | Why both sides changed it | Now | What proves it |
|---|---|---|---|
| `src/process_tree.rs` | #982 sends a signal only while the number still belongs to a child that rasp has not collected, because a freed number may name a stranger. land-59 repeats the kill of a group on macOS, up to 250 times 1 ms apart, because one kill there can miss a process that is just being forked | The kill is repeated as in land-59, and before every single attempt rasp asks again whether the child is still its own, as in #982. It ends when the kill reports an error (macOS answers EPERM when only ended processes are left) | New test `a_group_is_killed_again_only_until_rasp_lets_go_of_its_number` and the tests of both sides. The repeated kill itself only runs on macOS |
| `crates/rasp-write/src/free.rs` | Both sides repaired the same fault: waits for a free file that end in vain added up to minutes | One counter, the one of #982, with the rest of 10 s that its review added. Two counters would halve the wait twice | All tests of both sides. The two of land-59, `waits_for_file_after_file_never_add_up` and `a_file_that_got_free_after_a_wait_makes_the_next_wait_long_again`, now ask the type that was kept; what they assert is the same |
| `crates/rasp-oxlint/src/walk.rs` and `lint.rs` | A folder that could not be opened was left out in silence. land-59 ended oxlint with an error, the review of #982 names each folder, lints the rest and ends with exit 2 | The form of #982. The error branch of land-59 in `lint.rs` could no longer be reached and is gone | The promise of land-59, that no file is left out in silence and the run fails, is held by `a_folder_that_no_free_file_was_left_for_is_named_and_the_others_are_linted` |
| `site/src/data/guides/check.ts` | Both sides added fields to the sentence about the JSON report | The sentence names the fields of both sides | Compared with `src/output.rs`, which writes all of them |

## Faults found in the review of land-59, repaired here

1. `src/tools/rust/unconfirmed.rs`: a run that was killed after it had made its journal and before the first whole line was in it, or while it removed the journal, left an empty `.rasp-unconfirmed-*.jsonl` in the project for ever. The next fix now removes it. So that this never takes the journal of a run that just starts, a run whose file was removed before it held the lock makes another one. Tests: `a_journal_that_was_cut_before_its_first_trial_is_removed`, `a_journal_that_just_starts_is_never_taken_away`.
2. `crates/rasp-ruby/src/cops/shared/heredoc.rs`: a heredoc line that holds only `\u{20 20}`, several escaped code points in one pair of braces, was not seen as blank. The fix for trailing whitespace then changed what the program prints. Test: a case in `crates/rasp-ruby/tests/keep_code.txt`.

Both fail without their repair and pass with it.

Looked at closely and found right: locales of i18n without a file, `filesFixed` with hard and symbolic links, threads refused to the daemon, `--removed-arg` of clang-tidy, the trial of a spare process, the count of updated files.

## What was tested

A Linux container with 4 cores. Everything ran on the final commit, f707c7a46, unless a row says otherwise.

| Check | Result |
|---|---|
| `cargo fmt --all --check` | clean |
| `cargo clippy --all-targets -- -D warnings`, and the two clippy commands of CI | clean |
| `scripts/clippy-elsewhere.py` (Windows and macOS, all targets, with its stand-in C compiler) | exit 0 |
| `cargo check --all-targets --target x86_64-pc-windows-msvc`, with the same stand-in | exit 0 |
| Whole workspace with the parity tools, as the job in CI runs it | 8957 of 8957 pass, 13 are marked `#[ignore]`. An earlier run, two merges of the base before, had 8955 of 8956; the one failure is in the list below |
| The vendored crates (`rasp-oxc-*`, `rasp-oxlint`) and all doc tests | Doc tests: exit 0. Vendored crates: 182 tests pass, 0 fail. The own tests of `rasp-oxc-config`, `rasp-oxc-language-server`, `rasp-oxc-linter` and `rasp-oxlint` do not compile, because these crates are kept without their development dependencies. That is so in the base too, whose files are the same, so a plain `cargo test --workspace` cannot pass on either; CI leaves these crates out |
| `cargo nextest run --locked --no-default-features --bin rasp` | 1108 of 1108 pass |
| Every new or changed test 30 times on busy cores | 1350 runs, no failure, before the last merge of the base: 32 light ones (960), the 7 of `rust_killed_fix.rs` (210), 6 with the real RuboCop (180). All four cores were busy the whole time, load 8 to 19. The 32 light ones, which hold the changed test of `rasp watch`, ran 30 times again on the final commit: 960 runs, no failure |
| `few_open_files.rs`, `refused_threads.rs`, `numbers_tests` and the tests of `free.rs` and `spare.rs` 30 times as well, because they test the code that was joined | 810 runs, no failure |
| Test names of both sides against this branch | none gone, no `#[ignore]` added. Each test of the source is also in the list that nextest runs, except those for Windows, macOS and coverage |
| Instruction count, `scripts/bench.py count --limit 3`, built as in CI | exit 0. No command needs more than 0.1% more; `lint warm` needs 1.2% less. The base binary was built at f0d11bc57, so the last change of the base counts against this branch. Against the same base an earlier state of this branch had +1.1% for `lint cold` in one run, which did not come back |
| As a user that is not root | 1163 tests: `honest_files.rs`, `daemon.rs`, `watch`, `few_open_files.rs`, `unsaved_fixes.rs`, `rust_killed_fix.rs`, all of `rasp-write` and every other file with a test that takes a permission away. 1162 pass. The other one, `rustup_installs_no_toolchain_unless_asked`, has the path of cargo in `/root` compiled in, which this user may not enter; it takes no permission away and passes as root |
| `python3 -m unittest discover -s eval`, `test_test_parts.py`, `test_clippy_elsewhere.py`, `licenses.py --check`, `test_licenses.py` | all pass, as do `check-version.sh` and the tests of `app-token` |
| rasp on this repository: `--deny-warnings` and `fmt --check` | exit 0 for both |
| Site build | exit 0, 262 pages |

## Every test that failed, and why

| Test | Why |
|---|---|
| `docker::rules::options::tests::the_installed_programs_name_the_same_options` | The `dnf` of this container cannot import its own Python module. With a `dnf` that starts it passes. The session of land-59 saw the same |
| As a normal user, 57 failures in the first rounds: `daemon.rs`, `clang_tidy_sources.rs`, `hard_links.rs`, 2 of `rust_unchecked.rs` | My setup: `target/tmp` belonged to root, the tools were in a folder of root, the certificates were in `/root`. All of them pass since the user has its own folder, tools and certificates, except `rustup_installs_no_toolchain_unless_asked`, see above |
| `a_journal_that_was_cut_before_its_first_trial_is_removed`, `a_journal_that_just_starts_is_never_taken_away`, the new case of `keep_code.txt` | Only when I took the repair out on purpose, to see that they notice it |

One measurement was wrong at first and is not in the table: the two release builds shared a target folder, and cargo answered the second with the binary of the first. Both were then built from their own sources; their checksums differ.

## What could not be tested

- macOS and Windows themselves. On macOS the repeated kill of a group in `src/process_tree.rs` is the one thing that no test here reaches. On Windows a journal that another run removes in the same moment answers "not found" on NTFS, and the run makes another; an old file system answers "access denied", and then the fix is not tried and rasp says so.
- The 13 tests marked `#[ignore]` in both sides, which need Chrome, a live index or hours.
- Packaging (`cargo package`) and the install scripts in their containers: nothing of them changed.

## Pull requests

"Compared" means that each changed line of the branch was looked for in land-59. "By notes" means that I read the verdict of the session that ported the pull request (`TAILS.md` on `landnotes-tails-lint`, `landnotes-tails-watch-lsp` and `landnotes-tails-config`) and checked that the head it compared is still the head, but did not repeat its comparison.

| Pull request | Anything missing? | How I know |
|---|---|---|
| #975 tails-watch-lsp | no | compared, 277 changed lines, all in land-59 |
| #977 tails-lint | no | compared, 734 changed lines, all in land-59 |
| #978 tails-config | no | compared, 1034 changed lines, all in land-59 |
| #873, #884, #901, #908, #937 | no, can be closed | by notes of tails-lint |
| #887 | no, can be closed | by notes of tails-watch-lsp up to 6f3c4f56c. The head is now 11b78964c, one merge of main later. I read that merge: its only own addition is the test `both_forms_of_a_tflint_config_reach_the_terraform_files`, whose behaviour is held by `every_config_of_tflint_is_followed` |
| #927 | no, can be closed | by notes of tails-watch-lsp |
| #257, #812 | nothing that protects code; two unit tests of private helpers of #257 were left out | by notes of tails-config |
| #931 | left out on purpose, each with its reason in the notes. Open for the SQL session: `SELECT a` followed by a last line `GO` still turns the batch separator into an alias | by notes of tails-config |
| #935 | left out on purpose: a second run that waits for the first, the end of a cargo that never ends, taking an edit out of a text saved meanwhile. The notes found no loss of code in any of them | by notes of tails-config |

Follow-up that is not a loss: #931 notes that a SQL file which is not UTF-8 is counted as skipped, while Python and JavaScript end with exit 2.

## If land-63 lands first

I tried the merge with wip-land-63 at 5d4746ce9. Six files conflict. With the resolutions below the merge passes `cargo check --all-targets`. I ran no tests on it, and it is on no branch.

| File | How both sides stay |
|---|---|
| `rasp.toml` | one `exclude` list with the entries of both: `crates/rasp-ruby/tests/keep_code*.txt` and the five folders of `crates/rasp-java/tests` |
| `site/src/data/guides/check.ts`, `spell.ts` | the sentence about exit 2 names both the refused threads and the crashed tool |
| `src/agents/commands.rs` | the form of land-63, in which `check` has no counts. In the branch for `lint` and `spell`, `fixed` is `count("/summary/fixesApplied").as_u64().unwrap_or(0)`, and `files_fixed` is added |
| `src/tools/mod.rs` | the number of fixes is known only when no tool changed files without counting. `add_written_fixes` sets `fixes_applied` only if `files_fixed` is still 0, and then adds the files. `write_fixes` adds its fixes only if `files_fixed == 0` or `fixes_applied > 0`, and counts only files without `written_fixes` |
| `src/watch/depends.rs` | the `Governs::Jvm` arm of land-63, and `.tflint.json` beside `.tflint.hcl` |

LAND READY f707c7a469b3516df7928c904c090b2a7d56e325 027838e27ae8bc674466201be240f37670aabd3b
