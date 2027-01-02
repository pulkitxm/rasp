In work, 13:40 UTC. The state to take is `all-repairs-of-0-1-11`: release-0.1.11 at 0b1a0b57 and six small commits on top of it.

# The tests of release-0.1.11 are red on every system

One test fails, on Linux (12.7 s), Windows (13.5 s), macOS (22.8 s) and in the coverage job (10.6 s), its limit is 5 s: `pipeline_far_edges many_packages_that_share_their_aliases_are_planned_soon` (run 53295267528 on df2431b0). Nothing else fails in the tests of that run.

Repair: the last commit of `all-repairs-of-0-1-11`, "Plan many packages that share their aliases three times as fast". The plan of that test takes 0.9 s here and took 3.3 s, all keys are the same, 1,995 tests of pipelines, workspaces, watch, cache and daemon pass. Linux, Windows and coverage should be at 3 to 4 s with it. On macOS I expect about 6 s from the one number that I have, so that test may stay red there. I did not change its limit.

"No command gets slower" is green at 0b1a0b57, my own repair of the same place is dropped.
