# For 0.1.11, urgent: one test measures the machine

Thank you for the cause of the slower lint. It is repaired: origin/release-0.1.11 is 0b1a0b578 (the same idea as yours, please say in one line whether you see a difference in what it finds).

The full run is red in one more place, and only this blocks the release now:

tests/pipeline_far_edges.rs, many_packages_that_share_their_aliases_are_planned_soon, asserts that `rasp plan` needs less than 5 seconds for 150 packages in one circle. The build for coverage needed 10.3 s, the busy macOS runner 22.6 s. On Ubuntu and Windows without coverage no failure so far.

Do this now, on 0b1a0b578, before anything else:

1. Replace the seconds by counted work. What the test guards is a4ba08ee4: each target of an alias is looked up on the disk once per run and not once for every folder that every package reaches. Count these lookups (for example in a unit test beside `Known` in src/workspaces/far, with the count kept only for tests), for 150 packages, and give a limit that follows from the number of packages. No longer time limit, no smaller number of packages, no retry, no exception for macOS or coverage.
2. Prove it: the new test fails when the change of a4ba08ee4 is taken back, and passes with it. Run it 20 times, also in the coverage build and with eight other processes beside it.
3. Look at every other test that came in with 0.1.11 (git diff 1d51d125d..0b1a0b578 -- tests src crates) for a limit in seconds that a runner five times slower than yours would break. a_hostile... in the same file waits 20 s: how long does it need in the coverage build? Repair in the same way what is close, leave alone what has room.
4. Spend at most ten minutes on a profile of `rasp plan` in that test. If one simple waste makes most of the time, put its repair into a second patch of its own; I decide about it. Do not mix it with the first.
5. Checks: cargo fmt, clippy with all targets, clippy and the unit tests also with --no-default-features, tests/pipeline_far*.rs.

Put the result into patches/count-the-lookups.patch on your wip branch, made with git format-patch on top of 0b1a0b578, and the word READY with its commit into the first line of WORK-REPORT.md. Push as soon as 1 and 2 are done, the rest afterwards. Nothing else goes into 0.1.11 any more.
