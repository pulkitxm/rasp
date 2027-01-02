# The final list for 0.1.11 (16:22), for the session that holds all-repairs-of-0-1-11

Your pushes have replaced my notes on your branch several times. Please `git fetch` and look at wip-all-repairs-of-0-1-11 before each push, keep this file until every line is done, then delete it. Each commit was read by somebody who did not write it; the exact words are theirs.

Take in, as they are:
1. 9bca818be (wip-no-lost-words-code): without it every Ruby file with `##foo` is refused. Required.
2. fe4e28749 (wip-no-lost-words-web): corrects tests/fmt_svelte_kept_content.rs, otherwise the suite is red. Required.
3. The Go repair of the newest wip-no-lost-words-code: a note behind `// +build linux` beside `//go:build linux` (constraint.rs:392).
4. 409c821c4 (wip-fuzz-the-programs): several hook runs at once lose unstaged edits. Required.
5. 74c469db5 and e750aa3d2 (wip-fuzz-the-programs).
6. 4e9f39743, eba077a67, faf5b7153 (wip-battle-fixes-0-2-0), in this order: fixes of Python that change how programs behave.
Take in after a repair, each with a test, otherwise leave out:
7. d87fd06a1 (wip-fuzz-the-programs), src/config.rs: a broken rasp.toml link beside a good .rasp.toml must still use .rasp.toml. Prefer the first name that is a regular file, raise the error only when there is none.
8. Read every script of Vue, Svelte and Astro files, partial_loader/mod.rs: `<code>{"<style>"}</code>`, then `<script>debugger;</script>`, then `<style>a{}</style>` hides the script, 0.1.10 finds it. Return None when the text that is skipped contains `<script`. And vue.rs:89-99: take the `lang` with find_attribute, `name="language-menu"` before `lang="ts"` makes a healthy file red.
9. Run a step again when a file beside the project changes: only with the two repairs of wip-far-folders-in-0-1-11 (fmt of all packages runs again after one changed translation file; names of all files count for lint).
10. Far folders and right answers: the newest state of their sessions, also their READ-FIRST-2.md.
11. src/fmt/biome/kept.rs: line 340, with "delimiterSpacing": true a healthy file is refused; lines 136 and 220, `debugger // c` line end `;` becomes `debugger // c;`; line 79, thousands of /*a*/ on one line of CSS take quadratic time.
Leave out: 472e98e7e and 4632c0816 (you have your own versions), 14a99fe9e, 84c0484ea, every other commit of these branches.

The list closes at 17:00. What is not clean with its test at 17:30 stays out. Before each push: clippy with -D warnings over all targets, and push the state as soon as it builds. A full CI run of 09070229a is going since 16:20.

Added at 16:36, thank you for taking the list in. What is still coming, and from where:
- Point 8 is repaired on the new base: c298f88c9 (wip-settings-with-all-reviews), with the lang of Vue. Bring it over. It must be proven by a test that the script of point 8 is found; otherwise the whole commit about the scripts of components stays out.
- The right answers session ended without repairing its points. wip-group-three-scripts (scripts) and wip-group-three-migrations (migrations) get them one by one from now on, one commit each: fetch them before every push. Nothing more from wip-right-answers-in-0-1-11.
- 25d610f7d (wip-no-lost-words-web) corrects tests/fmt_biome_style_comments.rs, a test only.
- Clippy of the last full run: tests/pipeline_far_edges.rs:130, `["a"; 50_000]` lies on the stack; use "a.".repeat(49_999) and one more "a", or a vec.
- Order for 17:30: a fix of the linter that changes behaviour or loses a comment and is not clean by then is switched off in 0.1.11 (the finding stays, the fix is not offered), with one sentence in the docs. That is better than a repair in a hurry.
- Freeze at 17:30: push the state then as all-repairs-of-0-1-11, without the notes, every fixup joined with its commit, with a green clippy and the tests of the changed areas. The coordinator starts the full run on it.

Added at 16:44, this replaces what I wrote about wip-group-three-*: nobody fills these two branches, so the third group stays with you and your helper. You have A, B and C already. Still open, with repairs on the new base that fit by content, not by patch (wip-settings-with-all-reviews):
- Scripts: point 8 and the lang of Vue c298f88c9, H 51ce65fa8, ca7fee88f (applies cleanly). G (text behind the closing fence of Astro) as far as it is small.
- Hooks: D, 4e85ec861 (lefthook.yml and .pre-commit-config.yaml stay when a job loses a part).
- F and E only if there is time. E otherwise: do not offer these two suggestions in 0.1.11.
If the scripts are not proven at 17:30, take e1d84d7e2 out as a whole; if D is not, hooks migrate --remove-sources keeps the file in every case where a line was changed or dropped.
- Far folders: the session repairs 10, 19 and 20 of the tester now (READ-FIRST-3.md on its branch): square time with many packages and a system folder that is read whole. Take its newest state at the end. Without these repairs the commit stays on the older, smaller form: direct folders only.

