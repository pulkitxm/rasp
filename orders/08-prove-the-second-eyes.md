# prove-the-second-eyes

Independent readers went through the base of 0.2.0 (d76e6652c) and wrote repairs without compiling or running anything. You prove them and join them into one branch.

Base: origin/wip-read-the-new-base (or base-of-0-2-0 once it is there). Branches, each commit is one repair with its test:
- second-eyes-settings-in-keys: wrong "cached" when a shared Prettier, Biome, ESLint, Stylelint or tsconfig file is a package or is named by another settings file, when a variable such as CPATH changes, and with the home settings of shfmt
- second-eyes-daemon-and-watcher: old green answers of the daemon and files the watcher drops
- second-eyes-green-without-checking: `workspaces = true` without packages ends with 2 (decided), the commit-msg hook and lines that start with #, `{push_files}`
- second-eyes-read-once-per-run: work that was repeated for each package, with counting tests
- second-eyes-files-left-out: Go files called clean when another file in the folder could not be read
- second-eyes-b-packages-and-stored-results: packages that share a name, are deleted or renamed, Nx implicitDependencies (take a05114043 only with 57644cf65)
- second-eyes-b-reports-and-processes: reports that were green for a failed run (40d4ffcc6, bb85c9c72 and d854f66a2 only together)
- second-eyes-b-tests-that-can-fail: start with fa143ba13. It adds unit tests of six crates that no CI job ran so far, and they guard against lost code. Say how long they take; what is red there is repaired first.

Leave out 0583301f8 and 34f44f509 (the root package as a member): a root package that is needed by a package in its own devDependencies makes ^build stop with "task dependency cycle". Write the case into the table of open points.

Nobody but the author has read 1d120c074, 137bdea8d, 32c17dc68, d854f66a2 and the commits of second-eyes-b-tests-that-can-fail. Look at these with most care.

For each commit:
1. Build, clippy, its test and the tests of its area.
2. Counter-proof: take out the repair, keep the test, and see it fail for the named reason. A test that is green without the repair is repaired or the commit stays out.
3. Look at the case by hand with a real program once. Say in the table whether origin/main has the fault too.
4. A repair for speed stays only when nothing can become a wrong "cached" by it. When in doubt leave it out.
The branches may grow again from 19:30 UTC: fetch once more before you finish.

Push wip-prove-the-second-eyes after every branch that is in. WORK-REPORT.md: a table with commit, in or out, why, counter-proof seen, and the line READY at the end. Clean commits, no comments in code. Finish by 21:30 UTC.
