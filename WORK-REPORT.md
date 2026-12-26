# Speed and memory on huge projects (BIG)

Branch `huge-projects`, based on origin/main ca7944c (holds #982, #1007 and #1017).

The commands in the tables below were run cold (empty rasp cache) and warm on large public projects, with `perf` and callgrind. The costs that could go without a change of any output were removed. After every change the output, the messages and the exit code of the old and the new binary were compared byte for byte, with only the time that rasp prints put aside.

Machine: 4 shared cores, 15 GB, no swap. Wall times move by about 20% between runs, so differences below that are not claimed. Both rasp binaries of the tables were built without LTO, a little slower than the shipped one.

## Projects

| Project | Commit |
|---|---|
| torvalds/linux | a79543c10b2022bbe6bc557a4c2f945f3b959e9e |
| llvm/llvm-project | 09b24912ae90fc9679e87da8b630a62849fd106d |
| elastic/kibana | 51887d586acc2fae9f9b287d1d123877bf8a54ba |
| DefinitelyTyped/DefinitelyTyped | a690570ae7a9786bed6cab227f50fecb0122f7d0 |
| home-assistant/core | c26edc244068513f78242386c0f7981dc6224428 |
| rust-lang/rust | d35aa810853fd34f288ca1356a569bbc0b742961 |
| kubernetes/kubernetes | 83ac48fc3a61a6e5a05246f1b1f73147d353c33c |
| NixOS/nixpkgs | e6d7c48cb1f7a96ab92344d4af337f89c9db448c |
| rails/rails | 441e8b786d16dd09cb334e0470d857f3121eb710 |

## Before and after

Wall time and peak memory, against main at 2a97034. Output is the same in every row where the old binary finished. The section "Last comparison" repeats the main ones against main at ca7944c.

| Command | Project | Before | After |
|---|---|---|---|
| deadcode | kibana | 117.6 s, 2460 MB | 15.5 s, 1840 MB |
| deadcode | DefinitelyTyped | 86.3 s, 1171 MB | 5.5 s, 823 MB |
| deadcode | core | 6.6 to 7.5 s | 2.1 s, 626 MB |
| deadcode | llvm-project | 1.22 s, 96 MB | 0.73 s, 105 MB |
| deadcode | linux, rust, kubernetes, nixpkgs, rails | 0.28, 1.03, 0.10, 1.17, 0.06 s | 0.28, 1.08, 0.09, 1.05, 0.05 s (no difference) |
| spell, 3,012 named files | core | 40.8 s, 10.3 GB | 0.36 s, 106 MB |
| spell, 2,512 named files | linux | 27.1 s, 7.6 GB | 0.71 s, 102 MB |
| spell, 3,012 named files | rust | 21.9 s, 6.4 GB | 0.26 s, 69 MB |
| spell, 1,512 named files | rails | 9.7 s, 2.8 GB | 0.24 s, 49 MB |
| spell, 3,012 named files | kibana, nixpkgs | killed by the kernel above 13 GB | 0.87 s, 77 MB and 0.58 s, 52 MB |
| spell, 912 named files | kibana, nixpkgs | 15.3 s, 4.8 GB and 18.4 s, 4.5 GB | 0.17 s, 70 MB and 0.09 s, 46 MB |
| lint, cold | kubernetes | 1183 s | 983 s (both ran at the same time) |
| lint, cold | the 230 shell scripts of kubernetes | 205 s | 62.6 s |
| lint, cold and warm | rust | 21.9 s and 14.7 s | 16.4 s and 7.1 s |
| lint, cold and warm | kibana | 33.6 s and 9 s | 25.9 s and 9 s |
| lint, cold and warm | nixpkgs | 24.7 s and 9.0 s | 23.2 s and 6.7 s |
| fmt --check, cold and warm | kibana | 13.0 s and 4.0 s | 12.7 s and 2.7 s |
| fmt --check, warm | nixpkgs | 1.63 s | 1.33 s |
| doctor, warm | kibana | 49.5 s, 3549 MB | 40.4 s, 3535 MB |
| i18n check, cold | kibana | 7.9 s, 2332 MB | 6.8 s, 1864 MB |
| i18n check, cold | core | 2.8 s, 1134 MB | 2.2 s, 929 MB |

Commands with no change, base binary:

| Project | files | loc | check cold and warm |
|---|---|---|---|
| linux | 0.08 s, 28 MB | 1.35 s, 156 MB | 1.06 s, 281 MB and 0.28 s, 122 MB |
| llvm-project | | | 2.22 s, 535 MB and 0.61 s, 273 MB |
| kibana | 0.20 s, 25 MB | 1.57 s, 134 MB | 3.19 s, 392 MB and 0.56 s, 183 MB |

`schema validate` 1.2 to 3.8 s, `plan` 2.8 to 11.9 s, `workspaces` under 1 s, `env` and `tasks` under 0.3 s on all of them.

## The largest costs of each command, and what happened to them

- **deadcode**: (1) every file against the prefix of every workspace, workspaces times files; (2) each bare import resolved again for each file; (3) the same patterns compiled again for each workspace. All three removed. What is left is reading and parsing.
- **spell with many names** (what a pre-commit hook does): one set of typos settings and ignore rules for each name, so time and memory grew with the number of names times the size of the settings. Now one for each settings file. On a whole project the costs are the word scanner, the dictionary and the splitting of words; not changed.
- **fmt**: (1) about 35 questions to the file system in each folder for settings files, 1.46 million in kibana; (2) a real path for each file, 1.56 million link reads; (3) file sizes read one by one. (1) is one listing per folder now, (2) is only done for Markdown, (3) uses all cores. Cold, the JavaScript formatter itself is 62%.
- **lint**: (1) real paths of all Rust files once for each cargo workspace, now once; (2) shellcheck, which got one folder at a time and left cores idle; (3) walks of the whole project for clang-tidy and Protocol Buffers on one core, twice, now once on all cores. What is left is `go vet`, `cargo` and shellcheck themselves.
- **doctor**: the React rules (30 of 40 s), then fingerprints and the line count, which ran on one core and now use all.
- **i18n check**: reading the scripts, writing the cache, sorting the uses. Each use kept its own copy of the path of its file; one copy for each file now.
- **files, grep, loc, check**: walking, reading and matching. Nothing found that could go.

Growth that was not linear: deadcode (workspaces times files) and spell (named files times settings). Both are gone. fmt, lint, check and loc grow in line with 1,000 to 8,000 named files. The C formatter grows in line with the size of a file, from 0.2 to 2.5 MB.

## Compared with other tools, same files

Idle machine. Best of 3, or mean of 5 for the first six rows.

| Work | rasp | Other tool |
|---|---|---|
| find `*.c`, linux / kibana | 0.08 / 0.20 s | fd 10.5.2: 0.07 / 0.18 s |
| `grep -c the`, linux / kibana | 0.45 / 1.14 s | ripgrep 16.0.0: 0.42 / 1.10 s |
| loc, linux / kibana | 1.35 / 1.57 s | tokei 15.0.0: 2.46 / 3.41 s |
| lint, 11,361 Python files of core | 1.36 s, 175 MB | ruff 0.17.7: 1.08 s, 93 MB |
| fmt --check, the same | 0.87 s, 89 MB | ruff: 0.58 s, 44 MB |
| spell, the same | 0.75 s, 130 MB | typos 1.53.0: 1.63 s, 47 MB |
| lint, 15,364 TypeScript files of kibana | 0.64 s, 116 MB | oxlint 1.98.0: 0.41 s, 93 MB |
| fmt --check, 2,978 TypeScript files of kibana | 0.60 s, 84 MB | Prettier 3.10.3: 25.2 s, 248 MB |

rasp is behind ruff and oxlint by 0.2 to 0.3 s. It runs more than one linter on each file, so the work is not quite the same.

## Last comparison

Both binaries built as the job "No command gets slower" builds them, base ca7944c. The first run of a new binary, so the results cache is empty; the disk cache is warm. Output, messages and exit code are the same in every row.

| Command | Project | Before | After |
|---|---|---|---|
| deadcode | kibana | 66.0 s, 2459 MB | 13.8 s, 1842 MB |
| deadcode | core | 6.6 s, 692 MB | 2.0 s, 626 MB |
| fmt --check | kibana | 14.8 s | 10.3 s |
| fmt --check | nixpkgs | 4.7 s | 3.0 s |
| fmt --check | rust | 17.3 s, 614 MB | 14.1 s, 560 MB |
| lint | rust | 37.7 s | 16.7 s |
| lint | nixpkgs | 19.6 s | 14.7 s |
| lint | kibana | 24.6 s | 20.3 s |
| doctor | kibana | 39.4 s, 3546 MB | 31.9 s, 3590 MB |
| doctor | core | 8.6 s, 396 MB | 7.3 s, 182 MB |
| i18n check | kibana | 7.1 s, 2331 MB | 5.7 s, 2029 MB |

Also the same output, with times too close to claim a difference: spell on core, rails, rust, kibana and nixpkgs; fmt and lint on rails; deadcode on rails, rust and nixpkgs; fmt on core.

`scripts/bench.py count --limit 3` passes: fmt warm needs 13.8% fewer instructions, and the largest rise is 1.7% (python fmt warm). A first count had python fmt warm at 3.0%, because each file was asked twice whether it is Python; that is repaired.

## Choices

- A refused thread must not stop a run. A first version of the parallel steps crashed when the system gave no thread, and `tests/refused_threads.rs` caught it. All new parallel steps now go through `engine::spread`, or test first whether threads can start, and else work one by one. `deadcode` used the shared thread pool before and still does.
- A folder with over 512 entries is asked for each settings file by name as before, because listing it would cost more.
- Main (#1017) stopped dropping repeated `unreachable_code` items in Python `deadcode` on the lines that this branch changes. The merged code keeps that behaviour.

## Known differences and what is left

- rasp formats C at about half the speed of clang-format 23.1.8: 44.9 s against 24.3 s of processor time on `fs` of the kernel (2,216 files, 50 MB). The cost is spread over the whole formatter, the largest function has 6%, so no single thing could be taken out.
- `fmt --check` and `lint` of the whole kernel, cold, did not end within 277 s and were stopped, so their output was not compared. fmt spends the time in the C formatter (peak 2.3 GB when stopped), lint in clang-tidy.
- `doctor` on kibana still needs 3.6 GB, and `i18n check` 2 GB. deadcode on kibana needs 1.8 GB.
- Ruby results are not cached when a RuboCop config could not be followed completely, by design. On main at 2a97034 each `lint` of rails did that work again; this was not measured again on ca7944c.

## For others

- `rasp fmt --check` in DefinitelyTyped prints nothing and exits 0, because its `.prettierignore` starts with `*`. Prettier also exits 0 there, but it says that it checked something. A line that says that nothing was checked would help. Command: `rasp fmt --check types/react`.
- 22 of the 2,217 files of `fs` in the kernel "could not be formatted" with the kernel's `.clang-format`. The reason was not looked into. Command: `rasp fmt --check` in a folder with only `fs` and `.clang-format`.
- `cargo` with one shared target folder for two checkouts takes the binary of the first for the second when the files of the second are older. Whoever compares two versions of rasp by hand should check with `cmp` that the binaries differ.

## Checks

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `cargo check --no-default-features`: pass on the final code.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`: passes on the final code. This machine has no Microsoft C compiler, so empty stand-ins took the place of `cl`, `ml64` and `lib`; the Rust code is checked, the C code of dependencies is not.
- `cargo test --workspace --no-fail-fast`: 9,056 tests pass, none fails, on this branch rebased onto ca7944c. One small edit in `src/fmt/mod.rs` came after it (the question whether a file is Python is asked once). After that edit the unit tests and all tests of fmt, spell, deadcode, Prettier parity, refused threads and honest files ran again and pass (2,812).
- The parity tools came from `.github/actions/parity-tools`: rustfmt, ripgrep, ruff, knip, vulture, prettier with its plugins, oxlint, shfmt, shellcheck, hadolint, typos, actionlint, sqruff, clang-format, buf, clang-tidy, mago, RuboCop, lychee. The steps for tokei, Go, Swift, Java, Dart and Terraform were not run, nor were Checkstyle, PMD and tflint set up from there.
- As a user that is not root, before the rebase onto #1017: all unit tests and every test file that changes permissions pass, `tests/honest_files.rs` included. One exception: `a_toolchain_without_clippy_makes_the_run_incomplete` calls the `cargo` it was built with, which is below `/root` here; it passes as root.
- The ten new tests ran 30 times each, 10 processes at a time on 4 cores, without a failure, also on the final code.

## Not tried

- A browser (Chromium, Gecko): not cloned.
- `config import`, `ci`, `run`, hooks, `watch` and the editor server were not measured on the large projects.
- macOS and Windows: only the compile check for Windows.
- llvm-project, DefinitelyTyped, kubernetes and linux were not repeated against ca7944c.

FIX READY e6a99adaf67a0ae9770787e236052c8c8f086e32
