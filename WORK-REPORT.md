# Order right-cache-in-real-monorepos, WK14

State: work in progress, not compiled yet. Base: origin/settings-with-all-reviews (8274f3c7).

Written, not proven yet: look above a package without .git, `$rootDir` of Gradle, rust-toolchain.toml, clippy.toml and rustfmt.toml above a crate, projects that `subprojects {}` or a plugin of the build needs, Maven artifacts named by a property, `extends` of a package that only the top needs, aliases in styles and aliases that begin with a colon, a table for the docs. tests/pipeline_far.rs has a case for each and runs its whole table once more without .git.

Running: a sweep over real public monorepos (files that a traced task opens, changed one at a time), and the speed of plan and run with many packages.
