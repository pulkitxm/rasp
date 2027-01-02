import type { CommandGuide } from "../commands";
import cacheStats from "../../../../tests/fixtures/docs/cache-stats/output.txt?raw";
import cacheStale from "../../../../tests/fixtures/docs/cache-stale/output.txt?raw";
import cacheStatsJson from "../../../../tests/fixtures/docs/cache-stats-json/output.txt?raw";
import cacheClean from "../../../../tests/fixtures/docs/cache-clean/output.txt?raw";

const guide: CommandGuide = {
  group: "Performance",
  lead: "`rasp cache` shows and clears the two caches rasp keeps: the task cache that `rasp run` stores under `.rasp/cache` in your project, and the per-file result cache that lets `rasp check`, `rasp spell`, `rasp fmt`, nine linters of `rasp lint` and the i18n usage scan skip files that have not changed. `rasp cache stats` reports how big the result cache is, and `rasp cache clean` deletes both.",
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
                "`rasp check`, `rasp spell`, `rasp fmt`, `rasp i18n check` and nine linters of `rasp lint`, per file",
              ],
              [
                "Location",
                "`.rasp/cache` in the project root",
                "`rasp/results/<project>` in your user cache directory, such as `~/.cache/rasp/results/a11c237b94b741d1`",
              ],
              [
                "Holds",
                "Each run's log, findings and output files, under its cache key",
                "One folder per tool, such as `check`, with a `results.bin` that holds the result for each file rasp has seen and a small `recent.bin` for the few that changed since",
              ],
              [
                "Pruned",
                "Never; clean it yourself",
                "Results unused for 30 days are dropped when `results.bin` is next rewritten, and once an hour the projects used least recently are removed while all of them together take more than 1 GiB",
              ],
              ["Turned off by", "`rasp run --no-cache`", "`RASP_NO_CACHE=1`"],
            ],
          },
        },
        "The task cache is explained in [Caching](/docs/pipelines/#caching). The result cache is explained in [Performance](/docs/performance/#the-result-cache). Both caches are safe to delete at any time: the next run does the work again and fills them back up.",
        "When two rasp run the same task with `outputs` at the same time, they take turns: the second one waits, says so, and then takes the result of the first from the cache.",
        "The task cache carries its own `.gitignore` with `*`, so git never picks it up. The result cache lives outside the project. Each project gets its own directory, named by a hash of the project root's path, with a `root` file that records that path.",
      ],
    },
    {
      title: "What rasp lint caches",
      blocks: [
        "`rasp lint` keeps the findings of shellcheck, hadolint, ktlint, clang-tidy, actionlint, lychee and sqruff per file, and those of Checkstyle and PMD when the official tools run, so a repeat run checks only files that changed. A stored result is used only while nothing it depends on has changed:",
        {
          list: [
            "the tool itself: its path, size and modification time, for Checkstyle and PMD the Java they run on, and for hadolint and actionlint, which are compiled into rasp, the ShellCheck that checks the scripts in their files, so an upgrade starts over;",
            "the `[lint]` settings and `[rules]` levels rasp passes to the tool;",
            "every config file the tool would read, in the file's directory and each one above it and in your home directory and `XDG_CONFIG_HOME`: `.shellcheckrc` and `shellcheckrc`, `.editorconfig` for Kotlin and shellcheck, `.npmrc` and `pnpm-workspace.yaml` for the scripts in other files, `lychee.toml` and `.lycheeignore`, and `package.json`, `pyproject.toml` and `Cargo.toml`, which can hold lychee settings too, plus the hadolint config file in use and `.github/actionlint.yaml` for actionlint;",
            "environment variables the tool reads: those starting with `SHELLCHECK_`, `HADOLINT_` and `LYCHEE_`;",
            "for Checkstyle and PMD, the config rasp picked and each file it names, such as suppressions, headers and import control;",
            "for Checkstyle and PMD, the options in `JAVA_TOOL_OPTIONS`, `JDK_JAVA_OPTIONS`, `_JAVA_OPTIONS` and `OPENJ9_JAVA_OPTIONS`, and the language, from `LANG` and `LC_` variables or on macOS and Windows from what Java says it uses;",
            "for clang-tidy, `.clang-tidy`, `compile_flags.txt` and `compile_commands.json`, every file that the source includes, and variables that name include folders, such as `CPATH`;",
            "for lychee, each local file and anchor a link points to: editing or deleting a target lints the files that link to it again.",
          ],
        },
        "shellcheck looks at files together, since a script can source another, so when any of its files changed it runs on all of them again. The scripts inside of makefiles, pipelines and other files are kept per file. Checkstyle does the same when its config has `JavadocPackage`, as `sun_checks.xml` does, because that rule reports once per folder. A stored result of a workflow names every file its check looked at: local actions, the scripts they run, and called workflows. The workflow is checked again when one of them changes, appears or goes away. A workflow whose `run:` scripts source a file is checked on every run. When `SHELLCHECK_OPTS` makes ShellCheck read other files, as `-x` does, nothing that ShellCheck checks is kept.",
        "Some results are never cached:",
        {
          list: [
            "web links checked with `rasp lint --online` or `online = true` in `[lint.links]`, which can break without any file changing, so those runs always go to lychee, which keeps its own response cache in `.lycheecache`;",
            "shellcheck, while a `.shellcheckrc` or `.editorconfig` it reads turns on `external-sources`, because it may then follow `source` into files rasp does not see;",
            "Checkstyle and PMD, while `CLASSPATH` is set or one of those Java option variables holds more than memory, proxy, encoding and language settings;",
            "Checkstyle, while its config has a `cacheFile`, a file named by a URL, an unknown property, or a file in a property that is not known to name one;",
            "PMD, while a ruleset refers to one outside PMD, or the project has a `category` or `rulesets` folder that PMD could read instead of its own;",
            "Checkstyle and PMD, while a rule reads other files through an XPath function or an XML entity, a config file they read is not UTF-8 or names a document type that Checkstyle does not ship, or rasp had to leave out a rule the config names;",
            "clang-tidy, while its flags name a file with more flags, a config or modules, as `@file`, `--config` and `-fmodules` do;",
            "any linter's findings for a file that changed while it ran.",
          ],
        },
        "ruff keeps the findings of Python files that did not change in its own cache, and a run where nothing changed at all is repeated from memory, as described below. Findings in SQL files are kept for each file together with every sqruff setting that applies to it. The other linters run every time: oxlint and SwiftLint are compiled into rasp and fast enough on their own, and clippy, go vet and the rest keep whatever cache their tool has. Set `RASP_NO_CACHE=1` to run every linter from scratch. In `rasp cache stats` each cached linter has its own line:",
        {
          code: "$ rasp cache stats\ncache           /home/you/.cache/rasp/results/5a32721a2fe03969\nlint-hadolint   1 file, 829 B\nlint-shellcheck 2 files, 791 B\ntotal           3 files, 1.6 KiB\nlimit           1.0 GiB, all projects use 1.6 KiB; set RASP_CACHE_MAX_SIZE to change it\nMeasured the cache in 1ms",
        },
      ],
    },
    {
      title: "Repeated runs on Python projects",
      blocks: [
        "On macOS and Linux, `rasp lint` and `rasp fmt --check` over a whole project with Python files also remember what the Python part of the run said: the findings, the unformatted and broken files, the warnings and the exit code. When nothing changed since, the next run repeats that without starting ruff or walking the project. The formatters and linters of other languages still run, with their own caches.",
        "To know that nothing changed, rasp compares the size, the two timestamps and the inode of every folder and file that git does not ignore and that is not in a vendored folder, of the config and ignore files above and inside the project, of git's own exclude files and index, and of the folders that imports, `src` and `namespace-packages` lead to. It also compares the command, the variables that ruff, git or rasp read, the settings of rasp and the rasp binary itself. If anything differs, the whole project is checked as usual, where unchanged files are still quick.",
        "Some runs are not remembered, because rasp could not know when they are out of date: a run that skipped a file or could not read one, a file changed less than two seconds before, a script with its own `[tool.ruff]` table, a ruff config that extends a file outside the project, one that git ignores or one behind a link, a folder that git ignores but an ignore file of rasp takes back, one with a variable, `~` or a pattern in `extend`, `src`, `namespace-packages` or `cache-dir`, `respect-gitignore = false`, a project that spans several disks or is on a file system other than APFS, HFS+, Btrfs, ext, F2FS, overlayfs, tmpfs or XFS, a run from a subfolder, and any run with paths or with flags other than `--check`, `--list-different`, `--no-fix`, `--exit-zero`, `--deny-warnings`, `--quiet` and `--output-format`. The records live in the `memory` folder of ruff's cache, eight per project, and go away with `rasp cache clean`.",
      ],
    },
    {
      title: "rasp cache stats",
      blocks: [
        "Prints the result cache directory for the current project, then the number of files and bytes cached per tool, and a total. A Dart file counts once for each page width, language version and other setting it was formatted with. This is a small project after one `rasp check`, `rasp spell` and `rasp fmt --check`, with one file still unformatted:",
        {
          code: cacheStats,
        },
        "The `fmt` line counts files that a formatter built into rasp checked. For a file that needs formatting rasp keeps the number of added and removed lines, so the next `rasp fmt --check` reports it without formatting it again. `rasp fmt` and `rasp fmt --diff` need the new text and do format it. Files that could not be formatted are not kept, except SQL files that sqruff cannot parse, which are reported again on every run. Go and SQL files get their own lines, `fmt-gofmt` and `fmt-sqruff`. Files that an installed RuboCop handles, and C, C++, Java, Kotlin, PHP, Rust, shell and Swift files get a line per tool, such as `fmt-shfmt`, and are stored whether or not they needed changes, along with the formatted text, so neither `rasp fmt --check` nor `rasp fmt` runs the tool again for them. Dart files are stored the same way under `fmt-dart`, with the options that `analysis_options.yaml`, the package configuration and `pubspec.yaml` give each file as part of the key. When the cache holds results of projects whose root directory no longer exists, such as deleted checkouts or temporary folders, a last line says so:",
        {
          code: cacheStale,
        },
        "When `rasp lint` has built a Rust crate that had no `target` directory of its own, as described on the Languages page, that build lives under `cargo-target` next to `results` and a `cargo` line shows how many builds and how much space they take. Ruff's own cache, which ruff would otherwise write to `.ruff_cache` in the project, lives under `ruff` and a `ruff` line shows its size. These builds can reach gigabytes:",
        { code: "cargo     1 build, 412.6 MiB, removed by rasp cache clean" },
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
