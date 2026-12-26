# NIX: a faster "Build the flake (macos-latest)"

## Where the time went

Read from the logs of 26 jobs of nix.yml (6 on macOS once main's own run of 2a970346e ends, 20 on Linux) and of 6 jobs of build.yml and release.yml for aarch64-apple-darwin.

The flake does not build one derivation per crate. The crates.io downloads are derivations of their own (about 730 to 775 "building" lines, nearly all of them downloads and unpacking), and everything is then compiled in one derivation, rasp-cli.

| macOS run | job | set up Nix | downloads and vendoring | derivation rasp-cli |
|---|---|---|---|---|
| 51810225295 main | 58.3 min | 0.6 | 1.8 | 56.0 |
| 51824911684 main | 56.4 min | 0.6 | 1.6 | 54.3 |
| 51881701901 main | 102.1 min | 0.7 | 2.6 | 98.9 |
| 51937804369 main | 50.4 min | 0.5 | 1.3 | 48.6 |
| 51960866630 pull request 982 | 111.5 min | 0.6 | 2.0 | 108.9 |

- Linux: 20.1 to 34.4 min, of which rasp-cli takes 19.3 to 33.3 min.
- Downloaded on macOS: about 500 paths, 252 MiB, 1.7 GiB unpacked. On Linux 220 MiB, 1.1 GiB unpacked.
- Jobs at a time: max-jobs is auto, 3 on the macOS runner, but only one derivation is left to build after vendoring, with 3 cores.
- The same source with plain cargo on the same runner type (6 jobs of the release builds): 36.1 to 43.6 min of cargo, of which all 640 crates before the last are started within 7.6 to 11.7 min. The last crate alone takes 26 to 33 min. So a cache of the dependencies could save at most about 10 min.

## The last crate, measured here (Linux, no other load)

The last rustc call was repeated with other settings, with its exact command and environment:

| settings | wall | cores used | peak memory |
|---|---|---|---|
| fat LTO, 1 unit (before) | 1214 s | 1 | 10.1 GiB |
| thin LTO, 16 units for rasp-cli | 424 s | 3 | 5.1 GiB |

Of the 1214 s, about 60 to 80 s are the compiler front end, about 345 s are one thread that optimizes rasp-cli as a single unit before any link time optimization, and the rest is the fat merge, again one thread. The macOS runner has 7 GB of memory (GitHub's documented size), so a peak of 10 GiB has to swap there. That and the throttled daemon explain why the same job took 50 min once and 111 min another time.

## The daemon was throttled

The Nix installer writes a launchd job without ProcessType. launchd then uses Standard, which limits CPU and disk speed of the daemon and of every build that it starts. The new step sets Interactive and restarts the daemon. The log of the runner shows "spawn type = interactive (4)".
