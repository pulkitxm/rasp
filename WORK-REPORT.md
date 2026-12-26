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
