# Work report: sweep-slow (task SWB)

The finish line is reached: each row of the task is repaired or explained below; what was not run here is under "Not tried or not reached". In the runs made here rasp itself stayed below 3 GB, and where a tool of others needs more than 3 GB or runs for minutes, rasp names it.

Sweep: Wide sweep of 2026-12-26 (run 51937996931) on main 027838e. The tests here ran on 4 cores and 16 GB, the size of the runners of the sweep. A peak is the largest single process, as the sweep measures it. "0.1.6" is the release, "sweep build" the binary that the sweep used, "branch" this branch.

## Faults of rasp and their fixes

| Fault                                                                                                                      | Rows                                                                                 | Fix                                                                                                                        | Test                                                                         |
| -------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------- |
| The built-in C formatter kept a full copy of its state for each position of a long table                                   | fmt of ethereum/go-ethereum, lvgl/lvgl, arendst/Tasmota, php/php-src                 | crates/rasp-cfamily: solver.rs, state.rs                                                                                   | tests/tables.rs `a_table_of_macro_calls_needs_little_memory_for_each_call`   |
| tflint ends without its bundled plugin when it cannot load another plugin, and rasp left that process running              | orphan of terraform-example-foundation                                               | src/child.rs, src/child/served.rs, src/tools/terraform.rs                                                                  | tests/tflint_folders.rs `a_plugin_that_tflint_leaves_running_ends_with_it`   |
| RuboCop checked a huge file in the run of all others, where the limit grows with the number of files                       | timeout of rapid7/metasploit-framework                                               | src/tools/rubocop.rs: a file above 1 MiB gets a run of its own, so the documented limit for one file holds for it          | tests/ruby_built_in.rs `a_huge_ruby_file_does_not_end_the_run_of_the_others` |
| rasp kept each finding of the linters twice, with room for up to twice as many, and the text and shown lines of every file | found here on NationalSecurityAgency/ghidra, whose sweep run ended before this point | src/tools/mod.rs `to_diagnostics`                                                                                          | `many_findings_take_no_more_room_than_they_need` in src/tools/mod.rs         |
| Nothing said that a tool of others took minutes or gigabytes; a run that was stopped had printed nothing                   | all timeouts, clippy, clang-tidy and Checkstyle rows                                 | src/child/heavy.rs: a linter or ktlint that still runs after 5 minutes and a tool above 3 GB are each named once on stderr | unit tests in src/child/heavy.rs                                             |

Decision: the finish line asks that rasp says when a tool of others needs more than 10 minutes or 3 GB. A line at the end of the run would not appear when the run is stopped, so the time warning comes at 5 minutes, while the tool still runs. The memory warning of cargo and go comes when they end, because rasp does not watch their memory. There is no option for either.

## Orphan

The process of the sweep was not left by the project of its row. The shard ran Azure/terraform right before, whose quickstart/201-function-app/.tflint.hcl asks for the plugin azurerm. tflint 0.66.0 starts its bundled plugin first, fails on azurerm and exits without ending the first one. The gate ran 0.1.6 there without looking for left processes, so the next command of the shard, `check` of terraform-example-foundation, got it. That project starts no tflint at all on main. Main had the same fault when RASP_TFLINT is set: in 25 of 25 runs of the sweep build on Azure/terraform the plugin was still there after rasp ended, with the branch in 0 of 25.

## Memory rows

Fixed, whole command `fmt --check` here, output identical to the sweep build in each project (compared by checksum):

| Project              | Sweep build    | Branch         |
| -------------------- | -------------- | -------------- |
| ethereum/go-ethereum | 2516 MB, 101 s | 833 MB, 103 s  |
| lvgl/lvgl            | 2327 MB, 427 s | 1146 MB, 415 s |
| php/php-src          | 2659 MB, 120 s | 1660 MB, 135 s |
| arendst/Tasmota      | 2903 MB, 699 s | 1407 MB, 445 s |

The machine was busy with other runs, and not equally, during these, so the seconds only show that nothing grew much.

Files alone: precomputed_ecmult.c 2513 MB and 73 s before, 733 MB and 47 s after; lv_font_source_han_sans_sc_16_cjk.c 2189 MB and 43 s before, 480 MB and 21 s after; timezonedb.h 1399 MB before, 1159 MB after. 9,083 C and C++ files gave the same bytes before and after.

Not a fault of rasp, or in proportion to the input and below 3 GB:

