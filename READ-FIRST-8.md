# Urgent: read the repair for 0.1.11. This replaces READ-FIRST-7.md

The release is stopped: with many packages that share aliases every run after one change is up to a hundred times slower than in 0.1.10 (100 packages: 0.03 s to 7 s). Only one repair goes in. It is most likely cbca8ce25, edf53e45a and 4f4cc0edf on top of 0b1a0b578 (branch wip-far-folders-in-0-1-11), because they also repair what happens after every finished task. Your a82429042 stays out unless run 53306484063 shows that yours is the better one.

You did not write these three commits, so please read them against, hard. The only question: can they bring a wrong "cached" or a wrong key?

1. Every memory in src/workspaces/far/once.rs: what is its key, when is it cleared, and which change does it miss? Try same length and same time stamp, a link that now leads elsewhere, a folder that appears or disappears, a case-insensitive file system, two rasp processes at once, `rasp watch` and the daemon that live for hours.
2. Compare the keys of 0b1a0b578 and the candidate over real repositories and all fixtures of tests/pipeline_far*.rs: where do they differ, and is the new one right?
3. Write each fault with the smallest case and the command, push at once, do not repair it yourself: FAR does.

First line of WORK-REPORT.md: may go in, yes or no, with the commit you read.
