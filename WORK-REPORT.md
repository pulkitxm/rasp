SAFE TO MERGE together with the repairs of this branch. Without them it is not: `lint --fix` would delete Rust imports that other systems need and would change what some Ruby programs do.

# RV71: review of land-71

Base: land-71 at 4b4961e7f, on main at ca7944cbe. The review began on wip-land-71 at 3b8ada48b; land-71 adds to it only the repair of the pipe, which it took from this branch, and its report. main moved on in the meantime (4678f0d3a at the end). It stays out, as the task says.

## Repairs, one commit each

1. **Keep a trait whose methods only conditional code calls**: `rasp lint --fix` removed the import of a trait whose methods are called only under a `cfg` that is off here. Tests in `tests/rust_unchecked.rs`.
2. **Keep an import that only a file for another system reaches**: the same for an import that is used through a file that only another system compiles. Tests in `tests/rust_unchecked.rs`.
3. **Do not wait for a pipe beside the files of a step**: a named pipe beside a cached lint step made `rasp run` wait for ever. Already in land-71 with the same text, so no commit of this branch any more.
4. **Report the same as rubocop-rspec for four kinds of descriptions and arguments**: `PendingWithoutReason`, `SingleArgumentMessageChain`, `DescribedClass`, `ExcessiveDocstringSpacing`. Cases in `crates/rasp-ruby/tests/rspec.txt`, recorded from the real RuboCop.
5. **Keep the code where a correction of rubocop-rspec changes what a test checks**: `SubjectDeclaration`, `ReceiveMessages`, `Dialect`, `DescribedClass`, `ExpectChange`, `PredicateMatcher`, `EmptyExampleGroup`, and `#@x` in descriptions.
6. **Keep the code where a correction of rubocop-sorbet does not run**: `EnforceSignatures`, `ForbidTStruct`, `ForbidTTypeAlias`, `BlockMethodDefinition`, `BuggyObsoleteStrictMemoization`, `ForbidTMust`, `ForbidTCast`, `ForbidTLet`, `ForbidTUnsafe`, `EmptyLineAfterSig`.
7. **End the reading of a deep signature in a comment and of a block in a block**: a deep RBS comment overflowed the stack and ended rasp.
8. **Leave out a correction that changes the text of a heredoc**: `Style/GuardClause` and `Style/IfInsideElse` moved code or a comment into the text, exchanged branches exchanged the texts, and a Layout cop together with another cop indented the text. The result parsed each time, so no check saw it. Two faults of this repair were found by the tests afterwards and have commits of their own: **Keep the text of a heredoc with other than ASCII letters** (it crashed on such a text) and **Let the text of a heredoc inside another move with it** (it refused a correct indentation).
9. **See the names that a regular expression sets as local variables**: `/(?<year>\d+)/ =~ s` sets `year`; a rewritten loop or condition called a method `year`.
10. **Find the here-documents of a line without going through those of the file**: quadratic time in `Layout/SingleLineBlockChain`. No test of its own: the result is the same, only the time differs (24,000 lines took 15 s in a debug build).
11. **Match a text against a regular expression in the generated Ruby programs**: `scripts/ruby-behavior.py` wrote `s =| /b/` for `s =~ /b/`, so no program ever tested it.
12. **Read a script with lone carriage returns as lines**: with `end_of_line = cr`, which the batch lets come from `.editorconfig`, the second run of `rasp fmt` wrote `{" "}` into JSX and so changed the page. Test: `lines_that_end_with_a_carriage_return_add_no_text_to_a_page`.
13. **Say which corrections of a heredoc are left out** and **Say that the first generated programs held no match**: the text for 8 in DIVERGENCES.md and for 11 in PARITY.md.

Each new case ran once without its repair and failed then. 10, 11 and 13 have none. The first case for a loop in 9 passed without the repair too, and was replaced ("Test the names of a regular expression where the text is an argument").

## What was tried, and what held

