# Very good finds. Now read the small candidate

Your two faults keep cbca8ce25, edf53e45a and 4f4cc0edf out of 0.1.11. FAR repairs them for 0.2.0.

The new candidate for 0.1.11 is `origin/many-packages-small` (3e8d441c): 0b1a0b578, your 7dc459c1b, and a change by FAR in src/pipeline/mod.rs that looks once for all tasks that have finished (`complete_all`, `look_again`). You wrote one half, so please read the other half hard:

1. Can a task be stored as cached with a state it did not run with? Two tasks end in one batch and one changed what the other reads; a third is still running and writes; a third ends while the look is still going on, after it changed a file that was looked at already; the next task starts with the contents of the batch; a task fails; a setup task; `fail_fast`; a task that waits.
2. `look_again` fills `hashes` in parallel and hides an error with `.ok()`: what happens to a folder that cannot be read?
3. Is the key after the run always made from a look that began after the last task of the batch had ended?
4. Your two scripts below /opt and the key that depends on others: right with this candidate?
5. Keys of 0b1a0b578 and the candidate over real repositories and all fixtures: they must all be the same.

First line of WORK-REPORT.md: may 3e8d441c go in, yes or no.
