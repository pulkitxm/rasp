# join-projects-for-0-2-0

Base: origin/settings-with-all-reviews, later origin/check-the-new-base as soon as that is there with a READY line (move over with git rebase --onto or merge-tree, by content). You join finished work of others into one branch for 0.2.0. Nothing is merged to main from here; the coordinator does that.

Your part: packages-repaired-10 (wip-packages-repaired-10), smaller-gaps-repaired-10, migrate-battle-5, deploy-and-own-ci-5, battle-fixes-0-2-0, fuzz-before-0-2-0, fuzz-the-programs, wide-sweep-green, new-projects-sweep, docs-for-0-2-0, and what rows-finished-c brings (agents-use-rasp-5-done, audit-web-battle-5-done). Each may exist as <name>, wip-<name>, or with -next.
For each: take it when its WORK-REPORT.md ends with READY, or when its newest state builds and its tests pass. Read its report and its history for READ-FIRST*.md (git log --all -- READ-FIRST.md): an independent reader has left a list there; check in the code that each point is repaired, and repair what is open. Clean commits only: no "work in progress", no WORK-REPORT.md, WRAP-UP.md, READ-FIRST*.md, NOTES.md, FOR-THE-INTEGRATOR.md, patches/. Where two branches repaired the same, keep the one that the tests of both accept.
After each branch: build, clippy, the tests of both areas. At the end the whole test suite and scripts/bench.py count (limit 3 % against origin/main).
Known decisions: of battle-fixes hold 38f59c317 back when it is not proven with the real converter; docs-for-0-2-0 comes in last, because it describes the others, and every sentence about something that stays out goes out as well; packages: nothing that publishes is started, only tested dry.
Push wip-join-projects-for-0-2-0 after every branch that is in, with a table in WORK-REPORT.md: branch, commit, in or out, why, tests. Take what is ready by 18:00 UTC today, finish by 20:00 UTC.

Also take in patches/nothing-removed-with-half-read-knip-settings.patch of origin/wip-stranger-tries-0-1-11: without it, deadcode --fix --allow-remove-files deletes files in use when a knip.ts computes its lists. Run its tests, and both clippy jobs also for the build without the optional languages.
