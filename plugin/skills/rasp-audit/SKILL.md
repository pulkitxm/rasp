---
name: rasp-audit
description: Audit a built website with rasp audit web, which runs Lighthouse and static checks on every page, and raise performance, accessibility, best practices and SEO to 100. Use when asked about Lighthouse scores, slow pages, accessibility or SEO of a site, or to add budgets for them.
---

# Web audit

No `rasp` on the `PATH`? Use `npx @pulkitxm/rasp`. When it does not know a command below, update it.

## 1. Build the site and run the quick pass

Give rasp the folder the build writes, here `dist`:

```sh
rasp audit web dist --static-only
```

This needs no browser and gives no scores.

## 2. Measure every page

```sh
rasp audit web dist --runs 1 --report-dir audit
```

It needs Node.js 22.19 or newer and downloads Lighthouse and, when there is none, Chrome. Pages come from the sitemap, or from the HTML files. `--page /pricing/` measures one page, `--sample 2` two of each kind on a large site. `audit/report.json` holds every score and problem.

- Exit `0`: no error, and every budget is met. That is not a score of 100: read the table of scores.
- Exit `1`: an error, a missed budget or regression, or a page that could not be audited.
- Exit `2`: rasp could not start, or no page is left to audit. Read the message.

## 3. Let rasp repair what it can

```sh
rasp audit web dist --fix --dry-run
rasp audit web dist --fix --build "npm run build"
```

It changes the source, builds again and keeps a fix only when the finding is gone and nothing got worse. A `left` line names what only you can write, such as a description. Look at the diff. `--unsafe` can change how a page behaves: ask first.

## 4. Repair the rest

Problems are grouped by cause, the most expensive first, with the source file. Change the source, never the built folder. [repairs.md](references/repairs.md) has the common ones. Build and measure again after each cause.

Finish with the default of three runs, because performance varies:

```sh
rasp audit web dist
```

## 5. Keep it there

```toml
[audit.web]
dir = "dist"
build = "npm run build"

[audit.web.budgets]
performance = 0.95
accessibility = 1.0
best-practices = 1.0
seo = 1.0
```

Set a budget to what the site reaches now, then raise it. Add the `audit` step to a pipeline after the build.

## Do not cheat

Do not lower a budget, exclude a page, turn a rule off, write an empty `alt` for an image that says something, or remove content to raise a score. Tell the user what stays below 100 and why, such as a script of another company.
