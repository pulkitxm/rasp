# AUD: rasp audit web on public sites

Branch `audit-far`, on top of train-ci-parts 4773365 (which holds BASE c1f7ce4673daa4e6a937c5eea334bd3651c401fd). When the work ended origin/main (027838e) did not hold #982 yet.

In short: 61 sites and example applications, 7 faults found and fixed, all of them in what `rasp audit web` reports; one of them also made `--fix` leave a page that it can repair. The fix engine itself held: every fix that rasp kept changed the source and not the built file, kept the pictures of the page, and raised what it promises. No crash and no lost text was seen.

## Projects

GitHub access of the session was limited to pulkitxm/rasp, so no repository of others was cloned. The projects came from npm, PyPI and RubyGems. A registry names no commit, so the exact version stands in its place. All copies were deleted.

| Kind | Projects |
| --- | --- |
| Plain HTML | startbootstrap agency 7.0.12, business-casual 7.0.9 (built and plain), clean-blog 6.0.9, creative 7.0.7, freelancer 7.0.7, grayscale 7.0.6, landing-page 6.0.6, modern-business 5.0.7 (built and plain), new-age 6.0.7, resume 7.0.6, sb-admin-2 4.1.4, simple-sidebar 6.0.6, stylish-portfolio 6.0.6, logo-nav 4.1.1; reveal.js 6.0.2, impress.js 1.1.0, html5-boilerplate 9.0.1, gentelella 4.2.2 |
| Astro | @astrojs/starlight 0.43.4, paperastro 2.1.0, schema-driven-astro-starter 0.1.3 |
| Next.js | create-next-app 16.5.3: app router, app router with Tailwind, pages router |
| Vite | create-vite 9.4.2: vanilla, react, vue, svelte, solid, preact, lit, qwik |
| SvelteKit | sv 1.12.1: minimal and demo |
| Hugo 0.172.1 | @docsy/theme 0.18.1, one small theme written here |
| Jekyll 4.4.1 | minima 2.5.2, just-the-docs 0.12.0, cayman, minimal and slate 0.2.0, chirpy 7.6.0, minimal-mistakes 4.28.1, hydejack 9.2.1 |
| Documentation | docusaurus 3.10.2, vitepress 1.6.4, mkdocs 1.6.1, mkdocs-material 9.8.3, honkit 8.1.0, typedoc 0.28.20, Sphinx with the docs of flask 3.1.3, click 8.5.1, jinja2 3.1.6 and werkzeug 3.1.9 |
| Others | eleventy 3.2.0, hexo 8 with landscape 1.1.0, redefine 2.9.0, reimu 1.12.7 and cosy 2.1.2 |

Live pages: iana.org, astro.build, vite.dev, svelte.dev, gohugo.io, jekyllrb.com, nextjs.org, docs.python.org/3, doc.rust-lang.org/book, docs.rs, pypi.org, w3.org, sqlite.org, bundler.io, rubygems.org, developer.mozilla.org.

Seven more packages did not build with current tools and are not counted: astro-cactus, astro-papyrus, astro-blogtown, astro-starter, hugo-afterdark, hugo-hylda, hugo-jest.

## Results

Official tools: Lighthouse 13.9.0 (the version that rasp installs), run by a script of its own without rasp, and axe-core 4.14.1 (the version that this Lighthouse uses).

| Check | Before | After |
| --- | --- | --- |
| Static pass on 61 sites, up to 3 pages each compared with axe (image-alt, html lang, title, zoom) | zoom missed on all 5 pages of chirpy, else equal apart from the differences named below | equal apart from the differences named below |
| Static findings on the 61 sites | 1758 | 1763, the 5 of chirpy; no other line of the output differs |
| Static pass on the HTML of 16 live pages against axe | not run | equal on every rule that both have |
| `rasp audit web` against plain Lighthouse on 12 live pages (accessibility, best practices, SEO) | not run | the same 36 scores |
| `--static-only --fix --unsafe` on 61 sites | 12 sites fixed, 49 with nothing that rasp can fix or no finding, each with its reasons | the same, and chirpy is fixed too |
| `--fix`, then `--fix --unsafe`, with Lighthouse on 26 sites | no fix undone | run with BASE; the four sites whose fix the change touches were run again with `--static-only` |
| chirpy, accessibility by plain Lighthouse | 77, and `--fix` said nothing about the zoom | 84 after `--fix --unsafe`; `_includes/head.html` changed, pictures equal |

