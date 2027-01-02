# This replaces READ-FIRST-5.md

The red test is the same single one on Linux, macOS, Windows and in the coverage build; nothing else failed in the whole suite. The counting test is written meanwhile: `git show origin/release-0.1.11-trial~0 -- src tests` (branch release-0.1.11-trial, on 0b1a0b578; the workflow file there is only for the trial). It is being run many times on all three systems.

If you already have a patch of your own, push it now as it is. Otherwise, please check this one as somebody who did not write it, in this order, and push after each point:

1. Does the test guard what a4ba08ee4 repaired? Take the repair back in two different ways and see it fail. How many lookups does it count with the repair? The limit is 1,500 for 150 packages.
2. Is anything of a4ba08ee4 and d41427999 unguarded now, because tests/pipeline_far_edges.rs lost the run of `rasp plan`? If so, a second small counting test as patches/count-more.patch on top of it.
3. a_manifest_whose_values_grow_with_every_line_ends_soon allows 20 s: how long does it need in the coverage build, alone and beside eight busy processes?
4. The same for many_comments_on_one_line_are_compared_in_time (30 s).
5. cargo clippy with all targets, and with --no-default-features.

First line of WORK-REPORT.md: yes or no, may it go in as it is. Nothing else goes into 0.1.11.
