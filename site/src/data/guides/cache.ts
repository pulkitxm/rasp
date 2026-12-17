import type { CommandGuide } from "../commands";

const guide: CommandGuide = {
  group: "Performance",
  lead: "`rasp cache` shows and clears the two caches rasp keeps: the task cache that `rasp run` stores under `.rasp/cache` in your project, and the per-file result cache that lets `rasp check`, `rasp spell` and `rasp fmt` skip files that have not changed. `rasp cache stats` reports how big the result cache is, and `rasp cache clean` deletes both.",
  sections: [
    {
      title: "The two caches",
      blocks: [
        {
          table: {
            head: ["", "Task cache", "Result cache"],
            rows: [
              ["Filled by", "`rasp run`, for every task that passes", "`rasp check`, `rasp spell` and `rasp fmt`, per file"],
              ["Location", "`.rasp/cache` in the project root", "`rasp/results/<repo>` in your user cache directory, such as `~/.cache/rasp/results/d0b72427dcfb1b5f`"],
              ["Holds", "Each run's log, findings and output files, under its cache key", "One file per tool, such as `check.bin`, with the results for each file rasp has seen"],
              ["Turned off by", "`rasp run --no-cache`", "`RASP_NO_CACHE=1`"],
            ],
          },
        },
        "The task cache is explained in [Caching](/docs/pipelines/#caching). The result cache, and the daemon that keeps results warm in memory, are explained in [Performance](/docs/performance/). Both caches are safe to delete at any time: the next run does the work again and fills them back up.",
        "The task cache carries its own `.gitignore` with `*`, so git never picks it up. The result cache lives outside the project. Each repository gets its own directory, named by a hash of the project root's path.",
      ],
    },
    {
      title: "rasp cache stats",
      blocks: [
        "Prints the result cache directory for the current project, then the number of files and bytes cached per tool, and a total:",
        { code: "$ rasp cache stats\ncache     /home/you/.cache/rasp/results/d0b72427dcfb1b5f\ncheck     4 files, 354 B\nfmt       3 files, 375 B\nspell     4 files, 354 B\ntotal     11 files, 1.1 KiB" },
        {
          options: [
            { flag: "--all", text: "Report every repository in the result cache, not just this one. Adds a `repos` line and shows the base directory." },
            { flag: "--json", text: "Print `dir`, `repos`, `entries`, `bytes` and a `tools` object with `entries` and `bytes` per tool." },
          ],
        },
        { code: '$ rasp cache stats --json\n{\n  "dir": "/home/you/.cache/rasp/results/d0b72427dcfb1b5f",\n  "repos": 1,\n  "entries": 11,\n  "bytes": 1083,\n  "tools": {\n    "check": {\n      "entries": 4,\n      "bytes": 354\n    },\n    "fmt": {\n      "entries": 3,\n      "bytes": 375\n    },\n    "spell": {\n      "entries": 4,\n      "bytes": 354\n    }\n  }\n}' },
        "`rasp cache stats` covers the result cache only. To see how much space the task cache uses, measure the directory: `du -sh .rasp/cache`.",
      ],
    },
    {
      title: "rasp cache clean",
      blocks: [
        "Deletes the task cache of the current project and its per-file results, and prints one line for each:",
        { code: "$ rasp cache clean\nremoved /home/you/shop/.rasp/cache\nremoved /home/you/.cache/rasp/results/d0b72427dcfb1b5f\n$ rasp cache clean\nno cache at /home/you/shop/.rasp/cache\nno file results cached" },
        {
          options: [
            { flag: "--all", text: "Delete the per-file results of every repository, not just this one. The task cache of the current project is deleted as usual; other projects' `.rasp/cache` directories are left alone." },
          ],
        },
        "rasp finds the project root the same way `rasp run` does, so you can call either command from any subdirectory. Both exit `0`, whether or not there was anything to delete.",
      ],
    },
    {
      title: "When to clean",
      blocks: [
        {
          list: [
            "A task depends on something its key does not cover, such as a compiler upgrade, and you want every task to run again. `rasp run --force` does that for one run without deleting anything.",
            "The caches have grown large. Neither one is pruned on its own.",
            "You suspect a stale result. Cleaning costs one slower run and rules the cache out.",
            "You edited or deleted files inside `.rasp/cache` by hand. A missing output only costs a rerun: rasp prints a warning such as `cached output ... is missing; rerun with --force`, runs the task and stores a fresh entry.",
          ],
        },
      ],
    },
    {
      title: "Environment",
      blocks: [
        {
          defs: [
            ["`RASP_CACHE_DIR`", "Moves both caches. The task cache resolves a relative value from the project root. The result cache uses the value as its base directory, with one subdirectory per repository, and resolves a relative value from the directory you run rasp in. An absolute value puts both caches in the same directory."],
            ["`RASP_NO_CACHE`", "Any value other than empty or `0` turns the per-file result cache off for that command."],
          ],
        },
        {
          callout: "If you point `RASP_CACHE_DIR` at an absolute path, `rasp cache clean --all` deletes that whole directory, task results included, and `rasp cache stats --all` counts the task cache folders as repositories. Leave it unset if you want the two caches apart.",
          warn: true,
        },
      ],
    },
    {
      title: "In CI",
      blocks: [
        "Save `.rasp/cache` between jobs so CI runs hit the task cache. The [rasp GitHub Action](/docs/ci/#the-rasp-action) restores and saves it with `actions/cache`, keyed by runner OS, pipeline, rasp version and commit. On other systems, cache the `.rasp/cache` path with your provider's cache feature. The result cache lives in the runner's home directory and usually starts empty on hosted runners.",
      ],
    },
    {
      title: "Recipes",
      blocks: [
        {
          recipes: [
            { command: "rasp cache stats", text: "See how many file results this project has cached." },
            { command: "rasp cache stats --all --json", text: "Report every repository's result cache as JSON." },
            { command: "rasp cache clean", text: "Delete this project's task results and file results." },
            { command: "rasp cache clean --all", text: "Delete every repository's file results, plus this project's task cache." },
            { command: "RASP_NO_CACHE=1 rasp check", text: "Check every file from scratch without reading or writing file results." },
          ],
        },
      ],
    },
  ],
  related: [
    { href: "/docs/performance/", label: "Performance" },
    { href: "/docs/commands/daemon/", label: "rasp daemon" },
    { href: "/docs/commands/run/", label: "rasp run" },
    { href: "/docs/pipelines/", label: "Pipelines guide" },
    { href: "/docs/ci/", label: "CI" },
  ],
};

export default guide;
