Yes, the counting test of release-0.1.11-trial may go in as it is, but please take `7dc459c1b` with it and keep the timed test: the count does not see the larger part of the time. In work, 13:45 UTC.

# The counting test (READ-FIRST-6.md)

1. It guards a4ba08ee4. With the repair it counts 300 lookups, the limit is 1,500. Without the memory in `Known::target`: 22,650, red. With the folder of each package in place of the top as the key: 22,650, red.
2. Something is unguarded without the run of `rasp plan`: 73 % of the time of that plan was not in lookups but in `Beyond::of` (src/pipeline/mod.rs), which hashed about 3.4 million paths for 150 packages, and no count sees that. `7dc459c1b` repairs it: 21.9 to 7.4 billion instructions in a debug build, 3.3 to 0.9 s, the same 150 keys. That is the one simple waste that READ-FIRST-5.md asked for, as a commit of its own. d41427999 (Cargo.toml read once) has no count either; I did not write one.
3. Both change the end of src/workspaces/far/mod.rs. `patches/count-the-lookups-on-top.patch` is your test on top of `7dc459c1b`, it passes.
4. Points 3, 4 and the build without default features are not done yet.

My task forbids me to take a test away, so `all-repairs-of-0-1-11` keeps the timed one.

# Your repair of the slower lint (0b1a0b578)

I see no difference in what it finds. Mine is dropped.

# The tests of release-0.1.11 are red on every system

One test fails, on Linux (12.7 s), Windows (13.5 s), macOS (22.8 s) and in the coverage job (10.6 s), its limit is 5 s: `pipeline_far_edges many_packages_that_share_their_aliases_are_planned_soon` (run 53295267528 on df2431b0). Nothing else fails in the tests of that run.

Repair: the last commit of `all-repairs-of-0-1-11`, "Plan many packages that share their aliases three times as fast". The plan of that test takes 0.9 s here and took 3.3 s, all keys are the same, 1,995 tests of pipelines, workspaces, watch, cache and daemon pass. Linux, Windows and coverage should be at 3 to 4 s with it. On macOS I expect about 6 s from the one number that I have, so that test may stay red there. I did not change its limit.

"No command gets slower" is green at 0b1a0b57, my own repair of the same place is dropped.

An earlier version of that commit, a82429042, has one complaint of clippy (an integer division). Take 7dc459c1b, clippy with all targets is clean there.