- `cargo clippy` builds the project: plain-app, firecrawl, nx, deno, zed, vaultwarden, ladybird (3.7 GB), meilisearch, goose, hyperswitch (11 GB, rustc on diesel), helix (4.8 GB, the C compiler on a generated grammar). rasp now names cargo when it passes 3 GB.
- my-tv and akka-core: the JVM of Checkstyle, on my-tv for the generated Ysp.java.
- termux-packages (build-package.sh) and clashctl (install.sh): the data flow analysis of ShellCheck.
- googletest: clang-tidy, 3511 MB for googlemock/test/gmock_all_test.cc; rasp prints "warning: clang-tidy needs more than 3 GB of memory here" (seen here).
- KeePassDX: clang-tidy on aestab.c and tablegen.c, stopped at 4096 MiB and both named.
- googleapis: rasp links 7558 proto files of 77 MB as one module and needs 2.1 to 2.35 GB, linear (43 MB of text need 0.9 GB).
- ruoyi-vue-pro and sql-server-samples: SQL files of about 3 MB, several parsed at once, at most 2.2 GB.

## Lost clang-tidy findings

All of them are false findings of 0.1.6 or, in PowerToys, findings of a file at the limit. Main is right since 15a9328 (#929), which reads a header as the language of the sources that include it, and 027838e (#971), which searches the project for headers when there is no compile_commands.json. Each project was linted here with 0.1.6 and the branch, for reactos, dotnet/runtime and PowerToys only files that the sweep named, and the lost lines were compared with the source:

- CocoaLumberjack: Objective-C headers read as C. valkey, netdata, bazel, serenity: headers that 0.1.6 did not find or read alone; what follows such an error (branch-clone, infinite-loop, signed-bitwise on stream operators, unused variables, redundant declarations) came from the broken parse.
- Proton: the C++ headers of the Steam SDK read as C. reactos (24 files looked at), dotnet/runtime (5), PowerToys (2 headers): C++ headers read as C.
- Tasmota (20 files looked at): C++ headers of Arduino libraries read as C, such as LinkedList.h and NeoPixelBus. Where a header still cannot be read, main reports other errors for it, on other lines.
- PowerToys, 1,133,345 narrowing conversions: rnnoise_data_little.c, a table of 30 MB. clang-tidy needs about the limit of 120 s and 3.9 GB for it, so one run reports it and the next names it as unchecked. This row is explained from the results of the sweep, which hold both outcomes, and was not run again here.

## Timeouts

- rapid7/metasploit-framework: a fault of rasp in part, repaired. RuboCop needs quadratic time for lib/rex/post/meterpreter/extensions/stdapi/railgun/def/windows/api_constants.rb (2.4 MB, 38,209 lines): 1.8 s for 1,250 lines, 4.2 s for 2,500, 13.0 s for 5,000, more than 11 minutes of processor time for all. It ran with the other 8,194 files of its batch, whose limit is 120 s for each file, so nothing stopped it. RuboCop alone took 17 minutes on the same files, and rasp 23 minutes before the fix, both on a busy machine. On the branch lint takes 171 s on a quiet machine with an empty RuboCop cache, names that file and checks all others. Lint now exits with 2 there, as it does for any file at a limit; `[limits]` raises it.
- T8RIN/ImageToolbox, `fmt --check`: ktlint. rasp keeps three JVMs busy for 367 of 374 seconds here. A file that changes is formatted a second time, to see that the result is stable, so ktlint runs about twice over 4,312 files. HelpRepositoryImpl.kt (299 kB) alone passes the limit of 120 s and is named. The runner of the sweep was slower than the 600 seconds.
- ggml-org/llama.cpp: clang-tidy, 1,135 s of processor time over 2,519 runs for 1,857 files; the whole command takes 289 s here and 241 s with 0.1.6, both with some load.
- hoppscotch, tuist, dbt, opencode, fuel-core: `cargo clippy` builds the projects. Without their crates rasp needs 4, 142, 23, 17 and 1 s for lint. With the crates, hoppscotch was still building after 900 s here, and rasp printed "warning: clippy has run for 5 minutes on 105 files and is not done yet".
- TelegramMessenger/Telegram-Android: Checkstyle, about 40 s for each MB in the 94 largest files and linear in their size (0.13 MB 4.6 s, 0.5 MB 16 s, 1.08 MB 44 s, 3.03 MB 122 s). The whole lint takes about 725 s here on a quiet machine, with 2,025 s of run time of Checkstyle in three JVMs at once. rasp printed "warning: checkstyle or pmd has run for 5 minutes on 2,581 files and is not done yet" and named TLRPC.java and ChatActivity.java, which pass 120 s.
- NationalSecurityAgency/ghidra: Checkstyle on 15,939 Java files of 104 MB, 1,350 s of run time in three JVMs at once, and clang-tidy 490 s in 498 runs. The whole lint took 410 s here on a quiet machine. Its 4.57 million findings made rasp itself need 3,568 MB; with the branch it needs 2,600 and 2,604 MB in two runs, in proportion to the number of findings, for the same output of 1.9 GB.
- rust-lang/rust was not run here: `cargo clippy` builds the compiler, and 0.1.6 did not finish it in the sweep either.
- Checkstyle, clang-tidy and ktlint already run in as many processes at once as `total_memory` allows, so there is no idle time to save in these rows. Dealing the ktlint files out more evenly was tried and taken back: 388 s with it and 375 s without on a quiet machine.

## Tools that failed

- KeePassDX: see the memory rows.
- radare2: clang-tidy alone, without rasp, was not done with the bugprone checks of arc-opc.c after 100 s of processor time, where it was stopped. With its own profile on it needed 215 s, spread over all checks (bugprone-sizeof-expression 14 %, bugprone-suspicious-string-compare 9 %). The file includes the table arc-tbl.h of 1.2 MB, and the five headers of the row are read through it. rasp stops each at 120 s and names it.
- milvus: clang-tidy 23.1.7 crashes in its parser (ParseLambdaExpression, exit 139) without rasp too, on BitmapIndexReaderTest.cpp, NgramIndexReaderTest.cpp and TextIndexArtifactTest.cpp.
- realm-swift: bugprone-pointer-arithmetic-on-polymorphic-object crashes on Realm/RLMClassInfo.mm; rasp runs the other checks and says so.
- turborepo, download failed: the fixture go/nocache of crates/turborepo-trace-testkit names cloud.acme.test, a host that does not exist.
- Gate errors: 0.1.6 passed the time limit in lint of tuist, Telegram-Android and rust, and the memory limit of the gate in QloApps (12,494 MB) and codex (12,317 MB). There is nothing to compare with.

## Checks

- cargo fmt --all --check; cargo clippy --all-targets -- -D warnings; scripts/clippy-elsewhere.py (Windows and macOS). A plain cargo check for x86_64-pc-windows-msvc stops in this container at the build script of psm, which needs the assembler of Microsoft; the script of the project stands in for it.
- Each new test ran 30 times beside other builds: 30 of 30 for all.
- The four tests of repaired faults were seen to fail without their fix and to pass with it. The two unit tests of src/child/heavy.rs test new code.
- `scripts/bench.py count`, both sides built as in the job "No command gets slower", against main ca7944c: between -1.2 % (lint warm) and +0.1 % (fmt warm) for all commands, binary +0.0 %.
- `cargo test --workspace --no-fail-fast`: 8,955 passed, 97 failed, all for tools of this container: the deadcode tests need knip 6.56.2 and vulture 2.16, which were missing, grep_parity had ripgrep 14.1.0 for 16.0.0, fmt_js_unformatted Prettier 3.10.2 for 3.10.3, and oxlint_parity and ruff_parity need oxlint 1.98.0 and ruff 0.17.7. With the versions of .github/actions/parity-tools installed, each of the 97 passes. The parity tests for clang-format, clang-tidy, ktlint, tflint and RuboCop were run with the pinned tools too.
- As a user that is not root: honest_files (26), ci_linters, fmt_unchecked, hostile_trees, java_closed_files, ruby_built_in, scoped_files, sql_dialects, daemon, watch, replace and linked of rasp-write and buf_folders of rasp-infra all pass. That user got a copy of the Rust toolchain.
- `rasp --deny-warnings` on this repository finds nothing.

## Tests that failed on the way

- a_huge_ruby_file_does_not_end_the_run_of_the_others, the test of the tflint plugin, the table test and many_findings_take_no_more_room_than_they_need: on purpose, without their fixes.
- The 97 tests above, for missing or older tools.
- ruby_parity (3 tests): RuboCop had been installed without the pinned rubocop-ast, rubocop-performance and standard-custom. They pass with these.
- oxlint_parity `help` and `help_short`: the binary had another name than `oxlint`, which its help shows.
- As the other user: all 32 tests of daemon, because target/tmp belonged to root, and three tests of watch, because cargo lay in the closed home of root. They pass with a folder that can be written and a copy of cargo.

## Not tried or not reached

- macOS and Windows runs: only clippy for both.
- rust-lang/rust, the memory rows of the cargo projects, and the lints of tuist, dbt, opencode and fuel-core with their crates were explained from the sweep and from runs without crates.
- Commands above 10 minutes that remain: `cargo clippy` on the large Rust projects, and Checkstyle on Telegram-Android (about 12 minutes here). rasp names the tool after 5 minutes in each.
- How `rasp fmt` with an installed RuboCop treats a huge Ruby file was not looked at. No row of the sweep shows it.
- The branch wip-sweep-slow could not be deleted: the server refused it with 403 in this session. It holds only commits that are in sweep-slow (its tip is 6a9c037), so it can go.

## Entries for eval/wide.toml

eval/wide-new-sweep-slow.toml has 94 entries, checked against the results of the sweep. Every row of this task is matched by one, except the rows that are repaired: the fmt memory of go-ethereum, lvgl, Tasmota and php-src, the timeout of metasploit-framework and the orphan. An entry under a comment `# replaces` takes the place of one in eval/wide.toml with a lower count. The entry for RuboCop on metasploit-framework is for the next sweep, where lint ends and names the file at the limit.

FIX READY 6a9c037dec31beed472463239b982e336d5ed7f0
