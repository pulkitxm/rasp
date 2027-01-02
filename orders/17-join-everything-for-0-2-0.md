# join-everything-for-0-2-0

This order is free only when origin/join-tools-for-0-2-0, origin/join-languages-for-0-2-0 and origin/join-projects-for-0-2-0 each have a WORK-REPORT.md with a READY line, or from 21:00 UTC today with what they have then on wip-<name>. Until then take another order and look again every 30 minutes.

Base: origin/check-the-new-base when it is READY, else origin/settings-with-all-reviews. Join the three into one branch. Where they touch the same lines, read both reasons and keep both effects. Then, on the joined state: the whole test suite with CI=true, the tests about permissions as a user that is not root, both clippy jobs, clippy for Windows and macOS targets, rasp fmt --check and rasp lint on the repository, the site build, scripts/bench.py count against origin/main (limit 3 % for each command) and the size of the program. Repair what breaks, with a test.
Also compare with origin/release-0.1.11: no repair of 0.1.11 may be missing.
Push wip-join-everything-for-0-2-0 after each of the three and after each check. The report names every branch that is in and every one that stayed out, with the reason. Finish by 00:30 UTC; the contents freeze at 01:00 UTC on Sunday.

When the repair of `--affected` is in (deleted packages, deleted linked folders, symbolic links), take out the sentences that start with "Until rasp 0.2.0" in site/src/pages/docs/ci.astro, site/src/pages/docs/monorepos.astro, site/src/data/guides/ci.ts and plugin/skills/rasp-monorepo/SKILL.md. They reach main after the tag of 0.1.11.

Also part of this order: `fuzz-the-programs` (READY, 30 commits, 30 faults with a test each: lost files in migrations, half written outputs stored as cached, commands without an end). Take it in right after the base, because it touches the cache, the config readers and the hooks. Read its WORK-REPORT.md first. Where the base repairs the same fault, keep one repair and both tests.
