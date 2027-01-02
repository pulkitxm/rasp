# Work report: rasp audit web against Lighthouse (AUD5)

**State: unfinished, ended early by WRAP-UP.md.** All repairs below are committed on this branch and have tests. Not done: the instruction count, the whole test run to its end, the quiet repeat of the comparison, and the push of the final branch `audit-web-battle-5`. The list is under "Half done".

Base: settings-with-review. Every test, log and measurement named below ran on one Linux machine with 4 cores.

## How it was compared

- 47 static sites and example apps, all public, taken from npm and PyPI packages and from project starters, built where they need a build, and served locally: 98.css, XP.css, the HTML5 boilerplate, 17 templates of Start Bootstrap, 5 templates of Creative Tim, Spectre, reveal.js, impress.js, Swagger UI, TodoMVC with four of its examples, Vite with 7 frameworks, Next.js, Astro, Docusaurus, VitePress, MkDocs with two themes, Sphinx with two themes, Pelican and pdoc.
- 51 pages, each on the phone and the desktop setting: 102 pairs. Each side measured three times with the same Chrome 159.0.8154.107: plain Lighthouse 13.9.1 from its own API, and rasp with the 13.9.0 it pinned then. That rasp was an early build of this branch, before the new pins and with the first version of repair 2. The comparison was not repeated with the final build. Under rasp the raw report of every run was kept too, so the numbers of rasp could be checked against the report they come from.

## What the comparison says

100 of the 102 pairs count. The other two are pdoc, whose page leads to a JSON file, which rasp refuses with that reason. Medians of three runs on each side:

| Category | Same score | Mean difference | Largest |
|---|---|---|---|
| Accessibility | 100 of 100 | 0 | 0 |
| SEO | 100 of 100 | 0 | 0 |
| Best practices | 99 of 100 | 0.23 points | 23 |
| Performance | 73 of 100, 83 within 1 point, 92 within 3 | 0.84 points | 18 |

- Single audits: 15,398 of 15,400 passed or failed the same way in at least one run of each side. The two others are `bootup-time` and `forced-reflow-insight`, once each, both of which depend on time.
- The numbers that rasp prints are the medians of the raw reports in 100 of 100 pairs, so nothing is lost or changed on the way.
- The spread of three runs is the same: 2.05 points for Lighthouse, 1.96 for rasp. Median ratio of rasp to Lighthouse: FCP 1.003, LCP 0.998, TBT 1.0, CLS 1.0, Speed Index 1.003.
- The one difference in best practices is Spectre on the phone: an embedded video sets cookies in some runs, in plain Lighthouse too, and the score is then 77 and not 100.
- Eight pairs differ by more than 3 points in performance: shop-homepage, spectre, swagger, todomvc-home, vite-lit and vitepress on the phone, swagger and xpcss on the desktop. Four of them (shop-homepage, todomvc-home, vite-lit, and swagger on the phone) spread by 5 points or more in one side alone. The likely cause of the rest is load: compilers ran on the same machine during most pairs, and the first 42 pairs, measured before that, had 35 the same, a mean difference of 0.24 and at most 3. This is not proven, because the quiet repeat was not run.

Audits that Lighthouse has and rasp does not show: only the six of the category agentic-browsing (agent-accessibility-tree, webmcp-form-coverage, webmcp-registered-tools, webmcp-schema-validity, llms-txt, ard-schema). It is not one of the four categories rasp scores, and five of the six do not apply to any of the compared pages. Not built.

## What was wrong and is repaired

