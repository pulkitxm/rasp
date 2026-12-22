# Notes on bringing the open pull requests up to date

This branch is only for the reviewer and is never merged.

Each branch below got a merge commit of main. "Tested" means: unit tests, the tests the branch adds or touches, the tests of every file with a conflict, and clippy with warnings denied. The full gates run once for every five branches and are listed at the end.

## Finished

- `fix-jvm-checkstyle-unparsable-file`: main and the branch each added a test at the same place, both are kept.
- `fix-jvm-checkstyle-project-rules`: the Windows failure came from values such as `${project.basedir}/config/checkstyle.xml`, where the root was pasted in as text and mixed both separators. The part after the root is now joined part by part, with a unit test. The Windows run itself still needs CI.
- `fix-jvm-non-ascii-paths`: both tests kept.
- `lint-checkstyle-config-loc`: both tests kept.
- `fix-native-cargo-workspaces`: clean merge, diff read through.
- `built-in-ca-roots`: clean merge, diff read through.

## Merge order

- `batch-rubocop` needs `keep-edits-made-while-running` first. Its own check for a file saved while it was being formatted is gone, because `engine::overwrite` in that branch covers every formatter.

## Not checked here

- Nothing was run on Windows or macOS. Windows code is only linted with clippy for the `x86_64-pc-windows-gnu` target.
- The parity tests that need swift-format were skipped.

## Full gates

None yet.
