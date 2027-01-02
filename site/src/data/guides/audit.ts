import type { CommandGuide } from "../commands";

const guide: CommandGuide = {
  group: "Translations and audits",
  lead: "`rasp audit web` tests every page of a website: is it fast, can everybody use it, can search engines read it? It finds the pages by itself, runs the real Lighthouse on each one, and groups the problems by cause. It fails when a page misses a limit that you set or gets worse than before. The [web audits guide](/docs/audit/) starts from zero.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "Give it the folder with your built site, or a web address:",
        { lang: "bash", code: "rasp audit web dist" },
        {
          steps: [
            "rasp looks for the pages: in the sitemap of the folder, or all HTML files when there is none. A URL is one page, or every page of its sitemap with `--sitemap`.",
            "The static audit reads the HTML and the files, and reports problems with file and line. With `--static-only` rasp stops after this and needs no browser.",
            "rasp serves the folder on `127.0.0.1` and runs Lighthouse for every page, as a phone and as a desktop computer, three times each. The middle value counts. A page that has not changed since the last run keeps its result.",
            "It compares the results with your [budgets](/docs/audit/#configuration-reference) and with a saved baseline. A page that fails on a time is [measured again](/docs/audit/#measured-again) first, because a busy machine can be the reason.",
            "It prints the report. A mistake in a template is one line, with the number of pages it is on and the points it costs. Inside GitHub Actions the report is also in the job summary.",
          ],
        },
        { h3: "Chrome and Lighthouse" },
        'rasp does not bundle a browser. With `chrome = "auto"` it uses `CHROME_PATH` or an installed Chrome or Chromium, and otherwise downloads a pinned Chrome for Testing (159.0.8154.112). Lighthouse is always a pinned npm release, 13.9.1, installed on first use. Both are stored in `rasp/audit` under the user cache folder (`~/.cache` on Linux and macOS, the local app data folder on Windows), or in `RASP_AUDIT_CACHE` when set. The Chrome archive is checked against a SHA-256 pinned in rasp for each platform, and the Lighthouse tarball against its npm integrity hash. Lighthouse needs Node.js 22.19 or newer on `PATH`.',
      ],
    },
    {
      title: "When to use it",
      blocks: [
        {
          list: [
            "In CI after the build, so that a pull request cannot make a page slower without anybody noticing.",
            "On your machine with `--static-only` while you work, to see missing titles, image descriptions and large files at once.",
            "Once a week against production, to catch what changed without a deploy.",
            "Against a preview deployment URL, when the numbers depend on the real CDN and server.",
          ],
        },
        "The numbers come from the machine that runs the audit. They show whether a page got better or worse on that machine. They do not say what your real visitors see.",
      ],
    },
    {
      title: "Options",
      blocks: [
        { h3: "What to audit" },
        {
          options: [
            {
              flag: "[TARGETS]...",
              text: "URLs or one built static folder.",
              default: "`urls` and `dir` under `[audit.web]`",
            },
            {
              flag: "--page <PATH>",
              text: "Audit only this page of the site. Repeat it for more pages.",
              default: "every page of a folder",
            },
            {
              flag: "--sitemap[=<PATH|URL|false>]",
              text: "Take the pages from the sitemap, found through `robots.txt` or a name such as `sitemap.xml`, or given here. `false` takes every HTML file of a folder.",
              default: "the sitemap of a folder when it has one",
            },
            {
              flag: "--urls-from <FILE>",
              text: "A file with more URLs or paths, one per line or as JSON. Repeatable. `rasp schema audit-urls` prints the JSON schema.",
            },
            {
              flag: "--include <GLOB>",
              text: "Audit only pages whose path matches, such as `/docs/**`. Repeatable.",
            },
            {
              flag: "--exclude <GLOB>",
              text: "Leave out pages whose path matches. Repeatable.",
            },
            {
              flag: "--sample <N>",
              text: "Audit N pages of each group of alike pages, such as `/blog/*`. The choice is the same on every run.",
              default: "every page",
            },
            {
              flag: "--shard <INDEX/TOTAL>",
              text: "Audit one part of the pages, such as `1/4`. `rasp audit merge` joins the reports.",
            },
            {
              flag: "--header-env <NAME=VARIABLE>",
              text: "Send a header with the value of an environment variable to the URLs given here or in `rasp.toml`, for protected previews. No other host gets it, also not one that a `--urls-from` file, a sitemap or a page names. The value is hidden in the output. Repeatable.",
            },
            {
              flag: "--form-factor <FORM_FACTORS>",
              text: "`mobile` or `desktop`. Repeat it for both.",
              default: "both",
            },
            {
              flag: "--runs <RUNS>",
              text: "Lighthouse runs per page and form factor. The median counts. A page that fails a limit on a value that depends on timing gets this many runs once more.",
              default: "`3`",
            },
            {
              flag: "--chrome <auto|managed|system|PATH>",
              text: "Which Chrome to drive: `auto`, the pinned `managed` Chrome for Testing, only the `system` install, or a path to a Chrome binary.",
              default: "`auto`",
            },
          ],
        },
        { h3: "How to run them" },
        {
          options: [
            {
              flag: "-j, --jobs <N>",
              text: "Pages to audit at the same time. More jobs than half the cores lower the performance score.",
              default: "`2`, or `1` with fewer than 4 cores",
            },
            {
              flag: "--timeout <SECONDS>",
              text: "Give up on one Lighthouse run after this time.",
              default: "`120`",
            },
            {
              flag: "--no-cache",
              text: "Audit pages again even when nothing they load has changed, and keep the new results. Use it when a failure of an unchanged page came from a busy machine.",
            },
          ],
        },
        { h3: "Which passes run" },
        {
          options: [
            {
              flag: "--static-only",
              text: "Only run the offline static audit. No browser, no Node.js. A folder without a page is an error, and so are options for Lighthouse, such as `--runs`.",
            },
            {
              flag: "--no-static",
              text: "Skip the static audit and only run Lighthouse.",
            },
          ],
        },
        { h3: "Fixes" },
        {
          options: [
            {
              flag: "--fix",
              text: "Fix what the audit finds in the files the pages are built from, build and audit again, and undo a fix that does not help. The guide says [what counts as fixed](/docs/audit/#fix).",
            },
            {
              flag: "--dry-run",
              text: "With `--fix`: show the diff of every fix, change no file of the site and run no build.",
            },
            {
              flag: "--unsafe",
              text: "With `--fix`: also apply fixes that can change how a page behaves.",
            },
            {
              flag: "--build <COMMAND>",
              text: "With `--fix`: the command that builds the site, run before and after the fixes. Needed when the folder is built from other files.",
              default: "`build` under `[audit.web]`",
            },
          ],
        },
        { h3: "Baselines" },
        {
          options: [
            {
              flag: "--baseline <BASELINE>",
              text: "The baseline file to compare against. A path named here or in `baseline` under `[audit.web]` must exist, or rasp exits `2`; `--update-baseline` creates it. With no path named and no file at the default location, the run has no baseline to compare against.",
              default: "`.rasp/audit/baseline.json`",
            },
            {
              flag: "--update-baseline",
              text: "Write the medians of this run as the new baseline.",
            },
          ],
        },
        { h3: "Reports" },
        {
          options: [
            {
              flag: "--format <FORMAT>, --output-format <FORMAT>",
              text: "`pretty`, `json`, `markdown`, `html` or `github`.",
              default: "`pretty`, or `github` inside GitHub Actions",
            },
            {
              flag: "--report-dir <DIR>",
              text: "Also write `report.json`, `report.md` and `report.html` into this folder.",
            },
            {
              flag: "--post github",
              text: "Also publish a check run, and one comment on the pull request that is edited on every run. Needs `GITHUB_TOKEN` or `RASP_GITHUB_TOKEN` with `checks: write` and `pull-requests: write`.",
            },
            { flag: "--config <CONFIG>", text: "Path to a `rasp.toml`." },
          ],
        },
      ],
    },
    {
      title: "Joining shards",
      blocks: [
        "`rasp audit merge <REPORT|DIR>...` reads the `report.json` files that `--shard` runs wrote with `--report-dir`, joins them, and checks the budgets of groups and the whole site. It takes the same `--baseline`, `--update-baseline`, `--format`, `--report-dir`, `--post` and `--config` options. It exits `2` when a shard is missing or the reports come from different runs. The guide has [a workflow with shards](/docs/audit/#shards).",
      ],
    },
    {
      title: "Configuration",
      blocks: [
        "Settings live under `[audit.web]`. Flags win over them. The full key reference, with the static audit rules, is in the [Web audits guide](/docs/audit/#configuration-reference).",
        {
          code: '[audit.web]\ndir = "dist"\nexclude = ["/archive/**"]\nsample = 5\nruns = 3\n\n[audit.web.budgets]\nperformance = 0.9\naccessibility = 0.95\nlcp = 2500\ncls = 0.1\ntbt = 200\n\n[audit.web.budgets.resources]\nscript = { size = "150 KB", count = 10 }\ntotal = { size = "1 MB" }\n\n[audit.web.regression]\nscore = 0.05\nmetric = 0.1',
        },
        {
          defs: [
            [
              "`dir`, `urls`",
              "What to audit when you pass no targets: a built folder to serve, or live URLs.",
            ],
            [
              "`pages`",
              "Only these pages of the folder. When `sitemap` is set, or for a URL, these on top of the others. Default: every page.",
            ],
            [
              "`sitemap`, `urls-from`, `include`, `exclude`, `sample`",
              "Where the pages come from and which ones to leave out, like the options above.",
            ],
            [
              "`allow-redirects`",
              "Pages that may end on another page, as globs. Any other page that does has failed, because its scores would be those of the other page.",
            ],
            [
              "`build`",
              "The command that builds the site. Only `--fix` runs it.",
            ],
            [
              "`built`",
              "Whether `--fix` takes the folder for built from other files. Without it, rasp looks for itself.",
            ],
            ["`jobs`, `timeout`", "Like the options above."],
            ["`runs`", "Runs per page and form factor. Default `3`."],
            [
              "`[audit.web.budgets]`",
              "Category scores from 0 to 1, metric limits in milliseconds (CLS is unitless) and resource budgets per type.",
            ],
            [
              '`[audit.web.page-budgets."GLOB"]`, `[audit.web.group-budgets."GLOB"]`, `[audit.web.site-budgets]`',
              "Budgets for some pages, for the median of a group of pages, and for the median of the whole site. When you audit several sites, put the name the report uses first, such as `/a.test/**`.",
            ],
            [
              "`[audit.web.regression]`",
              "How far a score may drop (`score`, default `0.05`) and a metric or size may grow (`metric`, default `0.1`, which is 10%) against the baseline.",
            ],
          ],
        },
      ],
    },
    {
      title: "Output and exit codes",
      blocks: [
        "The pretty report prints the scores of every page, worst first, then the problems with the pages and points each one costs, then each failure. This is a real run with an SEO budget of `0.95` and an image budget of `50 KB`:",
        {
          code: 'Perf  A11y  BP   SEO     LCP    CLS     TBT      Size  Page, worst first\n 100    94  96    90  604 ms  0.000   48 ms     382 B  /docs/ [mobile]\n 100    94  96    90  163 ms  0.000    0 ms     382 B  /docs/ [desktop]\n  98    95  92    91  609 ms  0.000  162 ms  120.8 KB  / [mobile]\n 100    95  96    91  342 ms  0.000    0 ms  120.8 KB  / [desktop]\n\n  99  94.5  94  90.5  607 ms  0.000  105 ms   60.6 KB  all pages [mobile], median of 2 pages\n 100  94.5  96  90.5  253 ms  0.000    0 ms   60.6 KB  all pages [desktop], median of 2 pages\n\nProblems, with the points each one costs on the pages it affects\n-9.5 SEO Document does not have a meta description 2 of 2 pages\n-5.1 accessibility Document does not have a main landmark. 2 of 2 pages\n    <html lang="en"> on 2 pages src/index.html:2\n-3.8 best practices Browser errors were logged to the console 2 of 2 pages\n    /favicon.ico on 2 pages\n-3.8 best practices Serves images with low resolution 1 of 2 pages\n    <img src="/hero.png" alt="A sunny storefront" width="1200" height="600"> /hero.png on 1 page src/index.html:11\n-1.9 performance Total Blocking Time 1 of 2 pages\n\n✗ /docs/ [mobile] SEO score 90 is below the budget 95 (and 1 more page: /)\n! / [mobile] INP was not measured in a lab navigation; use TBT as its lab proxy (and 1 more page: /docs/)\n✗ / [mobile] image transfer size 120.2 KB is over the budget 50.0 KB\n✗ /docs/ [desktop] SEO score 90 is below the budget 95 (and 1 more page: /)\n! / [desktop] INP was not measured in a lab navigation; use TBT as its lab proxy (and 1 more page: /docs/)\n✗ / [desktop] image transfer size 120.2 KB is over the budget 50.0 KB\n✗ 2 pages, 6 budget or regression failure(s), 0 static error(s), 0 static warning(s), 4 unchanged since the last run\nAudited 2 pages in 113ms',
        },
        "The exit code is `0` when every budget passes, nothing regressed and the static audit found no errors. Static warnings do not fail the run. It is `1` when anything failed, also when one page could not be audited, and `2` when there is nothing to audit, a part of the sitemap of a live site could not be read, a target is neither a folder nor an `http(s)` URL, `--update-baseline` cannot write the baseline because a page could not be audited, or the config is invalid.",
        "With `--format github`, failures and static findings become workflow annotations, followed by the plain report. Pages with the same failure share one annotation, and there are at most 100 of each kind. `--format json` prints `passed`, the Lighthouse and Chrome versions, `runs`, every result with its medians and, in `measured_again`, both measurements of a page that was measured again and `because` of which values, `problems` with their pages, points, elements and source files, `failed`, `left_out`, `findings`, `static` findings, the `medians` of groups and of the whole site, and with a baseline its path in `baseline` and the `changes` against it.",
      ],
    },
    {
      title: "Recipes",
      blocks: [
        {
          recipes: [
            {
              command: "rasp audit web dist --static-only",
              text: "Check the HTML and assets of a build without a browser.",
            },
            {
              command: "rasp audit web dist --fix --dry-run",
              text: "Show the changes that would fix the findings in the source of the site.",
            },
            {
              command: 'rasp audit web dist --fix --build "npm run build"',
              text: "Fix the findings, build and audit again, and keep only what helps.",
            },
            {
              command: "rasp audit web dist",
              text: "Serve `dist`, run Lighthouse three times on every page for mobile and desktop, and check budgets.",
            },
            {
              command:
                "rasp audit web dist --page / --page /docs/ --form-factor mobile",
              text: "Audit two pages on mobile only.",
            },
            {
              command: "rasp audit web dist --sample 1 --runs 1",
              text: "A quick look at a large site: one page of each template, one run each.",
            },
            {
              command: "rasp audit web https://preview.example.com --sitemap",
              text: "Audit every page of a deployed site.",
            },
            {
              command: "rasp audit merge shards --post github",
              text: "Join the reports of a matrix with `--shard` and post one comment.",
            },
            {
              command: "rasp audit web dist --update-baseline",
              text: "Save this run's medians as the baseline that later runs compare to.",
            },
            {
              command: "rasp audit web dist --report-dir .rasp/audit",
              text: "Also write JSON, markdown and HTML reports for a CI artifact.",
            },
            {
              command: "rasp audit web dist --chrome managed",
              text: "Ignore the system Chrome and use the pinned Chrome for Testing.",
            },
          ],
        },
      ],
    },
    {
      title: "What it replaces",
      blocks: [
        "`rasp audit web` replaces Lighthouse CI, its list of URLs, its budgets file and the server it needs. The scores are those of Lighthouse 13.9.1 itself. Results are not sent to a server: the baseline is a JSON file that you commit.",
      ],
    },
    {
      title: "Limits and troubleshooting",
      blocks: [
        {
          list: [
            "A lab navigation has no user input, so Lighthouse reports no INP. An INP budget prints a warning that it was not measured. Budget TBT instead.",
            "Budgets and baselines of groups and of the whole site are checked after all pages, so they do not measure a page again.",
            "Lab numbers vary between runs. Keep `runs` at 3 or more and compare on the same kind of runner. A single run can flag a TBT jump that is only noise, which is why such a failure is measured once more and the median of all runs counts. Changes under 50 ms, 0.01 CLS or 1 KB never count as regressions.",
            '`no system Chrome found` comes from `chrome = "system"`. Install Chrome or Chromium, set `CHROME_PATH`, or use `auto` or `managed`.',
            "`Lighthouse needs Node.js 22.19 or newer` means Node.js is missing or too old on `PATH`. `--static-only` does not need it.",
            "The first Lighthouse run downloads Lighthouse and its npm dependencies, and possibly Chrome. Cache the `RASP_AUDIT_CACHE` folder in CI to skip that.",
          ],
        },
      ],
    },
  ],
  related: [
    { href: "/docs/audit/", label: "Web audits guide" },
    { href: "/docs/pipelines/", label: "Pipelines" },
    { href: "/docs/ci/", label: "CI" },
  ],
};

export default guide;
