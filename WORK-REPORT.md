# Work report: sweep-slow (task SWB)

Sweep: Wide sweep of 2026-12-26 (run 51937996931) on main 027838e. The tests here ran on 4 cores and 16 GB, the size of the runners of the sweep. A peak is the largest single process, as the sweep measures it. "0.1.6" is the release, "sweep build" the binary that the sweep used, "branch" this branch.

## Faults of rasp and their fixes

| Fault | Rows | Fix | Test |
| --- | --- | --- | --- |
| The built-in C formatter kept a full copy of its state for each position of a long table | fmt of ethereum/go-ethereum, lvgl/lvgl, arendst/Tasmota, php/php-src | crates/rasp-cfamily: solver.rs, state.rs | tests/tables.rs `a_table_of_macro_calls_needs_little_memory_for_each_call` |
| tflint ends without its bundled plugin when it cannot load another plugin, and rasp left that process running | orphan of terraform-example-foundation | src/child.rs, src/child/served.rs, src/tools/terraform.rs | tests/tflint_folders.rs `a_plugin_that_tflint_leaves_running_ends_with_it` |
| Nothing said that a tool of others took minutes or gigabytes; a run that was stopped had printed nothing | all timeouts, clippy, clang-tidy and Checkstyle rows | src/child/heavy.rs: a linter or ktlint that still runs after 5 minutes and a tool above 3 GB are each named once on stderr | unit tests in src/child/heavy.rs |

Decision: the finish line asks that rasp says when a tool of others needs more than 10 minutes or 3 GB. A line at the end of the run would not appear when the run is stopped, so the time warning comes at 5 minutes, while the tool still runs. The memory warning of cargo and go comes when they end, because rasp does not watch their memory. There is no option for either.

## Orphan

The process of the sweep was not left by the project of its row. The shard ran Azure/terraform right before, whose quickstart/201-function-app/.tflint.hcl asks for the plugin azurerm. tflint 0.66.0 starts its bundled plugin first, fails on azurerm and exits without ending the first one. The gate ran 0.1.6 there without looking for left processes, so the next command of the shard, `check` of terraform-example-foundation, got it. That project starts no tflint at all on main. Main had the same fault when RASP_TFLINT is set: in 25 of 25 runs of the sweep build on Azure/terraform the plugin was still there after rasp ended, with the branch in 0 of 25.

## Memory rows

Fixed, whole command `fmt --check` here, output identical to the sweep build in each project (compared by checksum):

| Project | Sweep build | Branch |
| --- | --- | --- |
| ethereum/go-ethereum | 2516 MB, 101 s | 833 MB, 103 s |
| lvgl/lvgl | 2327 MB, 427 s | 1146 MB, 415 s |
| php/php-src | 2659 MB, 120 s | 1660 MB, 135 s |

The machine was busy with other runs during these, so the seconds only show that nothing grew much.

Files alone: precomputed_ecmult.c 2513 MB and 73 s before, 733 MB and 47 s after; lv_font_source_han_sans_sc_16_cjk.c 2189 MB and 43 s before, 480 MB and 21 s after; timezonedb.h 1399 MB before, 1159 MB after. 9,083 C and C++ files gave the same bytes before and after.

Not a fault of rasp, or in proportion to the input and below 3 GB:

- `cargo clippy` builds the project: plain-app, firecrawl, nx, deno, zed, vaultwarden, ladybird (3.7 GB), meilisearch, goose, hyperswitch (11 GB, rustc on diesel), helix (4.8 GB, the C compiler on a generated grammar). rasp now names cargo when it passes 3 GB.
- my-tv and akka-core: the JVM of Checkstyle, on my-tv for the generated Ysp.java.
- termux-packages (build-package.sh) and clashctl (install.sh): the data flow analysis of ShellCheck.
- googletest: clang-tidy, 3511 MB for googlemock/test/gmock_all_test.cc; rasp prints "warning: clang-tidy needs more than 3 GB of memory here" (seen here).
- KeePassDX: clang-tidy on aestab.c and tablegen.c, stopped at 4096 MiB and both named.
- googleapis: rasp links 7558 proto files of 77 MB as one module and needs 2.1 to 2.35 GB, linear (43 MB of text need 0.9 GB).
- ruoyi-vue-pro and sql-server-samples: SQL files of about 3 MB, several parsed at once, at most 2.2 GB.