- **All changed code was read, the recorded data was not**: 470 files, 39,492 new lines. The code of rasp itself, the Dart crate, the scripts, the site, the workflow and the configs in one piece; the Ruby cops in four parts by four helpers, whose findings were repeated here before they were repaired. So the finish line "every changed line" is not reached for these files, which were only compared by program or run as tests: `crates/rasp-ruby/src/config/plugins.yml` and `presets/rubocop-shopify.yml` (equal to the gems), and the recorded cases in `tests/sorbet.txt`, `sorbet_options.txt`, `rspec_options.txt`, `minitest.txt`, `rake.txt`, `shopify.txt` (recorded from the real tools, as the batch says).
- **Ruby corrections keep the program**: generated programs run before and after `lint --fix`, with here-documents, comments, other than ASCII letters, CR LF and names set by regular expressions. Seeds 1, 2, 13 and 14, which showed faults 8 and 9, have none now: 4,141 changed programs of 4,596, 0 differ, no comment lost, nothing changed by a second run. `scripts/ruby-behavior.py`: 5,502 corrected programs of the seeds 25 to 28, now with `=~`, 0 differ.
- **Shell fixes keep the program**: about 5,450 changed random scripts run under bash and dash before and after, 0 differ.
- **Dart comment rules**: 240 random files against `dart analyze` 3.14.4, 489 findings. rasp without the SDK reports the same ones, except in files with a syntax error, where it reports that error.
- **Biome settings**: 120 random setups against Biome 2.6.12; only the carriage return of repair 12 differed.
- **Cached steps**: changed shell, Terraform, Protocol Buffers and C files beside the folder of a step make it run again.
- **`rasp lint --diff`**: names the files without a diff, ends with 2, writes nothing.
- **Files outside of the project**, links and `..`: linted like every other file, never written unasked.
- **Time**: Dart, Terraform, Protocol Buffers, Ruby and Rust files of 1,500 to 6,000 parts take linear time. A shell script with 1,500 unknown variables takes long because of ShellCheck itself, as on main.
- Names of tools or models in the commits of the batch: none. Tests of the batch that check less than before: none.

## Seen and left

- **Text of a project reaches the terminal raw** (an ESC in a file name or a message). main at ca7944cbe does the same, and #1034 on main now holds the central repair with `tests/hostile_project.rs`. Run that test and `tests/honest_options.rs` on the merged tree; neither exists in this batch.
- **A cached lint step stays passed** when a crate beside it that it depends on by path changes, or a file that `inherit_from` names outside of its folder. train-67 reads the whole project and covers both.
- Biome formats a language with `enabled: false` when an override has a `formatter` part, rasp does not. `lineEnding: auto` keeps CR LF in rasp, Biome writes LF on Linux.
- Quadratic time, all in cops that are off by default or in made-up files: `RSpec/ScatteredSetup` (4,000 pairs 19 s in a debug build), `Sorbet/ForbidTLet`, `ForbidTCast` and `ForbidTUnsafe` in one huge array with `AutocorrectToRBS`, chained `.and_return` with the block style of `RSpec/ReturnFromStub`, `Sorbet/EnforceSigilOrder` with 1,000 magic comments, `Lint/UselessAssignment` for one name (as before).
- One correction that would not parse drops all corrections of that cop in the file; they stay reported.
- `RSpec/HookArgument` accepts every receiver, as the gem does. `Sorbet/CallbackConditionalsBinding` and `ForbidTBind` undo each other; rasp leaves the file and warns.

## Merging with main

The branch reviewed-71 of another session already holds this branch up to fef3d4f17. What came after is a paragraph in PARITY.md, better test cases and this report.

main at 6d9502287 (it moves on) conflicts with land-71 in 11 files, and with this branch in the same 11, so these repairs add no conflict: DIVERGENCES.md, `crates/rasp-ruby/src/config/mod.rs`, `config/tests.rs`, `cop.rs`, `languages.astro`, `pipelines.astro`, `src/canonical.rs`, `src/pipeline/cache.rs`, `src/pipeline/mod.rs`, `src/tools/rust.rs`, `src/tools/shell.rs`. The report of land-71 says how to solve most of them. The merged tree must be tested; nothing here says that it is right.

## Checks

All in this container, 4 cores. The code of rasp is the same from fef3d4f17 to the end; after it came only PARITY.md and cases of `keep_code.txt`.

- On 025c63b6f: `cargo test --workspace`, clippy, the check for Windows and macOS. On 6b25d6256: `cargo fmt`, typos, rasp on this repository, the unit tests of rasp, and `keep_code` with the tests of the repaired areas.
- On fef3d4f17: the run without `CI`, the Ruby tests with `CI`, both sets of 30 repeats, the instructions.
- Before the last two commits of repair 8 and before the rebase on land-71: the whole run with `CI=true`. It was not repeated as a whole on the final code; the Ruby tests, the only ones that these commits touch, were.

