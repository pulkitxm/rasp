# join-languages-for-0-2-0 (WK12)

**State: work in progress.** Base: `origin/wip-read-the-new-base` (c870b326), which is 8274f3c7 with the repairs of both readings of it.

## What is in

| Branch | State taken | In | Why, and what was decided | Tests |
| --- | --- | --- | --- | --- |
| js-rules-check-5-done | 32292814 | in, 26 commits | READY | pending |
| links-and-php-repaired-9 | 229a59da of `-next`, and two test repairs of 2bb8aed0 | in, 43 commits | links and PHP without a download | pending |
| editors-battle-5-done | c3ed7e93 | in, 9 commits | | pending |
| steady-type-checks-5-done | as it stands on rows-finished-b-8 (ca3c3bdb), and 8d8aca26 of -7 | in, 43 commits | its clippy commit was there already | pending |
| upgrade-to-0-2-0-5-done | 5e4d8cd6 | in, 8 commits | READY. `ignore:` passes `no-comments` only in Dart; the two lists of comments that tools read are joined | pending |
| rows-finished-a-10, -next | 1e39bc6f to 32b2cc21 | in, 6 commits; f2f47d54 is out, e2305a6d of the base repairs the line ends of fixes already | the other two were there already | pending |
| css-and-html-rules-check-5 | f540ec7f | in, 54 of 55 commits | READY. 7d595f56 is out: the base repairs the same with `change_between` | pending |
| own-translations-2 | f0fa0314 | in, 5 commits | READY. `Files::save` keeps the line ends and links of the base, and puts everything back after an error | pending |
| no-lost-words-code, no-lost-words-web | 851d3d38, 87d939b4 | in, 12 commits | the repairs are in the base; new are only the two programs that compare words | pending |
| battle-format-0-2-0 | 13978a1d | in, 30 commits | READY. The page of the battle test stays as it is on main, because it needs a new full run | pending |
| own-shell-rules-2 | 0655780e | being joined | the tests about external programs have to leave both ShellCheck and mago | |
| js-rules-check | 5de708dd | being joined | a second check of the same rules; what it has more is taken over | |

## Checks

The test build of the joined state on the repaired base runs. `cargo fmt --all --check` is clean; clippy of the whole workspace was clean before the move.

