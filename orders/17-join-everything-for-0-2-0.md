# join-everything-for-0-2-0

This order is free only when origin/join-tools-for-0-2-0, origin/join-languages-for-0-2-0 and origin/join-projects-for-0-2-0 each have a WORK-REPORT.md with a READY line, or from 21:00 UTC today with what they have then on wip-<name>. Until then take another order and look again every 30 minutes.

Base: origin/check-the-new-base when it is READY, else origin/settings-with-all-reviews. Join the three into one branch. Where they touch the same lines, read both reasons and keep both effects. Then, on the joined state: the whole test suite with CI=true, the tests about permissions as a user that is not root, both clippy jobs, clippy for Windows and macOS targets, rasp fmt --check and rasp lint on the repository, the site build, scripts/bench.py count against origin/main (limit 3 % for each command) and the size of the program. Repair what breaks, with a test.
Also compare with origin/release-0.1.11: no repair of 0.1.11 may be missing.
Push wip-join-everything-for-0-2-0 after each of the three and after each check. The report names every branch that is in and every one that stayed out, with the reason. Finish by 00:30 UTC; the contents freeze at 01:00 UTC on Sunday.

When the repair of `--affected` is in (deleted packages, deleted linked folders, symbolic links), take out the sentences that start with "Until rasp 0.2.0" in site/src/pages/docs/ci.astro, site/src/pages/docs/monorepos.astro, site/src/data/guides/ci.ts and plugin/skills/rasp-monorepo/SKILL.md. They reach main after the tag of 0.1.11.

Also join prove-the-second-eyes and stored-results-and-links (orders 08 and 09) when they are READY, or what is proven on their wip- branches by 21:30 UTC.

When the three branches that change the cache meet (fuzz-the-programs, say-why-on-top-8, cached-behind-a-setup-task-5), text that merges without a conflict can still be wrong. A reader found these places:
- keep_named must write sealed(named) as in fuzz-the-programs. Otherwise no kept name is ever read again and every run is slower without saying so. Write a test that counts it.
- reuse of cached-behind-a-setup-task-5 calls cached directly. It has to take the turn and ask left_running first, as take_from_cache does, hand Next::Later on, and give the turn back before Next::Demanded. Otherwise a hit can write over the outputs of a run that is still going on.
- doubt_what_was_left also needs self.setups.note_start(index, None), or tasks behind the doubted one can still be cached.
- The note of a hit (noted_key, note_a_hit) belongs after cached in take_from_cache, while the turn is held.
- The repair of 0.1.11 against links in the way of a stored result must be in restore at the end, before anything is written.
