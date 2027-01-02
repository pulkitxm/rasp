# join-projects-for-0-2-0 (WK13)

Work in progress. Nothing here is merged to main; the coordinator does that.

Base: `wip-read-the-new-base` at c870b326 (holds `wip-check-the-new-base` too). The repair of the shared memory of far folders (READ-FIRST-SHARED-MEMORY.md) is in it.

| branch | taken at | in or out | why | tests on the joined tree |
| --- | --- | --- | --- | --- |
| packages-repaired-10 and -next | 6fc67f9f, e8425bbb | in | READY | being built |
| smaller-gaps-repaired-10 and -next | bc48e3e7, 7b813d63 | in | READY | being built |
| deploy-and-own-ci-5 | 0f998a36 | in | READY | being built |
| rows-finished-c-8 and -next | 7e953c51 | in | READY | being built |
| audit-web-battle-5-done, agents-use-rasp-5-done | newest | in | finished work | being built |
| wide-sweep-green | 7a7a37b9 | in | builds | being built |
| migrate-battle-5 | newest | in | builds | being built |
| battle-fixes-0-2-0 | 3266dfcf | in, with 38f59c317 | fault and repair shown with the real @oxlint/migrate 1.98.0, ESLint and oxlint | being built |
| fuzz-the-programs | newest | in, 26 of 31 commits | four are in the base already, one is a report | being built |
| fuzz-before-0-2-0 | 70b1a52d | in | READY | being built |
| new-projects-sweep | e955c9c5 | in | READY | being built |
| the knip patch of wip-stranger-tries-0-1-11 | 2c9f6ac7 | in | asked for by the order | being built |
| docs-for-0-2-0 | 4d23e2e8 | not yet, comes last | describes the others | |

`cargo clippy` of the CI job (whole workspace, all targets, `-D warnings`) was clean on the joined tree before the last move of the base.