1. **A new browser behind a script was not noticed.** With `chrome` set to a wrapper script, or to a link to a differently named file, the cache answered with the scores of the old browser. The print of the browser now holds what it says about its version. Proof: unit test `another_browser_behind_the_same_script_starts_again`; with two real versions of Chrome behind one script, `rasp audit web`, `rasp run` and `rasp ci` measure again after the switch and are answered from the cache without one (14.8 s, then 0.1 s).
2. **Hostile pages failed without a reason or after two full time limits.** A page that redirects in a circle was told to keep the browser window in the foreground. Downloads, refused certificates, empty and broken answers, status 204, servers that never answer and scripts that never stop now have a reason in plain words. What cannot get better is not tried twice, and a page that loads itself more than 20 times is stopped (6 to 12 s instead of 240 s). Proof: `tests/audit_hostile.rs` with a made-up browser, two unit tests, and the table below.
3. **The pins were one release behind**: Lighthouse 13.9.0 is now 13.9.1, Chrome for Testing 159.0.8154.107 is now 159.0.8154.112. The checksums were taken from the archives themselves, and the method was checked against the old pins. All six archives hold the program at the path rasp expects.
4. **Warnings of Lighthouse were shown nowhere but in the JSON of a result**, such as "The page loaded too slowly to finish within the time limit. Results may be incomplete." They are notes of the report now, one per warning, with the number of pages. Merging shards also dropped the notes of all shards but the last. Proof: `tests/audit_notes.rs`, a unit test in `merge.rs`.
5. **A page without a score in a category passed with a dash.** When an audit that counts breaks inside Lighthouse, the page is measured once more, and then counts as not audited, with the audit and the message. Proof: `tests/audit_notes.rs`, and the 180 MB page below.
6. **Audits that fail without costing points were left out**: images without a size, render-blocking requests, unminified and unused CSS, fonts that hide text, 17 different ones over the 50 compared pages. They are a list of their own below the problems, in the terminal, in Markdown, HTML and JSON (`minor`) and for agents. Points, budgets and the baseline did not change. Proof: `tests/audit_notes.rs`, unit tests in `problem.rs` and `merge.rs`.
7. **`--fix` said "rasp has no fix for it" and no more.** The line now has the places in the source and what to do by hand. Proof: unit test in `fix/outcome.rs`; on the Vite and React starter the contrast finding now names `src/App.tsx:26`.
8. **The built-in server sent PDF, sound, subtitle and bitmap files as plain bytes**, so a PDF in a frame became a download. Proof: unit test in `serve.rs`.
9. **A page whose script leaves for a dead address** was told that it did not paint anything. Proof: unit test `runtime_errors_fail`.

## Hostile pages

One run, desktop, real Chrome. "Before" is what the base says, where it was measured. "unable to reliably load" stands for two sentences of Lighthouse that name no cause. The times of the base were taken on a busier machine, so only large differences mean something.

| Page | Before | Now |
|---|---|---|
| endless redirects | told to keep the window in the foreground | 37 s, it redirects again and again and never ends on a page |
| a script that loads the page again and again | 240 s, bare timeout | 6 s, the page does not stay, it loaded 20 times in 3 seconds |
| a reload after each load | no performance score, passed | 12 s, the same message |
| no answer at all | 189 s with `--timeout 60`, bare timeout | 190 s with `--timeout 60`, the server did not answer within 60 seconds |
| a script that never stops | 240 s, bare timeout | 78 s with `--timeout 70`, a script of the page never stops, tried once |
| a worker that never stops | 240 s, bare timeout | 150 s with `--timeout 70`, the page was loaded but did not come to rest. Plain Lighthouse does not end either |
| a script that fills the memory | not measured | ends at the time limit with the same reason |
| download, attachment, PDF | 72 to 74 s, unable to reliably load (ERR_ABORTED) | 37 s, the server sends it as a download and not as a page, with its type |
| plain text | 16 s, not HTML, tried twice | 8 s, tried once |
| status 204, broken gzip, no bytes at all | 72 to 78 s, unable to reliably load (ERR_ABORTED, ERR_CONTENT_DECODING_FAILED, ERR_EMPTY_RESPONSE) | 47 s, 38 s and 83 s, each with its reason |
| refused certificate, unknown host, no HTTP | 77 s, 79 s and 84 s, unable to reliably load (ERR_CERT_AUTHORITY_INVALID, ERR_INVALID_HTTP_RESPONSE), DNS servers could not resolve the domain | 44 s, 88 s and 91 s, each with its reason |
| 180 MB of HTML | "pageStacks is not iterable" | 79 s, the audit charset broke, with the message of Chrome |
| a page that leaves for a dead address | 85 s, told to keep the window in the foreground | it leaves for an address that Chrome could not open (proven by the unit test, not run again with real Chrome) |
| consent banner, service worker, alerts, popups, polling, endless video, 200,000 elements | scores | scores, and the pages that never come to rest now carry the warning of Lighthouse |

No browser and no scratch folder was left behind after any of these runs.