What `--fix` raised, measured by plain Lighthouse before and after:

| Site | Source that changed | Result |
| --- | --- | --- |
| reveal.js | index.html | accessibility 91 to 100, `meta-viewport` passes |
| hydejack | _includes/head/meta-static.html | accessibility 78 to 86, `meta-viewport` passes |
| eleventy | _includes/base.njk | accessibility 65 to 71, `viewport-insight` passes |
| business-casual (plain) | the HTML pages | `font-display-insight` and `unsized-images` pass |
| impress.js | index.html | `font-display-insight` passes |
| starlight | src/content/docs/index.mdx | `unsized-images` passes |
| sb-admin-2 | index.html | `font-display: swap`, preconnect, noopener; performance 76 to 91, partly noise |
| paperastro | src/components/BaseHead.astro | preconnect that Lighthouse names; score equal |
| Jekyll theme minimal | _sass/fonts.scss | `font-display: swap` four times |
| own Hugo theme | layouts/_partials/head/js.html | `defer`, static finding gone |
| create-vite vue with `minify: false` | vite.config.ts | performance 99 to 100, `unminified-javascript` passes |
| one page with every fault that rasp repairs | index.html and a.css | 12 fixes; accessibility 69 to 92, best practices 88 to 96, SEO 73 to 91 |

Pictures: every page was taken at 1350 and 412 pixels before and after. Where a fix was made they are equal, but for these: the eleventy page and three test pages of impress.js get a viewport, which changes the phone view as the documentation says; adding a doctype ends quirks mode, also as documented (both only with `--unsafe`). Pages that differ from run to run without any fix (gentelella, impress.js, redefine, the SvelteKit game) were taken twice or had no changed line.

Random test of `image-dimensions`: 2100 made-up pages with random CSS (layers, media, containers, flex, grid, floats, positions, tables), boxes measured at 3 widths before and after `--fix`; in 750 of them that were counted, 216 images got a size. No image moved or changed its size. With `--unsafe` only pages without a doctype moved, as documented. In a few pages an empty link of zero size was measured at another place, one of them a page that no fix had changed; measured again, old and new agree.

Planted faults in Next.js, Docusaurus, VitePress and four Vite applications: `pages/index.tsx`, `docs/intro.mdx` and `docs/markdown-examples.md` were repaired in the source. A tag that carries nothing but the misspelled ARIA attribute is left with "did not find its source", which is careful and not wrong.

## Faults and fixes

One commit each, each with a test that fails without it (tried).

1. **Wrong line.** A tag inside `<noscript>`, `<textarea>`, `<iframe>`, `<title>` or `<xmp>` moved the line of every later tag of that name, so image, script, link and viewport findings named a line above the real one. Shown with a page that has a tracking pixel in `<noscript>` before an `<img>`: `rasp audit web . --static-only` said line 12, the image was on line 14.
2. **Zoom block missed.** `content="width=device-width, user-scalable=no initial-scale=1"`, as in the Jekyll theme Chirpy 7.6.0, passed without a word; browsers and axe divide the parts by spaces too. `--fix` now removes only the part that blocks and keeps its neighbours.
3. **Blocking CSS missed** on a page with `<base href>`: the stylesheet was looked for next to the page, not found, and not counted. `<base href="/">` is what prerendered Angular pages have.
4. **Missing title missed.** A page without `<title>` passed `document-title` when an inline SVG had a `<title>` of its own. axe and Lighthouse report it.
5. **Wrong finding.** `<script type="text/plain" src>` (cookie consent) and `type="text/partytown"` were called render-blocking. A browser does not run them.
6. **Wrong finding.** `rel="alternate stylesheet"` counted into the blocking CSS.
7. **Contradiction in the message.** `rasp audit web site --fix` with Lighthouse printed `aria-role this fix needs --unsafe` and, for the same tag, `aria-roles rasp has no fix for it`. The same held for `aria-valid-attr`. The second line is gone when the first says it, and else reads "rasp is not certain of a fix".

