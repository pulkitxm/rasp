# website-of-0-2-0

The pages of the website (folder site, Astro) for the release 0.2.0. Base: origin/settings-with-all-reviews.; take wip-docs-for-0-2-0 and wip-battle-format-0-2-0 in as soon as they are finished, they change docs and benchmark pages at the same time, so do not write the same page twice. Finished within 3 hours.
A stranger who opens the site has to understand in one minute what rasp is, what it replaces, and how to begin; and has to find every part in depth. Build the site, serve it, and look at every page yourself in a headless browser at 1440 and 390 pixels, light and dark, with screenshots that you read.
1. Each page: no overflow, no cut text, no empty part, no dead link or anchor (inside and outside), headings in order, code blocks that can be copied, tables that can be read on a phone, search finds it, a title and description of its own, a picture for links, sitemap, no console errors. Lighthouse 100 in all four groups for the start page, a docs page and the benchmark page.
2. What 0.2.0 brings must be there and true: one settings file rasp.toml for everything with every table and key, moving from ESLint, Biome, Prettier, Ruff, knip, typos and so on with rasp config migrate, the new rules, strict, no-comments in all languages, the cache, deploy, skills, MCP, editors. Compare each sentence and number with the program.
3. rasp is the subject of every page. Other tools appear only as what rasp replaces, reads, compares with or has taken over under a license.
4. Design as it is: plain, like shadcn, no callout with a coloured bar at the left, no decoration, never the em-dash.
5. A page "what is new in 0.2.0" with short true examples from real runs, made from the titles of the commits since v0.1.10.
Repair, one commit for each subject. Do not touch site/src/data/fixes.json and REPORT.md. Report: pages seen, what was wrong, what was repaired, scores.
