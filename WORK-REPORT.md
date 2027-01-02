# Work report: rasp audit web against Lighthouse (AUD5)

Base: settings-with-review. Every test, log and measurement named below ran on one Linux machine with 4 cores.

## How it was compared

- 47 static sites and example apps, all public, taken from npm and PyPI packages and from project starters, built where they need a build, and served locally: 98.css, XP.css, the HTML5 boilerplate, 17 templates of Start Bootstrap, 5 templates of Creative Tim, Spectre, reveal.js, impress.js, Swagger UI, TodoMVC with four of its examples, Vite with 7 frameworks, Next.js, Astro, Docusaurus, VitePress, MkDocs with two themes, Sphinx with two themes, Pelican and pdoc.
- 51 pages, each on the phone and the desktop setting: 102 pairs. Each side measured three times with the same Chrome: plain Lighthouse 13.9.1 from its own API, and rasp. Under rasp the raw report of every run was kept too, so the numbers of rasp could be checked against the report they come from.

## What the comparison says

COMPARISON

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

One run, desktop, real Chrome. "Before" is the base.

| Page | Before | Now |
|---|---|---|
| endless redirects | told to keep the window in the foreground | 37 s, it redirects again and again and never ends on a page |
| a script that loads the page again and again | 240 s, bare timeout | 6 s, the page does not stay, it loaded 20 times in 3 seconds |
| a reload after each load | no performance score, passed | 12 s, the same message |
| no answer at all | bare timeout | 190 s with `--timeout 60`, the server did not answer within 60 seconds |
| a script that never stops | 240 s, bare timeout | 78 s with `--timeout 70`, a script of the page never stops, tried once |
| a worker that never stops | 240 s, bare timeout | 150 s with `--timeout 70`, the page was loaded but did not come to rest. Plain Lighthouse does not end either |
| a script that fills the memory | bare timeout | ends at the time limit with the same reason |
| download, attachment, PDF | told to keep the window in the foreground | 37 s, the server sends it as a download and not as a page, with its type |
| plain text | not HTML, tried twice | 8 s, tried once |
| status 204, broken gzip, cut answer | internal text of Lighthouse | 47 s, 38 s and 108 s, each with its reason |
| refused certificate, unknown host, no HTTP | internal text of Lighthouse | 44 s, 88 s and 91 s, each with its reason |
| 180 MB of HTML | "pageStacks is not iterable" | 79 s, the audit charset broke, with the message of Chrome |
| a page that leaves for a dead address | it did not paint anything | it leaves for an address that Chrome could not open |
| consent banner, service worker, alerts, popups, polling, endless video, 200,000 elements | scores | scores, and the pages that never come to rest now carry the warning of Lighthouse |

No browser and no scratch folder was left behind after any of these runs.

## --fix

FIXES

## Budgets, several pages, rasp ci and the cache

Checked with real browsers on a folder with three pages: budgets for scores and sizes, harder budgets on saved results, one changed page, shards and their merge, `rasp run` with an audit task, and `rasp ci`. An unchanged run takes about 0.1 s, one changed page measures only that page, another browser version measures everything again.

## Checks

CHECKS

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
