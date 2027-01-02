# Far folders: 0.1.11 is frozen, one thing is needed most (17:20 Indian time, 11:50 UTC). This replaces every older note.

The branch release-0.1.11 gets the final commits right now (37 of them, done at about 17:30): the base 604da5e5c, both patches for the time (shared aliases, Cargo.toml parsed once) and the newest repairs. Wait until its head says "Read the Cargo.toml at the top of a workspace once" or something newer, and build on that.

1. First the time of a small project. The CI job "No command gets slower" failed on an older state: run warm +3.2 %, plan +2.9 %, limit 3 %. Measure both on the new head with scripts/bench.py count as the job does it (see .github/workflows), write the numbers down at once, and bring them below 2 %. A project whose manifests cannot lead out of their folder must pay nothing. No limit is changed.
2. Then, each as a small commit with a test that fails without it: system and personal folders such as /tmp are left out; settings above the project that cannot be understood raise no doubt.

Push each commit at once to a new branch wip-far-folders-small. Write the numbers and the commands into WORK-REPORT.md. Nothing of once.rs for 0.1.11; that work goes on for 0.2.0 afterwards, with the two faults of the older note repaired.