| Check                                                                                                                                         | Result                                                                                                                            |
| --------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------- |
| whole workspace with the parity tools, `CI=true GITHUB_ACTIONS=true`                                                                          | 9,187 run, 9,185 passed; the two that failed were caused by repair 8, are repaired, and passed with all 437 Ruby tests afterwards |
| the same without `CI` and `GITHUB_ACTIONS`                                                                                                    | 9,187 run in two parts, all passed                                                                                                |
| `cargo test --workspace --no-fail-fast`                                                                                                       | 9,187 passed, 0 failed, 13 ignored (the same as on land-71)                                                                       |
| doc tests                                                                                                                                     | passed                                                                                                                            |
| `--no-default-features --bin rasp`                                                                                                            | 1,131 passed                                                                                                                      |
| `fuzz_fmt` with 400 cases, profile `alone`                                                                                                    | 21 passed                                                                                                                         |
| as a user that is not root: `honest_files.rs`, the other 44 test files that take a permission away, `rasp-write`, `rasp-infra`, `rasp-ci`     | 1,903 run; what failed is explained below                                                                                         |
| 150 tests, the new ones of the batch and of this branch and those with shared cases that changed, 30 times on idle cores                      | 4,500 runs, no failure                                                                                                            |
| the same 30 times beside eight endless loops                                                                                                  | 4,500 runs, no failure (9 rounds before and 21 after a restart of the container)                                                  |
| `cargo fmt --all --check`, `scripts/check-version.sh`, typos, `rasp --deny-warnings` and `rasp fmt --check` on this repository                | passed                                                                                                                            |
| clippy: the workspace, the vendored crates, and `--all-targets -- -D warnings`                                                                | passed                                                                                                                            |
| `scripts/clippy-elsewhere.py` with all targets, for Windows and macOS (it includes what `cargo check --target x86_64-pc-windows-msvc` checks) | passed                                                                                                                            |
| `eval` unit tests, `test_test_parts.py`, `test_clippy_elsewhere.py`, the tests of the app token step                                          | passed                                                                                                                            |
| the site                                                                                                                                      | built, 262 pages                                                                                                                  |

## Instructions, `scripts/bench.py count` against main

Built as in the job "No command gets slower". The limit is 3 %.

| Command          | with GITHUB_ACTIONS=true | without |
| ---------------- | ------------------------ | ------- |
| start            | +0.1%                    | +0.1%   |
| check cold       | +0.1%                    | +0.0%   |
| check warm       | +0.1%                    | +0.0%   |
| fmt cold         | +0.1%                    | -0.6%   |
| fmt warm         | +1.1%                    | +1.0%   |
| fmt rust         | +0.0%                    | +0.1%   |
| lint cold        | +0.0%                    | +0.0%   |
| lint warm        | -1.1%                    | +0.0%   |
| spell cold       | -0.0%                    | +0.0%   |
| spell warm       | -0.0%                    | +0.0%   |
| grep             | +0.0%                    | +0.0%   |
| files            | -0.2%                    | -0.0%   |
| loc              | +0.0%                    | +0.0%   |
| lint             | +0.3%                    | +0.3%   |
| lint one         | +0.1%                    | +0.2%   |
| long line        | +0.0%                    | -0.0%   |
| python lint cold | +0.0%                    | -0.1%   |
| python lint warm | +0.0%                    | +0.0%   |
| python fmt cold  | +0.0%                    | -0.0%   |
| python fmt warm  | +0.0%                    | +0.1%   |
| binary bytes     | +1.2%                    | +1.2%   |

Above or at 1 %: `fmt warm`, because the batch adds fields to the options of the formatter, and those are hashed for each file (seen with callgrind). The binary is larger by the cops of five Ruby gems.

## Every test that failed, and why

- `ruby_parity`: `layout_corrections_match_rubocop_unless_they_change_the_code` and `safe_corrections_match_rubocop`. A real fault, made by the first form of repair 8, which refused to indent a here-document inside another. Repaired, both pass.
- `files_parity`: `fd` was not installed here. Passes with it.
- `ruby_lint_unchecked` (1 test) and `ruby_missing_plugin` (4 tests) in the first run, which was then stopped by hand and cut off 4 more: the plugins of RuboCop, installed for the comparison, were visible to tests that need them missing. Passed after they moved to a folder of their own.
- `a_step_in_a_folder_waits_for_no_pipe_beside_it` against the binary without its repair: as it should.
- `lines_that_end_with_a_carriage_return_add_no_text_to_a_page`: its first form used a text too short to be broken. Corrected before the commit.
- One run without `CI` was ended by the limit of 60 minutes that the profile sets for a third of the suite, because release builds ran beside it. The tests that it did not reach ran as the second part.
- As a user that is not root, 77 of 1,903, none a fault of rasp: `target/tmp` and folders in it belonged to root (32 `daemon` tests, 39 of `terraform_limits`, `tflint` and `tflint_modules`), the certificate file of this container was not readable for lychee (4). All of these passed after that was put right. `rustup_installs_no_toolchain_unless_asked` starts the cargo that built it, which lies in the home of root, and `a_disk_with_little_room_leaves_the_old_or_the_new_text` mounts a disk, which needs root; both pass as root.

## What could not be tried

- macOS and Windows: only read, linted (`scripts/clippy-elsewhere.py`) and checked. The test of the pipe is for Unix only.
- The merged tree with main and the other batches.
- The Sorbet cops beside the real gem in the last review round: the gem did not load there. The recorded cases of the batch and the first round cover them.
- Deleting wip-review-71-fixes: the remote refused it to this session (403). It points at the same commit as review-71-fixes and can be deleted.

FIX READY 6b25d6256b31dcac2c680a6a3e4f3e3b95f4c069
