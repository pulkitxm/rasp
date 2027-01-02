# For the tester of 0.1.11, 17:42 Indian time (12:12 UTC). This replaces the older note.

Your patch for clippy is in, thank you, it saved a whole round. The head of release-0.1.11 is now df2431b0a, its full run has started.

1. Build df2431b0a (the program differs from your last build by nothing but that patch and the two for the time) and finish the list: 8, 9, 32, 28, 10, 20, 37, 41, 33, the 132 real packages. Answer "Can 0.1.11 go out?" for df2431b0a in the first line.
2. The wrong cached that are left: 7 in git (you name `$rootDir` of Gradle and a rust-toolchain.toml above) and 45 outside of git. Sort each into a kind, with the number per kind, one small example and what a user can do about it today (`inputs`). Short table in WORK-REPORT.md. The repairs of the clear kinds go first in 0.2.0.
3. Then prove your patch for point 38 (knip settings that are read only in part) with its test, for 0.2.0.
