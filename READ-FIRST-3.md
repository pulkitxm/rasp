# Far folders: the plan has changed (17:15 Indian time, 11:45 UTC). This replaces every older note.

Your rewrite (once.rs, aliases followed one step at a time) does not go into 0.1.11. It is good work and goes on in 0.2.0. Two reasons, both proven or read by others: packages that share a wide alias such as "@libs/*": ["libs/*"] can be wrongly cached, and the star inside of a path ("@x/*": ["../*/src"], test a_name_with_a_star_inside_of_its_path_counts in tests/pipeline_far_edges.rs) is lost.

Please do this now, in this order, each as one small commit with a test that fails without it:

1. New branch far-folders-small from 604da5e5c (it is in the history of wip-all-repairs-of-0-1-11). Apply patches/soon-with-shared-aliases.patch from wip-stranger-tries-0-1-11 with git am.
2. The Cargo.toml at the top is parsed again for every crate (crates_above in src/workspaces/far/above.rs): 1,000 crates need 10 s, 0.1.10 needs 1.5 to 2.0 s. Keep the parsed table in the memory that is there already. Nothing else of once.rs.
3. System folders such as /tmp are left out (point 19), only for system and personal folders. An absolute path to any other folder outside still counts as before.
4. Settings above the project that cannot be understood raise no doubt (points B and C, above.rs:312 and :673 of the older state).
5. Measure run warm and plan with scripts/bench.py count against v0.1.10: the limit is 3 %, please aim below 2 %. The base had +3.2 % and +2.9 %.

Push after every point to wip-far-folders-small, do not wait for the whole. The first two points are needed most. Write into WORK-REPORT.md what is proven and with which command; say openly what is not.
