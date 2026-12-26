# Two branches on one train (T61)

`land-61` is commit `c1f7ce467` of `train-ci-parts` (#982) with `agents-truthful` (773a93ce3) and `rustfmt-same` (578ca81a6), each as its own merge commit, and four commits with fixes found in review.

- All tests of both branches are there, and all pass on Linux.
- Review found four faults, all fixed with tests.
- Nothing ran on macOS or Windows. The code is only linted for both.
- `train-ci-parts` has moved on since: be3c06901, f0d11bc57 and 4773365a8 are not in `land-61`. A trial merge has no conflict, but it was not tested.

## Conflicts

| Merge | Conflict | Kept |
| --- | --- | --- |
| agents-truthful | `tests/watch/unix.rs` | the form of the base |
| rustfmt-same | none | the newer limits of the base in `.config/nextest.toml` and `.github/workflows/ci.yml` |

Git picks an old common commit for both branches and then reports conflicts that are not real. I merged against the commits that the branches were built on, 63fe9a57b and 8dfe2d047. `tests/watch`, `.config/nextest.toml` and `.github/workflows` do not differ from the base.

## Faults found and fixed

1. **The MCP tool `ci` hid failures.** It cuts the list `failed` of a task at 50 entries and did not say so: 60 broken Swift files showed 50. The answer now has `failed_omitted`, and the docs name it. Test: `mcp_ci_says_how_many_failures_it_left_out`.
2. **A dry run of the MCP tool `lint` lost why a script would not be written.** A script with two names and different rules showed no reason. Test: `a_dry_run_names_a_script_that_would_not_be_written`.
3. **The same dry run lost failures of the first pass.** It took `failed` only from the preview, so a tool that failed only before it was not named. Test: `a_dry_run_keeps_what_failed_before_the_fixes_were_tried`.
4. **`wrap_comments` changed what doc comments show.** Lost line breaks (two spaces at the end of a line), a table in a quote that fell apart, a heading in a list that was split, and text that became a list, a quote or HTML. 13 of the 24 examples in the test changed on `rustfmt-same`. Some of them also changed on the base. Tests: `a_comment_is_kept_when_other_lines_would_change_what_it_shows` and `a_tag_that_opens_a_pre_may_be_wrapped`.

Tests 1 to 3 fail without their fix. The examples of fault 4 were run against the code of the branch.

Fault 4 was found with random doc comments, read by one Markdown parser before and after, and later by two. In 40,000 comments, 299 changed that the base kept. Now 0 to 3 do in each 60,000. What is left:

- rustfmt removes a single space behind a backslash at the end of a line, which makes a line break. rasp does the same, before this train too.
- `/** */` that becomes `///` moves a code block out of its list item, as rustfmt does. The base does this too.
- An unfinished code block can lose an empty last line, and `- [ ]` can be joined with a following `2.`.

## Seen and left as it is

- The preview of Clippy fixes shows only the first round. The description of the tool says so.
- In a folder without write permission a dry run calls a problem fixable, and the real run then says that it could not write.
- A comment such as `//~[msrv,` is rewritten as rustfmt does it. Only comments change.
- The parity test for rustfmt now accepts more kinds of difference, where rasp keeps text that rustfmt changes: a comma or zero in a macro that shows its tokens, a tab in shown text, joined doc blocks, and more reasons to refuse a file. Its limits did not change, and all but the wider reasons have a new test. Those are covered by two tests that the branch extended.

## Names of tests

| | Test functions | Missing in `land-61` |
| --- | --- | --- |
| Base c1f7ce467 | 10,797 | 0 |
| agents-truthful | 10,794 | 0 |
| rustfmt-same | 10,784 | 0 |
| `land-61` | 10,843 | |

46 are new: 41 from the branches and 5 from me. The count reads the source, so it includes tests for other systems.

## What was tested

| Check | Result |
| --- | --- |
| `cargo test --workspace --no-fail-fast` with the real tools, swift-format included | 8,961 passed, 1 failed, 13 ignored; the one that failed passes with a working `dnf` (below) |
| Each of the 46 new tests 30 times, 10 at once on 4 cores, while a build ran | 1,380 of 1,380 passed |
| Three older tests that the branches changed, the same way | 90 of 90 passed |
| As a user that is not root: `tests/honest_files.rs`, 29 other test files that take a permission away, and the unit tests of `rasp` and `rasp-write` | all pass; one needed a second run (below) |
| `cargo fmt --all --check`, Clippy as in CI | pass |
| Clippy for Windows and macOS (`scripts/clippy-elsewhere.py`) | pass |
| Python tests of `eval` and `scripts` | 265 passed |
| Site | builds; 185 of 186 tests pass |
| `scripts/bench.py count` against the base | at most 0.1% more instructions; `fmt rust` 0.8% fewer |

More checks of the formatter:

- 20,413 files of crates, formatted by the old and the new code with three sets of options: no crash, no file newly refused, and a second run changes nothing. 244 results differ. I read those whose code, docs or comments differ and found no change of meaning beyond fault 4.
- The sources of rasp, formatted with two sets of strong options (about 4,070 and 4,515 files changed), still compile. With the first set, the vendored oxc crates were checked without their own tests, which cannot be built here. With the second set those crates were only built as dependencies.

## Tests that failed, and why

| Test | Why |
| --- | --- |
| `a_run_that_is_asked_to_stop_puts_the_files_back`, `the_text_from_before_is_never_lost_when_a_build_that_was_stopped_broke_a_page` | My first full run was started as a background job of a shell, where the interrupt signal is ignored. I stopped that run. Both pass in the full run with normal signals. |
| `the_installed_programs_name_the_same_options` | `dnf` was installed for another Python than the default and could not start. It passes with the right one. It failed in both full runs. |
| `a_project_moved_away_and_replaced_is_not_answered_for_the_old_one` | Only in the run without root: my setup put two folders on different mounts, and a folder cannot be renamed across them. It passes without root on one disk. |
| Site: the audit test in `tooling/audit.test.mjs` | WebKit is not installed here. |
| `html_and_breaks_without_a_meaning_are_wrapped` and my own new tests | While I was writing the fixes. |
| `scripts/clippy-elsewhere.py` | Once because the macOS target was missing, once because the disk was full. Then it passed. |

## Not tested

- No test ran on macOS or Windows. An empty stand-in replaced the C compiler there, so no C code was compiled.
- `cargo check` for Windows did not run on its own. Clippy for the same target covers all targets of all crates except the vendored oxc crates, whose own tests are left out as in CI.
- No CI run was started.

Work in progress was pushed to `wip-land-61`, but the first push came late and not every 20 minutes.

`origin/main` was still at 027838e27 before the push, so nothing had to be merged.

LAND READY fff2d5a067a0be7d8eba33de60b03704d1f074c3 027838e27ae8bc674466201be240f37670aabd3b
