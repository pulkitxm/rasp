# check-the-new-base

Base: origin/settings-with-all-reviews (8274f3c7). It is the next head of pull request #1095 and the base of 0.2.0: 154 commits with the repairs of five reviews. Its session ran out of time and memory before three checks. This is the most urgent order of all: the merge waits for it.

1. The whole test suite, in parts when memory is short (cargo nextest or cargo test, file by file), with CI=true, and the tests about permissions as a user that is not root. A failure of this machine is told apart from a fault by running the same test on origin/main.
2. Both clippy jobs, cargo fmt, rasp fmt --check and rasp lint on the repository, the site build, the script tests: exactly the commands of .github/workflows/ci.yml, every job that runs on Linux.
3. "No command gets slower": scripts/bench.py count as the job does it, against origin/main. The last number was run warm +5.7 % and plan +5.2 % before a repair; the limit is 3 %, aim below 2 %. Find the cause with a profile. A project whose manifests cannot lead out of their folder must pay nothing.
4. rasp plan with 500 packages took 0.1 to 0.2 s in 0.1.10; measure it in a release build and bring it below 0.5 s without losing a dependency.
5. Repair each fault in a commit of its own with a test. Push wip-check-the-new-base after every repair, and write the number of each check into WORK-REPORT.md as soon as you have it: others read it while you work.
Also bring in from origin/release-0.1.11 what the base does not have yet: compare the two by content (git range-diff and by reading), for instance scripts below structured data in Svelte, hooks migrate that keeps an old file, lychee settings, a rasp.toml that is a broken link. The behaviour of 0.1.11 must not be lost in 0.2.0.
Finished branch: check-the-new-base.
