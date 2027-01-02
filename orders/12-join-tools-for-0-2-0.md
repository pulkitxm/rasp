# join-tools-for-0-2-0

Base: origin/settings-with-all-reviews, later origin/check-the-new-base as soon as that is there with a READY line (move over with git rebase --onto or merge-tree, by content). You join finished work of others into one branch for 0.2.0. Nothing is merged to main from here; the coordinator does that.

Your part: strict-and-clean-2, yaml-and-markdown-rules-2, steadier-tools-2, windows-and-signals-2, say-why-on-top-8, cached-behind-a-setup-task, own-commands-start-nothing-5, open-points-of-the-review-8, faster-and-smaller. Each may exist as <name>, wip-<name>, or with -next.
For each: take it when its WORK-REPORT.md ends with READY, or when its newest state builds and its tests pass. Read its report and its history for READ-FIRST*.md (git log --all -- READ-FIRST.md): an independent reader has left a list there; check in the code that each point is repaired, and repair what is open. Clean commits only: no "work in progress", no WORK-REPORT.md, WRAP-UP.md, READ-FIRST*.md, NOTES.md, FOR-THE-INTEGRATOR.md, patches/. Where two branches repaired the same, keep the one that the tests of both accept.
After each branch: build, clippy, the tests of both areas. At the end the whole test suite and scripts/bench.py count (limit 3 % against origin/main).
Known decisions: YAML and Markdown rules only with the points 1, 2, 3 and 5 of their reader repaired; strict only with 1 to 6; "why a task ran again" must not store digests of secrets that can be guessed; of faster-and-smaller leave c20525ff4 out when the musl programs are not proven.
Push wip-join-tools-for-0-2-0 after every branch that is in, with a table in WORK-REPORT.md: branch, commit, in or out, why, tests. Take what is ready by 18:00 UTC today, finish by 20:00 UTC.
