# NIX: a faster "Build the flake (macos-latest)"

## Result

- The reason for the time is named with numbers (below), and two causes are fixed: the throttled Nix daemon on macOS and the last crate, which was built by one thread in 10 GiB of memory.
- The finish line "at most 40 minutes in two macOS runs one after the other" is NOT proven. Three of the four permitted runs were started and each was canceled before it ended, by the account pulkitxm according to the annotations of the jobs ("The run was canceled by @pulkitxm"). Each time other runs of lane branches were canceled in the same minute, right after new pull requests were opened, and on the macOS jobs of the first two GitHub noted "Due to capacity constraints, jobs targeting macOS arm64 runners may experience longer queue times". The fourth start was left unused, because one more run could not have given two finished ones and the runs were being stopped on purpose.
- Start it when macOS runners are free, and let two runs end one after the other:

      gh workflow run nix.yml -R pulkitxm/rasp --ref nix-fast

## Where the time went

Read from the logs of 27 finished jobs of nix.yml (6 on macOS, 21 on Linux) and of 6 jobs of build.yml and release.yml for aarch64-apple-darwin.

The flake does not build one derivation per crate. The crates.io downloads are derivations of their own (720 to 775 "building" lines, nearly all downloads and unpacking), and everything is then compiled in one derivation, rasp-cli.

| macOS run | job | set up Nix | downloads and vendoring | derivation rasp-cli |
|---|---|---|---|---|
| 51810225295 main | 58.3 min | 0.6 | 1.8 | 56.0 |
| 51824911684 main | 56.4 min | 0.6 | 1.6 | 54.3 |
| 51881701901 main | 102.1 min | 0.7 | 2.6 | 98.9 |
| 51937804369 main | 50.4 min | 0.5 | 1.3 | 48.6 |
| 51960866630 pull request 982 | 111.5 min | 0.6 | 2.0 | 108.9 |
| 51974648177 main at 2a970346e | 100.6 min | 0.7 | 1.9 | 98.1 |

- Linux: 20.1 to 34.4 min, of which rasp-cli takes 19.3 to 33.3 min.
- Downloaded from the Nix cache on macOS: about 500 paths, 252 MiB, 1.7 GiB unpacked. On Linux 220 MiB, 1.1 GiB unpacked. This is 2 to 3 min and not the problem.
- At a time: max-jobs is auto and cargo gets -j 3 on the macOS runner, so all cores are allowed. After vendoring there is only one derivation to build.
- The same project with plain cargo on the same runner type (6 release builds): 36.1 to 43.6 min of cargo. The last dependency starts after 7.6 to 11.7 min, so the last crate alone takes about 26 to 33 min. A cache of the dependencies could therefore save about 10 min at most.

### The last crate

The last rustc call was repeated on Linux with its exact command and environment and other settings:

| settings | wall | CPU | peak memory | most extra instructions of a command |
|---|---|---|---|---|
| fat LTO, 1 unit (before) | 1214 s, always one thread | 1203 s | 10.1 GiB | |
| thin LTO, 16 units for rasp-cli | 424 s on 3 cores | 1090 s | 5.1 GiB | +3.1% (fmt warm), over the limit |
| thin LTO, 4 units for rasp-cli (chosen) | 805 s on 2 shared cores | 1259 s | 6.4 GiB | +2.7% (fmt warm) |
| thin LTO, 1 unit | 1096 s on 2 shared cores | 1442 s | 6.1 GiB | +2.0% (files) |

- Of the 1214 s, 60 to 80 s are the compiler front end, about 345 s are one thread that optimizes rasp-cli as a single unit before any link time optimization, and the rest is the fat merge, again one thread.
- GitHub documents 7 GB of memory for the macOS runner. A peak of 10 GiB must swap there. That is a likely reason, not a measured one, why the same job took 50 min once and 100 to 111 min three other times.
- The two rows with 2 cores ran at the same time as other work, so compare their CPU seconds and not their wall time.

### The daemon

The Nix installer writes a launchd job without ProcessType. launchd then uses Standard, which limits the CPU and disk speed of the daemon and of every build that it starts.

## What changed

