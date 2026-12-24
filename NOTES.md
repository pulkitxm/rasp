# Choices made for train-01

- `rasp check` from the warm daemon (#662) knew nothing of skipped files (#759). The daemon now also keeps the skipped files and the folders left out by default, and its answers name them as a run without it does. It keeps no answer when a file could not be read, so that run stays a full one.
- `rasp lint` ends with 2 for SQL that sqruff cannot read, as #759 does for every file that a tool could not check, and `--exit-zero` does not hide it. Main ended with 1 since #886. The tests and the lint guide follow.
- A project with `.swiftformat` and without swift-format is left to SwiftFormat, as in #759. The batches of #360 reported a missing tool there.
- `languages` in `src/cli.rs` walks hidden folders as on main (#856) and leaves out what #759 leaves out.
- `wip-audit-fix` has three commits that are not in #602 (a viewport is added only when everything on the page is known to fit a phone). They are not in this train, because the pull request does not have them.

# Seen while testing as root in a container

- `tests/helper_memory_limit.rs` fails when the first process of the container does not remove ended processes. It passes in a process namespace with a shell as the first process.
- `every_command_warns_about_unreadable_paths...` in `tests/hostile_trees.rs` fails as root, who can read every file. It passes without the capabilities that allow that.

All merges are done. The tests, both clippy runs, the site build and the run of rasp on itself pass; the comparison of the speed is running.