## --fix

30 of the sites as plain HTML folders tracked by git, 28 of them with `--unsafe`, and seven example apps with their real build (`--build`): four Vite starters, Next.js, Docusaurus and VitePress. One page each, both form factors. Screenshots of the whole page on a phone and a desktop, before and after.

- 174 fixes made and kept, 2 undone. Every build passed.
- Scores: accessibility, best practices and SEO are not lower on any site. Performance is lower on three, by 1, 1 and 2 points, which is within the spread of two runs; it is higher on 14, for example 74 to 99 on the phone.
- Pictures: no page looks different. Most are the same pixel for pixel, the others differ in under 0.01% of the pixels or as much as two pictures taken before the fix. Two need a word: a chart of SB Admin 2 is drawn one or two pixels lower, because its font now arrives after the text is shown, and one picture of impress.js, 12,303 pixels wide, lacks a tile that the browser did not draw.
- **Found here and repaired: two harmless fixes were undone on Spectre**, because best practices of that page go from 96 to 77 and back by themselves (an embedded video sets cookies in some runs, in plain Lighthouse too). A drop of best practices is now measured again before it undoes a fix, as it was for performance. Proof: `best_practices_that_change_by_themselves_do_not_undo_a_fix` in `tests/audit_fix.rs`, which also checks that a drop that stays still undoes the fix.

## Budgets, several pages, rasp ci and the cache

Checked with real browsers on a folder with three pages: budgets for scores and sizes, harder budgets on saved results, one changed page, shards and their merge, `rasp run` with an audit task, and `rasp ci`. An unchanged run takes about 0.1 s, one changed page measures only that page, another browser version measures everything again.

## Checks

Passed:

- The unit tests of `audit::` and every audit test file, among them audit_fix (200), audit_remeasure (20), audit (14), audit_hostile (3), audit_notes (3), audit_warm_up (3). Some of them ran before the last three commits; audit_fix ran on the last one.
- As a user who is not root: honest_files (30), audit, audit_notes, audit_hostile, audit_remeasure, audit_github.
- `cargo fmt --all --check` on the final tree. Clippy for Linux, and for Windows and macOS through `scripts/clippy-elsewhere.py`, before the last commit in `fix/trial.rs`. Plain `cargo check --target x86_64-pc-windows-msvc` cannot run here, because the crate psm needs an assembler for Windows.

Stopped before its end: `cargo test --workspace --no-fail-fast`, after 508 test programs. 495 passed, 13 had failures, 29 tests in all. 27 need knip and one needs vulture, which are not installed here. The last is `only_a_blank_line_after_a_node_stays_a_blank_line` in `tests/fmt_js_unformatted.rs`, a comparison of the formatter with prettier. This branch changes nothing in the formatter, but whether the test also fails on the base was not checked.

## Half done

1. **Instruction count (`scripts/bench.py count`, limit 3%): no result.** Both release builds were made as in the job "No command gets slower", the count was stopped before it printed anything. It must run before this is merged.
2. The workspace tests from the 509th program on, with knip and vulture installed, and the prettier test above on the base.
3. Clippy for all three systems once more on the last commit.
4. The eight pairs above on a quiet machine with the final build, and a comparison of several pages of one site.
5. The ignored tests that need a real browser (`audit`, `audit_sites`, `audit_worker`, `audit_cleanup`) with the new pins.
6. `--fix` on Spectre once more with the last repair. So far only the made-up test proves it.
7. The final branch `audit-web-battle-5` is not pushed, and this report has no READY line for that reason.

## Still open

- The category agentic-browsing of Lighthouse is not read, see above.
- A page with an endless worker needs its time limit twice, because nothing tells it apart from a slow page.
- A browser that is updated behind a wrapper script while an audit runs is noticed by the next run, not by this one.

## For the release notes

- `rasp audit web` measures with Lighthouse 13.9.1 and Chrome for Testing 159.0.8154.112. Saved results are measured again once.
- A page that gets no score in a category fails the audit now, even without a budget.
- The report lists the audits that fail in Lighthouse without costing points, and the warnings of Lighthouse.
- Pages that cannot be audited say why, and hopeless ones are given up sooner.
- `--fix` says what to do by hand about what it leaves.
- A browser behind a wrapper script is measured again after an update.
