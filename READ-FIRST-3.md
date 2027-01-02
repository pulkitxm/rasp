# Far folders: the number first (17:42 Indian time, 12:12 UTC). This replaces every older note.

Thank you for the two patches. They wait for 0.2.0: the list of 0.1.11 is closed. The head of release-0.1.11 is now df2431b0a (46b0a7720 plus two lines for clippy), its full run has started.

1. Push the number at once, also when it is bad: `run warm` and `plan` of df2431b0a against 1d51d125d (that is 0.1.10), with scripts/bench.py count exactly as the CI job "No command gets slower" does it. First line of WORK-REPORT.md: "Speed of 0.1.11: run warm x %, plan y %".
2. If one of them is above 2.5 %: write the repair now, without waiting for CI. The smallest change that saves work in a project whose manifests cannot lead out of their folder; no key of a task may change through it, so prove that the same tasks are cached and not cached as before (tests/pipeline_far*.rs, and the keys of rasp itself before and after). As patches/speed-of-0-1-11.patch on top of df2431b0a, with the new number beside it. The limit of 3 % is never changed.
3. If both are at 2.5 % or below: say so and go on with your branch for 0.2.0: once.rs, your two patches, the wide alias and the star, all in clean commits with a test each.
