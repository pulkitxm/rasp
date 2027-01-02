import type { CommandGuide } from "../commands";
import cacheStats from "../../../../tests/fixtures/docs/cache-stats/output.txt?raw";
import cacheStale from "../../../../tests/fixtures/docs/cache-stale/output.txt?raw";
import cacheStatsJson from "../../../../tests/fixtures/docs/cache-stats-json/output.txt?raw";
import cacheClean from "../../../../tests/fixtures/docs/cache-clean/output.txt?raw";

const guide: CommandGuide = {
  group: "Performance",
  lead: "rasp remembers what it found, so that the next run does only the work that changed. `rasp cache stats` shows how much space that takes, and `rasp cache clean` deletes it. You rarely need either: both caches fill and check themselves, and it is always safe to delete them.",
  sections: [
    {
      title: "The two caches",
      blocks: [
        {
          table: {
            head: ["Detail", "Task cache", "Result cache"],
            rows: [
              [
                "Filled by",
                "`rasp run`, for every task that passes and [can be cached](/docs/pipelines/#caching)",
                "`rasp check`, `rasp spell`, `rasp fmt`, `rasp i18n check` and [nine linters of `rasp lint`](#what-rasp-lint-caches), for each file",
              ],
              [
                "Location",
                "`.rasp/cache` in the project root",
                "`rasp/results/<project>` in your user cache directory, such as `~/.cache/rasp/results/a11c237b94b741d1`",
              ],
              [
                "Holds",
                "The log, the findings and the output files of each run",
                "One folder for each tool, such as `check`, with the results of all files",
              ],
              [
                "Gets smaller",
                "Never by itself",
                "Results that nothing used for 30 days go away. When all projects together take more than 1 GiB, the projects used least recently are removed.",
              ],
              ["Turned off by", "`rasp run --no-cache`", "`RASP_NO_CACHE=1`"],
            ],
          },
        },
        "[Caching in pipelines](/docs/pipelines/#caching) explains the task cache, and [the result cache](/docs/performance/#the-result-cache) says how rasp knows that a stored result is still right.",
        "Git never picks up the task cache, because it carries its own `.gitignore` with `*`. When two rasp run the same task with `outputs` at the same time, the second one waits, says so, and takes the result of the first from the cache. The result cache lives outside the project, in a directory named by a hash of the path of the project root.",
      ],
    },
    {
      title: "rasp cache stats",
      blocks: [
        "Prints the result cache directory for the current project, then the number of files and bytes cached per tool, and a total. This is a small project after one `rasp check`, `rasp spell` and `rasp fmt --check`, with one file still unformatted:",
        {
          code: cacheStats,
        },
        {
          table: {
            head: ["Line", "What it counts"],
            rows: [
              [
                "`fmt`",
                "Files that a formatter compiled into rasp checked. For a file that needs formatting rasp keeps only the number of changed lines, so `rasp fmt --check` can repeat it, and `rasp fmt` formats the file again.",
              ],
              [
                "`fmt-gofmt`, `fmt-shfmt`, `fmt-dart` and so on",
                "Go, SQL, C, C++, Java, Kotlin, PHP, Rust, shell, Swift and Dart files, and files that an installed RuboCop formats. rasp keeps the formatted text too, so neither `rasp fmt --check` nor `rasp fmt` does the work again.",
              ],
              [
                "`lint-shellcheck` and so on",
                "[Findings of nine linters](#what-rasp-lint-caches).",
              ],
              [
                "`ruff`",
                "The cache of ruff, which ruff would otherwise write to `.ruff_cache` in the project.",
              ],
              [
                "`cargo`",
                "Builds that `rasp lint` made for a Rust crate without a `target` directory of its own. They can take gigabytes.",
              ],
              [
                "`stale`",
                "Projects whose folder no longer exists, such as deleted checkouts.",
              ],
            ],
          },
        },
        "Files that could not be formatted are not kept, except SQL files that sqruff cannot parse, which are reported again on every run. A Dart file counts once for each page width, language version and other setting it was formatted with. The last two kinds of lines look like this:",
        {
          code: cacheStale,
        },
        {
          code: "cargo           1 build, 412.6 MiB, removed by rasp cache clean",
        },
        {
          options: [
            {
              flag: "--all",
              text: "Report every project in the result cache, not just this one. Adds a `repos` line and shows the base directory.",
            },
            {
              flag: "--json",
              text: "Print `dir`, `repos`, `entries`, `bytes`, a `tools` object with `entries` and `bytes` per tool, `cargo_builds` with `count` and `bytes`, `ruff_bytes`, `limit` with `bytes` and `used`, and `stale_repos`.",
            },
          ],
        },
        {
          code: cacheStatsJson,
        },
        "`rasp cache stats` covers the result cache only. To see how much space the task cache uses, measure the directory: `du -sh .rasp/cache`.",
      ],
    },
    {
      title: "rasp cache clean",
      blocks: [
        "Deletes the task cache of the current project, its per-file results, the cargo builds `rasp lint` made for it, ruff's cache for it, and the results of every project that no longer exists, and prints one line for each:",
        {
          code: cacheClean,
        },
        {
          options: [
            {
              flag: "--all",
              text: "Delete the per-file results, cargo builds and ruff's cache of every project, not just this one. The task cache of the current project is deleted as usual; other projects' `.rasp/cache` directories are left alone.",
            },
          ],
        },
        "rasp finds the project root the same way `rasp run` does, so you can call either command from any subdirectory. Both exit `0`, whether or not there was anything to delete. When a directory cannot be deleted, `rasp cache clean` names it and exits `2`.",
      ],
    },
    {
      title: "When to clean",
      blocks: [
        {
          list: [
            "A task depends on something its key does not cover, such as what it reads over the network, and you want every task to run again. `rasp run --force` does that for one run without deleting anything.",
            "The task cache has grown large. It is not pruned on its own.",
            "You suspect a stale result. Cleaning costs one slower run and rules the cache out.",
            "You edited or deleted files inside `.rasp/cache` by hand. An output that is missing, cut off or changed only costs a rerun: rasp prints a warning such as `the task runs again, because its cached output ... is not as rasp wrote it`, runs the task and stores a fresh entry.",
          ],
        },
      ],
    },
    {
      title: "Environment",
      blocks: [
        {
          defs: [
            [
              "`RASP_CACHE_DIR`",
              "Moves both caches. The task cache uses the directory itself, the schemas that `rasp schema validate` downloads its `schemas` subdirectory, the result cache its `results` subdirectory, the cargo builds of `rasp lint` its `cargo-target` subdirectory and ruff's cache its `ruff` subdirectory, each with one directory per project. A relative value is resolved from the project root, a cache directory inside the project gets a `.gitignore` with `*` and is never checked, and `rasp cache clean` reports the shared directory on one line. Projects that share the directory also share its task cache: `rasp cache clean` in one of them keeps the others' file results but deletes every project's task results, so their next `rasp run` starts uncached.",
            ],
            [
              "`RASP_NO_CACHE`",
              "Any value other than empty, `0`, `false`, `no` or `off` turns the per-file result cache off for that command, including the findings `rasp lint` keeps for external linters and the evaluated `oxlint.config.ts`.",
            ],
            [
              "`RASP_CACHE_MAX_SIZE`",
              "The most space the result cache of all projects together may take, such as `500 MB` or `2 GB`; the default is `1 GB`. At most once an hour, a save that wrote results checks the total and removes whole projects, least recently used first, until they fit in nine tenths of it. The project being linted is never removed. `0`, `off`, `none` or `unlimited` turn the limit off. `rasp cache stats` prints the limit and how much all projects use.",
            ],
          ],
        },
      ],
    },
    {
      title: "In CI",
      blocks: [
        "The [rasp GitHub Action](/docs/ci/#the-rasp-action) restores and saves both caches with `actions/cache`: `.rasp/cache`, the result cache and ruff's cache. It saves after failing runs too, keyed by runner OS, pipeline, an optional `cache-key`, rasp version and commit, so a push that changes a few files checks only those. On other systems, cache `.rasp/cache` and the `results` and `ruff` folders of the cache directory (`~/.cache/rasp` on Linux, or `RASP_CACHE_DIR`) with your provider's cache feature. Install rasp at the same path each time and keep its modification time, as `tar x` and `cp -p` do: the result cache treats a binary with another path or modification time as another build and ignores what it stored.",
      ],
    },
    {
      title: "What rasp lint caches",
      blocks: [
        "`rasp lint` keeps the findings of nine linters for each file, so a repeat run checks only files that changed. A stored result counts only while nothing it depends on has changed: the linter and its version, the settings of rasp for it, and what this table names.",
        {
          table: {
            head: ["Linter", "Also checked again when this changes"],
            rows: [
              [
                "ShellCheck",
                "`.shellcheckrc` and `.editorconfig` beside the script, above it or in your home directory, and `SHELLCHECK_` variables. Scripts can source each other, so when one changes, all are checked again. Scripts inside makefiles, pipelines and other files are kept for each file, and also depend on `.npmrc` and `pnpm-workspace.yaml`.",
              ],
              [
                "hadolint",
                "Its config file, `HADOLINT_` variables and the ShellCheck that checks the `RUN` scripts.",
              ],
              [
                "actionlint",
                "`.github/actionlint.yaml`, the ShellCheck that checks the `run:` scripts, local actions, the scripts they run, and called workflows. A workflow whose scripts source a file is checked on every run.",
              ],
              ["ktlint", "`.editorconfig`."],
              [
                "clang-tidy",
                "`.clang-tidy`, `compile_flags.txt`, `compile_commands.json`, every file that the source includes, and variables that name include folders, such as `CPATH`.",
              ],
              [
                "lychee",
                "`lychee.toml`, `.lycheeignore`, and `package.json`, `pyproject.toml` and `Cargo.toml`, which can hold settings of lychee too. `LYCHEE_` variables, and each local file and anchor that a link points to.",
              ],
              ["sqruff", "Every sqruff setting that applies to the file."],
              [
                "Checkstyle and PMD, when the official tools run",
                "The config and each file it names, the Java they run on, its options in variables such as `JAVA_TOOL_OPTIONS`, and the language of the system.",
              ],
            ],
          },
        },
        "In `rasp cache stats` each of them has its own line:",
        {
          code: "$ rasp cache stats\ncache           /home/you/.cache/rasp/results/5a32721a2fe03969\nlint-hadolint   1 file, 406 B\nlint-shellcheck 2 files, 476 B\ntotal           3 files, 882 B\nlimit           1.0 GiB, all projects use 101.2 KiB; set RASP_CACHE_MAX_SIZE to change it\nMeasured the cache in 7ms",
        },
        "The other linters have no lines there. ruff keeps its findings in its own cache, see [Repeated runs on Python projects](#repeated-runs-on-python-projects). oxlint and SwiftLint are compiled into rasp and run every time. clippy, go vet and the rest keep whatever cache their tool has.",
        { h3: "What is never kept" },
        {
          table: {
            head: ["Linter", "Case"],
            rows: [
              [
                "Every linter",
                "The findings for a file that changed while the linter ran.",
              ],
              [
                "lychee",
                "Web links, checked with `rasp lint --online` or `online = true` in `[lint.links]`. They can break without any file changing. lychee keeps its own answers in `.lycheecache`.",
              ],
              [
                "ShellCheck",
                "Scripts for which a `.shellcheckrc` or `.editorconfig` turns on `external-sources`, and everything while `SHELLCHECK_OPTS` makes ShellCheck read other files, as `-x` does.",
              ],
              [
                "clang-tidy",
                "Files whose flags name a file with more flags, a config or modules, as `@file`, `--config` and `-fmodules` do.",
              ],
              [
                "Checkstyle and PMD",
                "Runs with `CLASSPATH` set, or with Java options other than memory, proxy, encoding and language. Runs in which a rule reads other files through XPath or an XML entity, a config is not UTF-8 or has an unknown document type, or rasp left out a rule.",
              ],
              [
                "Checkstyle",
                "A config with a `cacheFile`, a file named by a URL, an unknown property, or a file in a property that is not known to name one. With `JavadocPackage`, as in `sun_checks.xml`, one change checks all files again.",
              ],
              [
                "PMD",
                "A ruleset that refers to one outside PMD, or a project with a `category` or `rulesets` folder that PMD could read instead of its own.",
              ],
            ],
          },
        },
      ],
    },
    {
      title: "Repeated runs on Python projects",
      blocks: [
        "On macOS and Linux, `rasp lint` and `rasp fmt --check` over a whole project also remember everything that the Python part of the run said. When nothing changed since, the next run repeats it without starting ruff or walking the project. The formatters and linters of other languages still run, with their own caches.",
        "To know that nothing changed, rasp compares the size, the times and the inode of every file and folder that counts, the config and ignore files above and inside the project, the command, the variables that ruff, git or rasp read, and the rasp binary itself. If anything differs, the whole project is checked as usual, and unchanged files are still quick.",
        "These runs are not remembered, because rasp could not know when they are out of date:",
        {
          list: [
            "a run with paths, from a subfolder, or with flags other than `--check`, `--list-different`, `--no-fix`, `--exit-zero`, `--deny-warnings`, `--quiet` and `--output-format`;",
            "a run that skipped a file, could not read one, or met a file that changed less than two seconds before;",
            "a project with a script that has its own `[tool.ruff]` table, or with a ruff config that git ignores, that lies behind a link, or that extends a file outside the project;",
            "a ruff config with a variable, `~` or a pattern in `extend`, `src`, `namespace-packages` or `cache-dir`, or with `respect-gitignore = false`;",
            "a folder that git ignores and an ignore file of rasp takes back;",
            "a project that spans several disks, or is on a file system other than APFS, HFS+, Btrfs, ext, F2FS, overlayfs, tmpfs or XFS.",
          ],
        },
        "The records live in the `memory` folder of ruff's cache, eight for each project, and go away with `rasp cache clean`.",
      ],
    },
    {
      title: "Recipes",
      blocks: [
        {
          recipes: [
            {
              command: "rasp cache stats",
              text: "See how many file results this project has cached.",
            },
            {
              command: "rasp cache stats --all --json",
              text: "Report every project's result cache as JSON.",
            },
            {
              command: "rasp cache clean",
              text: "Delete this project's task results, file results and cargo builds, and the results of deleted projects.",
            },
            {
              command: "rasp cache clean --all",
              text: "Delete every project's file results and cargo builds, plus this project's task cache.",
            },
            {
              command: "RASP_NO_CACHE=1 rasp check",
              text: "Check every file from scratch without reading or writing file results.",
            },
          ],
        },
      ],
    },
  ],
  related: [
    { href: "/docs/performance/", label: "Performance" },
    { href: "/docs/commands/run/", label: "rasp run" },
    { href: "/docs/pipelines/", label: "Pipelines guide" },
    { href: "/docs/ci/", label: "CI" },
  ],
};

export default guide;
