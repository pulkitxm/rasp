# right-cache-in-real-monorepos

Base: origin/settings-with-all-reviews. A wrong "cached" is the worst fault that rasp can have. In 0.1.10 it happened in 1,125 of 2,600 cases of made-up projects; the repaired state has 7 left in git (Gradle paths with $rootDir, a rust-toolchain.toml above the package) and 45 outside of git.

1. Repair these kinds first, each with a test. git show origin/wip-stranger-tries-0-1-11:WORK-REPORT.md has the table "The cached tasks that are still wrong, by kind": 41 of 52 have one cause, rasp does not look above the package when there is no .git (a Docker build without .git, a source archive); then $rootDir of Gradle and rust-toolchain.toml above, then the kinds found by hand below the table.
2. At least 40 big public monorepos, all kinds: Nx, Turborepo, pnpm, Yarn, Bun, Lerna, Rush, Cargo, Go workspaces, uv, Poetry, Gradle, Maven, .NET, SwiftPM, Dart, Bundler, Composer. In each: give rasp real tasks (type check, lint, build, test where they run offline), change one file at a time (source, config, lockfile, patch, shared file, environment, a file beside the package, a removed file, a renamed folder, a link), and compare rasp run with rasp run --force in a copy. At least 5,000 changes.
3. The other direction counts as well: a task that runs again without need. Number before and after, the reasons by kind, and repairs for the frequent ones.
4. Time: rasp plan and the first and the second rasp run, against 0.1.10, for 50, 200, 500 and 1,000 packages. In 0.1.11 the first run costs about 20 ms more for each task with 200 packages, because what was read about far folders is thrown away after every finished task: keep what the finished task cannot have changed.
5. A table for the docs: what counts for a key, by kind of project, each row proven.
