# Steady type checks

Branch `steady-type-checks-5-done`, on top of `origin/settings-with-all-reviews` (8274f3c7). It goes on with `wip-steady-type-checks-5`, whose 14 repairs without a second reader of tsconfig files lie below as one commit each. Work in progress: the points of the independent reader are being repaired.

## The comparison: 117 projects, not all of them complete

| Part | Projects | Comparisons | Planted errors | Binary | Result |
|---|---|---|---|---|---|
| Rust, clippy | 28 | 788 | 230, all as clippy has them (15 behind cfg(windows), told by neither) | base | 10 differing lines, judged no fault or listed as open |
| Go, go vet | 26 | 12 steps each | 232; go vet reaches 87, the compiler 127, rasp told 125 | repaired | none missing by file and line; the 2 missing in the count are believed to be one error with two columns, not looked up |
| C and C++, clang-tidy | 5 | 11 steps each | 30 errors in one file | base | same except for the error limit; not repeated with the repair |
| TypeScript, oxlint with types | 24 | 532 | 202 in oxlint, 202 in rasp | base and repaired mixed | no fault; part of the interceptors differences is not checked one by one |
| TypeScript, tsc tasks | 11 of the same | 134 | part of the steps | repaired | no wrong exit code or error |
| Dart, dart analyze | 20 | | 320, all found | base, two with 0.1.10 | no fault |
| Python, mypy tasks | 11 | | changes in 4 projects only | first form of the repairs | one open point (below) |
| Java and Kotlin tasks | 3 | | source changes | first form of the repairs | same |