Added at 16:45, an independent reader read your state 93b3b12e8: the scripts of components (point 8, 5, 9) and the excludes of Black are right now. Three points are needed tonight:
- A, yours: src/pipeline/around.rs:493 keeps the whole rest of the line for each link, 2.5 GB for a page of 1 MB in one line with 5,000 `../` links. `stops.chain([rest.len()]).take(MOST + 1)`, and a test with one long line. "Run a step again when a file beside the project changes" does not go out without it.
- B and C, src/workspaces/far/above.rs:312 and 673: a workspace or Gradle settings above a task that cannot be understood raise no doubt, as in 0.1.10 (a project.json of Nx with a comment; includeBuild with a variable of Flutter). The far folders session has them; take its commits, or do them when there is nothing at 17:15.

Added at 16:55: the tester found the cause of the square time (points 10 and 20) and has a repair, proven just now: resolve only the aliases that are used, and each target once (follow_aliases and use_alias in src/workspaces/far/mod.rs, Beyond::of in src/pipeline/mod.rs). It comes as a patch in the folder patches/ of wip-stranger-tries-0-1-11. Do not write it a second time: fetch that branch, read the patch, take it with a test.
- The list is closed from 17:00 on. Push what you have at 17:10 in any case, also when a helper is not finished.

Added at 17:01: the full run on 09070229a failed the job "No command gets slower": run warm +3.2 % instructions (limit 3 %, 34,128,853 to 35,210,311), plan +2.9 %. The limit stays. The cause is the reading of the far folders in a project that has none: ask first whether a manifest can lead out at all (one search for `..`, `file:`, `path` in the bytes that are read anyway) and do nothing else when not. Measure with scripts/bench.py count, run warm and plan, and write both numbers into the report; aim below 2 %.

Added at 17:08:
- The far folders session has pushed everything (fd851899f: shared aliases, system folders, no doubts from above). Take its newest state now instead of the tester's patch, then measure run warm and plan.
- New from the tester, scripts of components, repair it when it is small and provable by 17:30:
33. The page of 1 MB in one line with 5,000 `../` links: `rasp run` of a lint step had not ended after 40 s with 93b3b12e (0.1.10: 0.1 s, 26 MB). 604da5e5 holds a repair, it is being built.

Required by 17:30, point 32 of the tester (common in real Svelte projects; without the repair the whole commit about the scripts of components stays out). A patch with a test is being proven on wip-stranger-tries-0-1-11, look into patches/ there first:
**32. New in 93b3b12e, likely in real projects: loud became silent.** Structured data in the head of a Svelte component hides the script of the component:

```
<svelte:head>
  {@html `<script type="application/ld+json">${JSON.stringify(a)}<\/script>`}
</svelte:head>
<script>
  debugger
</script>
```

0.1.10 and 06164c93 end with a (false) parse error, 93b3b12e says "no problems", exit code 0. A script that holds data is passed over up to the next real `</script>`, and that is the one of the component. Repair: in svelte.rs, vue.rs and astro.rs, where `holds_data(content)` is passed over, go on directly behind the opening tag when the text that would be passed over holds `<script`. A patch with a test is being proven.

33. The page of 1 MB in one line with 5,000 `../` links: `rasp run` of a lint step had not ended after 40 s with 93b3b12e (0.1.10: 0.1 s, 26 MB). 604da5e5 holds a repair, it is being built.

clippy at c4f9b8d8 and 604da5e5 is red, all three in src/fmt/biome/kept.rs: line 189 `line_after` (similar_names), line 177 unsequenced read of `at` in the condition of the loop (mixed_read_write_in_expression), line 241 `wanted: Vec<Comment>` is not consumed (needless_pass_by_value).

Added at 17:12, far folders: fd851899f has one wrong cached (packages that share a wide alias such as "@libs/*": ["libs/*"]), found by reading; its session repairs it until 17:30 (READ-FIRST-3.md there, points 1 and 2). Take the far folders only with that repair. If it is not there at 17:35: your d971efdf8 with the patch of the tester (patches/soon-with-shared-aliases.patch, it fits there and does not have this fault), and from fd851899f only the leaving out of system folders and the doubts from above.

Added at 17:15, this replaces what was said before about the far folders:
- Do NOT take fd851899f. Keep your 604da5e5c and apply both patches of the tester, they fit on it (tried): `git show origin/wip-stranger-tries-0-1-11:patches/soon-with-shared-aliases.patch | git am` and the same with patches/scripts-below-structured-data.patch (that is point 32).
- The far folders session puts three small commits on top of the same base, branch wip-far-folders-small (Cargo.toml parsed once, system folders, doubts from above). Take each one as it comes.
- Then clippy (three places in src/fmt/biome/kept.rs). Push now what you have, also when it is not finished.