- flake.nix: the package is built with thin LTO, and rasp-cli in 4 units, through cargoBuildFlags. Cargo.toml and every other build are untouched. This also shortens the build for each user of the flake, who has to compile it as well.
- nix.yml: a step for macOS sets ProcessType to Interactive and restarts the daemon. It changes no derivation.
- nix.yml: the build prints its log, so the next slow run shows which crate it waits for.

What the job proves is unchanged: the same nix profile install of this commit on both systems, rasp --version, and the check of the licenses.

## Decisions

- No cache. The finish line has to hold for a changed Cargo.lock too, where a cache of the dependencies is empty, and it could save about 10 min at most. Without one nothing stale can prove anything, a fork has nothing to write to, and every run is the cold case, so a changed Cargo.lock costs the same.
- Instructions: the binary of the flake stays within 3% of the fat one for all 20 commands of scripts/bench.py count. The binary is 4.8% larger (121.6 MB, 116.1 MB before).

## What the canceled runs still showed

- Run 51981669286, macOS: "spawn type = interactive (4)", cargo ran with -j 3 and the new flags, and 581 of about 645 crates were started within 6.1 min of cargo. The plain cargo builds needed 7.6 to 11.7 min for all of them.
- Runs 51981118947 and 51986347895 ended before compiling on macOS.
- An estimate, not a measurement: 3 min of setup and downloads, about 8 min for the dependencies and 10 to 16 min for the last crate, together 20 to 30 min.

## Found, not changed

- The flake lists x86_64-darwin, but the locked nixpkgs has dropped that system, so nix eval fails there on main as well. No job builds it.

## Checks

Run here on Linux, on the branch with origin/main 0f7815811 merged:

- nix profile install of the committed flake: built and installed, rasp --version prints rasp 0.1.6, scripts/check-package-licenses.py finds both licenses. Peak memory of the build 6.3 GiB. It ran at the lowest priority with 2 cores beside the tests, so its time says nothing.
- The flake evaluates for x86_64-linux, aarch64-linux and aarch64-darwin.
- cargo fmt --all --check and cargo clippy --all-targets -- -D warnings: clean. No Rust file is changed on this branch.
- cargo check --all-targets --target x86_64-pc-windows-msvc: clean, with the C compiler replaced as scripts/clippy-elsewhere.py does it. Without that the build script of psm stops, as there is no MSVC compiler here.
- cargo test --workspace: all 711 test binaries ran, split into shards of cargo test and, for 52 binaries of the crates, started directly. The documentation tests pass too.
- The 106 test binaries whose sources change permissions, tests/honest_files.rs among them, ran once more as a user that is not root.
- scripts/bench.py count: the table above. The normal build of rasp is unchanged, so no command changes there.

### Tests that failed at some time, and why

- 97 tests in 16 files as root: deadcode_declarations, deadcode_ember_templates, deadcode_exports_wildcard, deadcode_knip_config, deadcode_loaded_urls, deadcode_node_test, deadcode_package_names, deadcode_parity, deadcode_paths, deadcode_tool_configs, deadcode_unresolved, deadcode_workspaces, fmt_js_unformatted, grep_parity, oxlint_parity, ruff_parity. This container had no knip, vulture and oxlint, and older versions of ruff, ripgrep and prettier. With the versions that .github/actions/parity-tools pins, all 16 files pass.
- file_changed_while_running, cargo_ends_with_rasp_and_leaves_no_lockfile: did not end in the first run, because the shell had started the tests with SIGINT ignored. Passes with the default signals.
- As a user that is not root, many tests failed at first because that user had no cargo, no certificate for the proxy and no write access to target/tmp. With these in place two were left, a_toolchain_without_clippy_makes_the_run_incomplete and rustup_installs_no_toolchain_unless_asked. Both start the cargo that built them, which lies below /root here. With a readable copy at that path they pass.
- My first fat build was killed because the memory of this container was full. Repeated alone, it finished.

## What could not be tried

- A finished run on macOS, so neither the total time nor the installed macOS package is proven for this branch.
- Whether swapping explains the slow macOS runs. The logs of the runner do not show its memory.
- Deleting wip-nix-fast: the remote refused it (HTTP 403). It holds the same commits as nix-fast and can be deleted.

UNTESTED ON MACOS
FIX READY a4e52e8e4ec5ec25a30d64bba0745e470017ec0f