## Known differences, not changed

- `image-alt` is reported for an image that is hidden (`hidden`, `aria-hidden` on a parent, slides of reveal.js) and for one with only a `title`; axe leaves these out. The rule text of rasp asks for alt on every `<img>`, and HTML does too.
- Images in `<template>` are reported, since a declarative shadow root shows them.
- `viewport-zoom` follows the limit of Lighthouse (maximum-scale below 5); the axe rule `meta-viewport` starts below 2.
- The static pass sees no page that a script draws (Vite applications); there the Lighthouse pass finds the faults and `--fix` has no source for them.
- impress.js sets `user-scalable=no` by script; only Lighthouse sees that.
- The `200.html` of SvelteKit has no title until its script runs, and the static pass reports it, while Lighthouse leaves the page out. `[audit.web.static] exclude` takes it out.
- Audits without weight (`valid-source-maps`, `label-content-name-mismatch`) are not listed, as the problems are listed by the points that they cost.
- A theme without a single HTML page (hexo with cosy, whose pages are empty files) ends with exit 0 and a note that names the 7 empty pages.
- 200000 nested `<div>` take more than 40 seconds in the debug build, before and after. Not a real page.

## For others

Nothing was found outside `src/audit`. As the brief says, train-ci-parts did not build with `--no-default-features` at BASE; that was not looked at.

## Checks

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: clean on the pushed commit.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`: passes, run before the last rebase. The container has no MSVC, so the C parts of the dependencies were replaced by empty objects; the Rust code is checked in full, nothing was linked or run.
- Pushed commit: the 239 unit tests of the area, audit 13, audit_cleanup 5, audit_fix 199, audit_github 2, audit_pages 33, audit_remeasure 19, audit_sites 29, audit_worker 2 and watch 80 pass, and so do the 9 tests of the area that are ignored without a real Lighthouse and Chrome.
- `cargo test --workspace --no-fail-fast`, run once on train-ci-parts f0d11bc with the same changes: 7791 passed, 97 failed in 16 files. All 97 compare with official tools that the container lacked or had in another version (knip, vulture, oxlint, ruff, ripgrep, prettier). With the versions of `.github/actions/parity-tools` from npm, PyPI and crates.io all 16 files pass, but for `help` and `help_short` of oxlint_parity: the oxlint of npm prints another help than the native program, which is only on GitHub.
- The new tests ran 30 times with 9 busy loops on 4 cores: no failure.
- As a user that is not root: honest_files, fmt_unchecked, ci_unchecked, mcp_unread, scoped_files, left_files_fail, hostile_trees, cache_clean_together, unchecked_files, java_closed_files, ci_linters, audit, audit_fix, audit_pages, audit_remeasure and the unit tests of the area pass. rust_unchecked passes but for two tests that need rustup and a download that this user could not make.
- All fixes were taken out of the code together, with the tests kept: every new test failed.
- `scripts/bench.py count --limit 3`, both sides built as in the job "No command gets slower": every command between -0.2% and +0.0%, exit 0. It does not measure `audit web`, so that was counted too, on the HTML of 16 live pages with `--static-only`: 557.7 to 560.9 million instructions, +0.6%.

## Choices

- NOTES.md: the brief names it once for choices and later forbids it on the branch. The later rule was followed, and the choices are here.
- Base: rebased on train-ci-parts 4773365, as origin/main does not hold #982 yet.
- Images in `<template>` stay findings, see the known differences.

## What could not be tried

- Repositories of public sites on GitHub: the session may only read pulkitxm/rasp. Themes, starters and templates from the registries stand in for them, with small contents written here where a theme has none. One attempt to fetch another repository was refused, and no way around it was looked for.
- macOS and Windows, beyond the check above.
- `--fix` on Angular, Remix and Gatsby projects.
- The performance scores were measured on a busy machine; only the audits that pass or fail are used as proof.

FIX READY 7eae758891929ee4f6be4a9085a26050992fb5e7
