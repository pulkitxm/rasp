# Work report: rasp audit web against Lighthouse (AUD5)

Base: settings-with-all-reviews (8274f3c7). First comes "Write six places of the new base as clippy asks", which repairs five clippy errors in the program and one in a test that the base has. The branch agents-use-rasp-5-done starts with the same commit, so a merge of both has it once. Both branches merge without a conflict.

There was no READ-FIRST.md for this branch. A new reader went through the whole change and proved nine faults; each is repaired in a commit of its own, see "What a new reader found".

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
- Eight pairs differ by more than 3 points in performance: shop-homepage, spectre, swagger, todomvc-home, vite-lit and vitepress on the phone, swagger and xpcss on the desktop. All of them but spectre spread by 5 points or more within the three runs of one side. A likely cause is load: compilers ran on the same machine during most pairs, and the first 42 pairs, measured before that, had 35 the same, a mean difference of 0.24 and at most 3. This is not proven, because the quiet repeat was not run.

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
| a script that never stops | 240 s, bare timeout | was 78 s with `--timeout 70`; since repair 6 of the new reader it is tried twice: a script kept the page busy |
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

## What a new reader found, all repaired

1. `--fix` kept a fix that lowered best practices, with exit code 0, when the second measurement came without that score. Proof: kind "lost" in `best_practices_that_change_by_themselves_do_not_undo_a_fix`.
2. A page that got no score stayed in the cache, so every later run failed without starting Lighthouse, for up to 30 days. Proof: `a_page_without_a_score_is_not_remembered`.
3. `--fix` kept a fix that made a page impossible to audit when that page had lacked one score before. Proof: `a_page_that_had_no_score_before_still_undoes_a_fix_that_breaks_it`.
4. A `timeout` of more than 24.8 days failed every page at once. Proof: `a_time_limit_of_months_does_not_end_at_once`.
5. A wrapper script whose program never answered `--version` held rasp back as long as that program lived (40 s in the trial). Proof: `a_browser_that_never_tells_its_version_is_ended_with_all_it_started`.
6. A page with one long task at the end of its time was called endless and got no second try. Proof: first case of `a_page_that_is_never_finished_says_what_it_was_doing`. An endless script therefore needs its time limit twice again.
7. A page whose content is all in a frame failed with the advice to keep the browser window in the foreground. Proof: `a_page_without_a_score_is_measured_again_and_then_fails_with_the_reason`.
8. Warnings of Lighthouse stood under "Left out" in report.md and report.html. Proof: `a_warning_of_lighthouse_is_told_once_for_all_pages`.
9. A score missing in the first measurement stayed missing although the second had it. Proof: `a_score_that_was_missing_comes_from_the_second_measurement`.

Also: the reason for a worker that stops answering named the limit with ten seconds too much.

## Checks

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: clean.
- The eleven audit test files and the unit tests of audit, child and store: 614 passed.
- Each test of the nine repairs fails with the program from before them.
- As a user without root: audit 14, audit_github 2, audit_hostile 4, audit_notes 4, audit_remeasure 20, all passed.
- With Chrome 159.0.8154.112 and Lighthouse 13.9.1, the tests that are ignored without them: one of `tests/audit.rs`, five of `tests/audit_cleanup.rs` and four of `tests/audit_sites.rs`, all passed.
- The whole suite as CI runs it, on a merge of this branch with agents-use-rasp-5-done: all 12,852 tests ran, once 8,072 passed before the time limit of an hour, then the rest. Two fail, and both fail on the base as well: `a_comment_and_a_reference_in_the_style_of_a_drawing_are_those_of_xml` (repaired on rows-finished-c-8) and `every_test_program_that_sends_a_signal_can_do_so_in_the_background` (repaired on check-the-new-base as fafec1b7).
- `scripts/bench.py count` against the base, same merge: no command needs more than 1.6% more instructions, `audit web` 0.0%, the program is 0.2% larger.
- Clippy for Windows finds one thing, in the base: `has_told_that_it_waits` in src/skipped.rs is not used there. check-the-new-base has the repair.

## Decisions

- A page without a score in a category fails, also where the base let it pass with a dash, for example a page of white text on white. The test `scores_and_problems_are_those_of_the_official_lighthouse`, which needs a real Chrome, expected the old answer and expects the new one now.
- A page that paints nothing itself and only holds a frame fails, like a page that paints nothing at all did before. The reason and the docs name `exclude`.

## Still open

- The category agentic-browsing of Lighthouse is not read, see above.
- A page with an endless script or worker needs its time limit twice, because nothing tells it apart from a slow page.
- A wrapper that does not answer `--version`, and a `.cmd` or `.bat` wrapper on Windows, still give the saved scores of the old browser after an update.
- A category without a score and without an audit that broke still passes with a dash. No real page is known that does this.
- A browser that is updated behind a wrapper script while an audit runs is noticed by the next run, not by this one.

## For the release notes

- `rasp audit web` measures with Lighthouse 13.9.1 and Chrome for Testing 159.0.8154.112. Saved results are measured again once.
- A page that gets no score in a category fails the audit now, even without a budget.
- The report lists the audits that fail in Lighthouse without costing points, and the warnings of Lighthouse.
- Pages that cannot be audited say why, and hopeless ones are given up sooner.
- `--fix` says what to do by hand about what it leaves. It undoes a fix that makes a score disappear, and measures a drop of best practices again before it undoes a fix for it.
- A page without a score is not kept in the cache, so the next run measures it again.
- A browser behind a wrapper script is measured again after an update.

READY f471ba3079695760109e8cc4a3259855399c870e
