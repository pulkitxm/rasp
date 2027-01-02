import type { CommandGuide } from "../commands";
import lintPretty from "../../../../tests/fixtures/docs/lint-pretty/output.txt?raw";

const guide: CommandGuide = {
  group: "Check and fix",
  lead: "`rasp lint` looks for mistakes in your code, such as a name that is never used, a comparison that cannot be true or a risky shell command. One command reads every language in the project and prints one report. Most of the linters are part of rasp, so there is nothing else to install. All settings go into `rasp.toml`.",
  sections: [
    {
      title: "First run",
      blocks: [
        "Run it in the folder of your project. It needs no settings. This tea shop has a Python file, a TypeScript file and a Dockerfile:",
        { code: lintPretty },
        "Each finding shows the line and column, its level, the message and the name of the rule. An `error` makes the command end with exit code `1`. A `warn` does not. Then go on like this:",
        {
          steps: [
            "Run `rasp lint --fix`. It applies the fixes that are safe, here the removal of the unused `import os`, and reports the rest.",
            "Repair the other findings by hand, or [turn a rule off](#configuration) in `rasp.toml`.",
            "Run `rasp lint` in [CI and in a git hook](#ci-and-git-hooks), so that new mistakes are found early.",
          ],
        },
        "`rasp lint --explain F401` prints the documentation of a rule of ruff. The rules of rasp itself and those from Biome are on the page [Rules](/docs/rules/).",
      ],
    },
    {
      title: "How it works",
      blocks: [
        {
          numbered: [
            "rasp goes through the folder and chooses a linter for each file by its name. A script without an extension, such as `hooks/pre-commit`, is chosen by its first line, for example `#!/usr/bin/env python3`.",
            "It runs the linters. Python goes to ruff, JavaScript and TypeScript to oxlint, and every other language to the linter in the table below.",
            "It prints all findings in one report. Each part of the run has an exit code, and the highest of them is the exit code of the command.",
          ],
        },
        "A linter comes from one of three places:",
        {
          defs: [
            ["Compiled in", "It is a part of rasp. Nothing is downloaded."],
            [
              "Managed",
              "rasp downloads the official program when a file first needs it, compares it with a checksum that is built into rasp, and keeps it for later runs.",
            ],
            [
              "Toolchain",
              "It belongs to the language, such as `go vet`, so rasp uses the one that you have installed.",
            ],
          ],
        },
        "[How tools are installed](/docs/languages/#how-tools-are-installed) has the folders, the variables and the offline use.",
        { h3: "Languages and linters" },
        {
          table: {
            head: ["Files", "Linter", "Source", "Rule names"],
            rows: [
              ["Python", "ruff 0.17.7", "compiled in", "`ruff/F401`"],
              [
                "JS, TS, JSX, TSX, Vue, Svelte, Astro",
                "oxlint 1.98.0",
                "compiled in",
                "`oxlint/eslint/no-debugger`",
              ],
              ["SQL", "sqruff 0.44.0", "compiled in", "`sqruff/LT01`"],
              ["Shell", "ShellCheck 0.12.0", "managed", "`shellcheck/SC2086`"],
              [
                "Scripts in makefiles, `package.json`, GitLab and CircleCI configs, composite actions and Markdown blocks with a `#!` line",
                "ShellCheck 0.12.0",
                "managed",
                "`shellcheck/SC2086`",
              ],
              [
                "Dockerfile, Containerfile",
                "hadolint 2.16.1 rules, with ShellCheck for `RUN` scripts",
                "compiled in, ShellCheck managed",
                "`hadolint/DL3008`",
              ],
              [
                "`.github/workflows/*.yml`",
                "actionlint 1.7.12 rules, with ShellCheck for `run:` scripts and ruff's Pyflakes rules for `shell: python`",
                "compiled in, ShellCheck managed",
                "`actionlint/expression`",
              ],
              [
                "Markdown links",
                "lychee 0.24.2",
                "managed",
                "`links/missing-file`, `links/missing-fragment`, `links/broken`",
              ],
              [
                "Terraform",
                "the rules of tflint 0.66.0, built in",
                "compiled in",
                "`tflint/terraform_required_version`, `terraform/unknown-argument`",
              ],
              [
                "C, C++",
                "clang-tidy 23.1.7",
                "managed",
                "`clang-tidy/bugprone-branch-clone`",
              ],
              [
                "Java",
                "Google style from Checkstyle 14.5.0, or the quickstart rules of PMD 7.30.0",
                "compiled into rasp; managed and on your Java when your rules file has something else",
                "`checkstyle/WhitespaceAround`, `pmd/UnnecessaryImport`",
              ],
              [
                "Kotlin",
                "the standard rules of ktlint 2.0.0, built in",
                "compiled in",
                "`ktlint/standard/indent`",
              ],
              [
                "Protocol Buffers",
                "the rules of buf lint and buf breaking 1.76.0, built in",
                "compiled in",
                "`buf/PACKAGE_DEFINED`",
              ],
              ["PHP", "mago 1.66.3", "managed", "`mago/strict-types`"],
              [
                "Swift",
                "SwiftLint 0.65.1",
                "compiled in",
                "`swiftlint/identifier_name`",
              ],
              [
                "Go",
                "`go vet` and `go mod tidy -diff`",
                "toolchain",
                "`govet/printf`, `gomod/tidy`",
              ],
              [
                "Rust",
                "`cargo clippy --workspace --all-targets --keep-going`, with `--locked` when `Cargo.lock` is tracked",
                "toolchain",
                "`clippy/eq_op`, `rustc/unused_variables`, `cargo/lockfile`",
              ],
              [
                "Dart",
                "`dart analyze`, or built-in rules without an SDK",
                "toolchain",
                "`dart/unused_import`",
              ],
              [
                "Ruby",
                "RuboCop 1.93.0",
                "compiled in",
                "`rubocop/Style/StringLiterals`",
              ],
            ],
          },
        },
        "[Languages](/docs/languages/) says for each language what its linter does and which settings it reads.",
        { h3: "Good to know" },
        {
          list: [
            "Linting can run code of the project, as ESLint, RuboCop and Cargo do on their own: a file that `.rubocop.yml` names under `require`, or a `build.rs` when clippy builds the crate. So lint only projects you trust.",
            "Comments in the code keep their meaning: `# noqa`, `eslint-disable`, `oxlint-disable`, `# shellcheck disable=` and the rest turn a rule off for a line.",
            "The results of many linters are kept in the [result cache](/docs/commands/cache/#what-rasp-lint-caches), so the next run reads only what changed. `RASP_NO_CACHE=1` runs every linter again. Online checks of links are never kept.",
            "Several managed and toolchain linters run at once: a quarter of the CPU cores, at least one and at most four. `RASP_LINT_JOBS=1` runs them one at a time. The order of the report is always the same.",
            "`RASP_TIMINGS=timings.jsonl` [writes how long](/docs/performance/) each linter except ruff and oxlint took.",
            "`gradlew` and `mvnw` are left alone, because Gradle and Maven write them.",
          ],
        },
        "rasp's own rules for every kind of text file, such as secrets and conflict markers, belong to [rasp check](/docs/commands/check/). The layout of code belongs to [rasp fmt](/docs/commands/fmt/).",
      ],
    },
    {
      title: "Which files it lints",
      blocks: [
        "Without an argument, rasp lints the folder that you are in and everything below it. Name files or folders to lint only those: `rasp lint src tools/build.py`.",
        {
          table: {
            head: ["You lint", "`[files] exclude`", "`.raspignore`, `vendor`"],
            rows: [
              [
                "the project, or a folder above the files",
                "left out",
                "left out",
              ],
              ["the excluded folder by name", "left out", "linted"],
              ["a file by name", "linted", "linted"],
            ],
          },
        },
        "This is the same for every language. To leave out files for good, name them in `rasp.toml`:",
        {
          title: "rasp.toml",
          code: '[files]\nexclude = ["fixtures/**", "*.generated.ts"]',
        },
        {
          list: [
            "rasp also leaves out what `.gitignore` names, and folders for code of others, such as `vendor`. [`.raspignore`](/docs/raspignore/) leaves files out for a single folder of the project.",
            "Build folders such as `dist` and `node_modules` are linted when git does not ignore them, except for their Python files. So name them in `.gitignore`.",
            "`--force-exclude` also leaves out Python files that you name. It has no effect on other languages.",
            "With `--staged`, `--changed` and `--affected`, `[files] exclude`, `.raspignore` and `vendor` do not hold for JavaScript, TypeScript, Vue, Svelte and Astro files. Name such files in `exclude` under `[lint.javascript]` as well.",
            "`{staged_files}` in a [git hook](/docs/hooks/) names each file, so excluded files are linted there. Give the command of the hook an `exclude` of its own.",
            "A linter can leave out more files with settings of its own, such as `AllCops: Exclude` of RuboCop.",
            "A file that no linter reads gets a warning when you name it, such as `warning: notes.txt has no linter in rasp, so it was not linted`, and counts as skipped.",
          ],
        },
      ],
    },
    {
      title: "Configuration",
      blocks: [
        "The settings of every linter go into `rasp.toml` in the root of the project. Most projects need only a few lines:",
        {
          title: "rasp.toml",
          code: '[lint.python]\nline-length = 100\nselect = ["E", "F", "I"]\nignore = ["E501"]\n\n[lint.javascript.rules]\nno-var = "error"\n"typescript/no-explicit-any" = "warn"\n\n[rules]\n"hadolint/DL3008" = "warn"\n"shellcheck/SC2086" = "off"\nktlint = "off"',
        },
        {
          list: [
            "`[lint.python]` and `[lint.javascript]` choose the rules of ruff and oxlint, with their groups and options.",
            '`[rules]` sets a level, `"error"`, `"warn"` or `"off"`, for one rule of any linter, or for a whole linter other than ruff and oxlint.',
            "The other tables under `[lint]` hold what a single language needs.",
          ],
        },
        "[rasp config migrate](/docs/commands/config/) moves the settings of oxlint, ESLint, Biome and actionlint into `rasp.toml`. The settings of ruff you copy by hand: `[lint.python]` takes the same keys as a `ruff.toml`. Where `rasp.toml` has no setting yet, the linter reads [a file of its own](#settings-with-a-file-of-their-own).",
        { h3: "Levels of rules" },
        "A rule in `[rules]` has the name from the report, such as `hadolint/DL3008`. The part before the slash alone stands for the whole linter:",
        {
          list: [
            "A linter that is `off` does not run, so its files cannot fail the run and its program may be missing.",
            'A level for one rule of a linter that is `off`, such as `"ktlint/standard/indent" = "warn"`, runs this rule and no other rule of the linter.',
            '`[[overrides]]` sets levels for some files only, such as `files = ["legacy/**"]` with `rules = { clippy = "off" }`. The linter keeps its levels for the other files.',
            "An error that stops a compiler or a parser, such as `rustc/E0308` or `govet/compile`, stays an error at every level, because the code behind it was not checked.",
            "`clippy` alone also stands for `rustc` and `cargo`, and `govet` for `gomod`. `links` stands for the check of links.",
            'ShellCheck also reads the scripts inside of workflows. `shellcheck = "off"` stops that too, and `"actionlint/shellcheck" = "off"` stops only that.',
            'A rule of ruff or oxlint is set here too, by the name that rasp prints, such as `"ruff/F401"` or `"oxlint/eslint/no-debugger"`, [one rule at a time](/docs/configuration/#engine-rules). Their groups and options belong in the tables of their own.',
          ],
        },
        { h3: "Python" },
        "`[lint.python]` takes [the settings of ruff](https://docs.astral.sh/ruff/settings/). Settings of the linter, such as `select`, `ignore` and `per-file-ignores`, can stand in `[lint.python]` or in `[lint.python.lint]`. The table wins over a `ruff.toml` or a `pyproject.toml`. ruff checks the names of the keys, so `rasp lint` reports a misspelled one, and an editor does not.",
      ],
    },
    {
      title: "JavaScript and TypeScript",
      blocks: [
        "`[lint.javascript.rules]` gives each rule a level. For a React project, name the plugins first and then the rules:",
        {
          title: "rasp.toml",
          code: '[lint.javascript]\nplugins = ["jsx-a11y", "react", "typescript"]\n\n[lint.javascript.rules]\neqeqeq = "error"\nprefer-const = "error"\nmax-params = { level = "error", max = 4 }\n"react/jsx-key" = "error"\n"react/exhaustive-deps" = "warn"\n"typescript/no-explicit-any" = "error"\n"jsx-a11y/alt-text" = "off"\n"biome/use-while" = "error"\n\n[[lint.javascript.overrides]]\nfiles = ["scripts/**"]\nrules = { "typescript/no-explicit-any" = "off" }',
        },
        "The report shows these names with `oxlint/` in front, such as `oxlint/eslint/eqeqeq`. Some mistakes and the rules that find them:",
        {
          table: {
            head: ["Found in the code", "Rule"],
            rows: [
              ["An explicit `any`", "`typescript/no-explicit-any`"],
              ["The non-null `!`", "`typescript/no-non-null-assertion`"],
              ["`==` instead of `===`", "`eqeqeq`"],
              ["A `let` that never changes", "`prefer-const`"],
              ["A list item without `key`", "`react/jsx-key`"],
              [
                "A value missing in the dependencies of an effect",
                "`react/exhaustive-deps`",
              ],
              ["An image without `alt`", "`jsx-a11y/alt-text`"],
              ["A button without `type`", "`react/button-has-type`"],
              [
                "A click handler on a `div`",
                "`jsx-a11y/click-events-have-key-events` and `jsx-a11y/no-static-element-interactions`",
              ],
              [
                '`target="_blank"` without `rel`',
                "`react/jsx-no-target-blank`",
              ],
              [
                "Imports out of order",
                "[`biome/organize-imports`](/docs/rules/biome/organize-imports/)",
              ],
              [
                "A secret in the code",
                "[`biome/no-secrets`](/docs/rules/biome/no-secrets/)",
              ],
              [
                "An assignment inside of a condition or an argument",
                "[`biome/no-assign-in-expressions`](/docs/rules/biome/no-assign-in-expressions/)",
              ],
              [
                "A `for` loop that is a `while` loop",
                "[`biome/use-while`](/docs/rules/biome/use-while/)",
              ],
              [
                "`filter(…)[0]` instead of `find(…)`",
                "`typescript/prefer-find`, which needs types",
              ],
              [
                "`sort()` without a function that compares",
                "`typescript/require-array-sort-compare`, which needs types",
              ],
              [
                "More rules that rasp took over from Biome",
                "[Rules from Biome](/docs/rules/#biome)",
              ],
            ],
          },
        },
        "A rule from Biome is off until you name it, and it needs no entry in `plugins`. With `biome/organize-imports`, `rasp lint --fix` sorts and merges the imports, and the modules then load in that order. It never moves an import across one that is there for its side effect.",
        "A rule that needs types works only with the npm package `oxlint-tsgolint` in the devDependencies of the project and `type_aware = true` in `[lint.javascript]`. `typescript/prefer-find` is the equal of Biome's `useArrayFind`, and `typescript/require-array-sort-compare` of its `useArraySortCompare`.",
        {
          defs: [
            [
              "`rules`",
              'A level, or a table with the level and the options: `max-params = { level = "error", max = 4 }`. For a rule whose options are a list, write `eqeqeq = { level = "error", options = ["always", { null = "ignore" }] }`.',
            ],
            [
              "`categories`",
              "The level of whole groups, such as `correctness` and `suspicious`.",
            ],
            [
              "`plugins`, `js_plugins`, `env`, `globals`, `settings`",
              "The same as in oxlint.",
            ],
            ["`exclude`", "Files that only this linter leaves out."],
            [
              "`[[lint.javascript.overrides]]`",
              "Changes `rules`, `env`, `globals` and `plugins` for the `files` it names, less `exclude_files`. When several entries name a file, the last one counts.",
            ],
            [
              "`deny_warnings`, `max_warnings`",
              "Fail on any warning of this linter, or on more than this number. To deny the warnings of one package, write `deny_warnings = true` under `[lint]` in its `rasp.toml`.",
            ],
            [
              "`html`",
              "`true` in the `rasp.toml` of the project root also lints the scripts inside of `.html` files. Data such as JSON-LD and import maps is never read as a script. A script with template tags such as `{{ }}` is named as not checked.",
            ],
            [
              "`type_aware`, `type_check`, `report_unused_disable_directives`, `respect_eslint_disable_directives`",
              "The options of oxlint with these names. They and the two above go in the `rasp.toml` of the project root; in a folder further down they stop the run with an error.",
            ],
            [
              "`extends`",
              'A `[lint.javascript]` in a folder further down stands alone for its files. `extends = ["../rasp.toml"]` builds on the one above, except for its `exclude`, which you repeat.',
            ],
          ],
        },
        "With this table, rasp does not read an `.oxlintrc.json` or `oxlint.config.ts` in the same folder, and a warning says so.",
      ],
    },
    {
      title: "Settings for other languages",
      blocks: [
        {
          title: "rasp.toml",
          code: '[lint.actions]\nrunner_labels = ["tea-shop-*"]\n\n[lint.cpp]\ncompile_commands = "build"\nchecks = "-*,bugprone-*,performance-*"\n\n[lint.java]\nengine = "pmd"\nconfig = "config/pmd/pmd.xml"\n\n[lint.terraform]\nconfig = "ci/tflint.hcl"\n\n[lint.protobuf]\nagainst = "main"\n\n[lint.links]\nonline = true\ntimeout = 20\n\n[sql]\ndialect = "postgres"',
        },
        {
          defs: [
            [
              "`[lint.actions]`",
              'For GitHub Actions workflows. `runner_labels` lists the labels of your own runners, as globs. `config_variables` lists the names `vars` may have; without it every name is accepted, and an empty list accepts none. `ignore` maps a glob of workflow files to regular expressions, such as `{ ".github/workflows/release.yml" = ["SC2086"] }`, and leaves out the findings whose message matches one. With this table, `.github/actionlint.yaml` is not read, and `rasp config migrate` moves that file into it.',
            ],
            [
              "`[lint.cpp]`",
              "`compile_commands` names the folder that holds `compile_commands.json`. When it is not there, clang-tidy does not run and rasp exits `2`. `checks` is the list of checks of clang-tidy. Without it and without a `.clang-tidy`, rasp runs `clang-diagnostic-*` and `bugprone-*` except `bugprone-easily-swappable-parameters`, which can spend minutes on one file with many macros. Add `clang-analyzer-*` for the static analyzer, which takes several times longer on large files.",
            ],
            [
              "`[lint.java]`",
              "`engine` is `checkstyle` (the default) or `pmd`. `config` names the rules file. Without it, rasp takes the rules file of your build, or one [in the usual places](/docs/languages/#java), or else Google style or the quickstart rules of PMD.",
            ],
            [
              "`[lint.terraform]`",
              "`config` names a config of tflint for all folders. `skip_plugins = true` accepts that the rules of plugins such as `aws` do not run, and rasp then never starts tflint.",
            ],
            [
              "`[lint.protobuf]`",
              '`against = "main"` names a commit, tag or branch of git, or a folder such as `./released`. `rasp lint` then also reports each change since then that [breaks others](/docs/languages/#protocol-buffers-php-and-ruby). `skip_plugins = true` accepts that the plugins and policies in `buf.yaml` do not run, and rasp then never starts buf.',
            ],
            [
              "`[lint.links]`",
              '`online = true` checks web links on every run. `max_cache_age` (`"1d"`), `max_concurrency` (`16`), `host_concurrency` (`4`), `host_request_interval` (`"100ms"`), `max_retries` (`2`) and `timeout` (`20` seconds) tune the online check. A link such as `/guide/`, from the root of a site, is checked only when `root_dir` in `lychee.toml` names the folder it starts from.',
            ],
            [
              "`[sql]`",
              "`dialect` names the SQL dialect, such as `postgres` or `mysql`, for `rasp lint` and `rasp fmt`. Without one, rasp [chooses a dialect](/docs/languages/#sql) for each file that it cannot read as `ansi`, and prints which. A dialect in `.sqruff` or `.sqlfluff` wins over this one.",
            ],
            [
              "`[lint]`",
              "`strict = true` is `--strict` and `deny_warnings = true` is `--deny-warnings`, also in a pipeline and in hooks.",
            ],
          ],
        },
        { h3: "Links to pages that are built later" },
        "Some links in Markdown point at a page that does not exist yet:",
        {
          list: [
            "In the folder of a VitePress, VuePress, Docusaurus, Docsify, Starlight or Mintlify site, a link to `page` or `page.html` passes when `page.md` or `page.mdx` is there, because the site is built from it.",
            "Where Jekyll, mdBook, MkDocs, Sphinx, DocFX, Quarto or bookdown builds the site, this holds for a link to `page.html`.",
            "A place on the page, as in `page.html#prices`, has to be there.",
            "A link that a template fills in later, such as `{{ url }}`, is not checked.",
            "A link that leaves the repository for a page of its host, such as `../../releases` in the top folder, is not checked either.",
          ],
        },
      ],
    },
    {
      title: "Settings with a file of their own",
      blocks: [
        "`rasp.toml` has no table yet for the settings of these linters. It still turns their rules on and off with `[rules]`. rasp reads the file of each tool where it has one:",
        {
          table: {
            head: ["Linter", "File"],
            rows: [
              ["ShellCheck", "`.shellcheckrc`"],
              ["hadolint", "`.hadolint.yaml`"],
              ["SwiftLint", "`.swiftlint.yml`"],
              ["RuboCop, Standard", "`.rubocop.yml`, `.standard.yml`"],
              ["ktlint", "`.editorconfig`"],
              ["sqruff, except the dialect", "`.sqruff`, `.sqlfluff`"],
              ["clang-tidy, except `checks`", "`.clang-tidy`"],
              ["Checkstyle, PMD", "the rules file that `config` names"],
              ["tflint", "`.tflint.hcl`"],
              ["buf lint and buf breaking", "`buf.yaml`"],
              ["mago", "`mago.toml`"],
              ["clippy", "`Cargo.toml`, `clippy.toml`"],
              ["dart analyze", "`analysis_options.yaml`"],
              ["lychee", "`lychee.toml`"],
            ],
          },
        },
        "A project that has settings of ruff, oxlint or actionlint and no table for them in `rasp.toml` also keeps working: rasp reads `ruff.toml`, `.ruff.toml`, `pyproject.toml`, `.oxlintrc.json`, `oxlint.config.ts` and `.github/actionlint.yaml`.",
        "An `oxlint.config.ts` or `oxlint.config.mts` runs as code, with the Node.js 22.18 or newer, Bun or Deno on your `PATH` and the packages that it imports:",
        {
          list: [
            "With Node or Deno, rasp keeps the result until the config, a file that it imports or a lockfile next to it or above it changes.",
            "rasp does not notice a change in a file that the config reads with `fs`, in an environment variable or in a package that was linked again without a new lockfile. Run `rasp cache clean` after that.",
            "With Bun it runs the config every time.",
            "When nothing can load the config, the run fails and names the file.",
          ],
        },
      ],
    },
    {
      title: "Fixing",
      blocks: [
        "`rasp lint --fix` applies the safe fixes of every linter and then reports what is left. `--unsafe-fixes` adds the unsafe fixes of ruff, and `--fix-suggestions` the suggestions of oxlint. Look at the change with `git diff` before you commit it.",
        "These linters have fixes: ruff, oxlint, sqruff, SwiftLint, ktlint, `dart fix`, `cargo clippy --fix`, mago, RuboCop and two rules of ShellCheck. rasp itself removes unused local values of Terraform. The other findings are only reported.",
        "A fix does not touch [the files it must leave alone](/docs/commands/check/#what-a-fix-leaves-alone), such as database migrations and generated files. rasp names them, and the exit code is `1`.",
        { h3: "What --fix leaves to you" },
        "Some fixes can change what a program does. `--fix` does not apply them:",
        {
          table: {
            head: ["Linter", "Only reported"],
            rows: [
              [
                "ruff",
                "An unused import (`F401`) in `conftest.py`, in `__init__.pyi`, for a test class or a fixture in a test file, in a quoted type or a type comment, and for a module that an `except` imports in place of a missing one. Sorted imports (`I001`) in `__init__.py` that would load the modules of the package in another order. Equal branches (`SIM114`) with a comment between them. Sorted `__slots__` (`RUF023`) in a file that reads them. `F841` when a handler sets the caught name again. `B009` and `B010` in files with type annotations. `PLR0402` in a `try`. Fixes that reach across markers such as `# [START x]`. `--unsafe-fixes` applies them.",
              ],
              [
                "ruff, also with `--unsafe-fixes`",
                "An unused import (`F401`) that another Python file of the project takes from this one, as `from b import f` takes `f` from `b.py`. The finding names that file. A name in a string counts too, such as `patch(\"shop.b.f\")` in a test or `shop.b:f` under `[project.scripts]` in `pyproject.toml`.",
              ],
              [
                "oxlint",
                "`sort-keys`, `unicorn/prefer-type-error`, `unicorn/prefer-node-protocol`, `typescript/consistent-type-definitions`, `prefer-arrow-callback` for a function with a name, `object-shorthand` for a function below a quoted key, and `typescript/consistent-type-imports` for a name in a class with decorators. `--fix-suggestions` applies them.",
              ],
              [
                "oxlint, in TypeScript",
                "Fixes that call something an older `lib` lacks or that lose a narrower type: `unicorn/prefer-at`, `unicorn/prefer-string-replace-all`, `prefer-object-has-own`, `preserve-caught-error`, `unicorn/prefer-bigint-literals`, `unicorn/prefer-string-raw`, `unicorn/no-useless-undefined` and `no-implicit-coercion`. `--fix-suggestions` applies them.",
              ],
              [
                "Rules from Biome",
                "Everything except `biome/organize-imports`, `biome/no-octal-escape`, `biome/no-unused-template-literal` and `biome/use-while`. `--fix-suggestions` applies the other fixes.",
              ],
              ["ShellCheck", "Everything except SC2006 and SC2250."],
              [
                "sqruff",
                "Fixes that can change the result of a query, such as `sqruff/ST06`, which moves columns, and `sqruff/RF06`, which removes quotes.",
              ],
              ["mago", "Fixes that can change what a program does."],
              [
                "Dart without an SDK",
                "All rules except the 60 that rasp [can fix itself](https://github.com/pulkitxm/rasp/blob/main/crates/rasp-dart/PARITY.md#fixes).",
              ],
            ],
          },
        },
        { h3: "Good to know" },
        {
          list: [
            "Fixes of oxlint that overlap are applied in up to ten passes, as in ESLint, so a second run finds nothing more to change.",
            "With an `--output-format` that only ruff has, or a `--format` that only oxlint has, rasp fixes exactly as that tool does.",
            "A SQL file stays as it is when sqruff cannot parse it, crashes on it, runs past `[limits]` or would change more than its rules intend. rasp names the file with the reason and exits `2`.",
            "`--fix` also applies the fixes of a rule that is `off` in `[rules]`, because the official tool does not know this level. Four things are different: the rules of ruff and oxlint, unused local values of Terraform, rules that are off in `analysis_options.yaml`, and a linter that is off as a whole.",
            "rasp keeps a fix of clippy only when the crate still compiles. When a run is stopped before that check, the next `rasp lint --fix` takes these fixes out again and names the files. `rasp lint` alone names them and exits `2`.",
          ],
        },
      ],
    },
    {
      title: "Options",
      blocks: [
        "These are the options that most projects need. Every option of `ruff check` and oxlint works too: one that only ruff knows, such as `--select`, goes to ruff alone, one that only oxlint knows, such as `-D`, goes to oxlint alone, and one that both know, such as `--fix`, goes to both. The other linters run in every case.",
        { h3: "Choosing files" },
        {
          options: [
            {
              flag: "[FILES]...",
              text: "Files or directories to lint.",
              default: "the current directory",
            },
            {
              flag: "--staged",
              text: "Only lint files staged in git. One that is missing from the disk is named in a warning. Git LFS pointers are left out and named in a warning.",
            },
            {
              flag: "--changed [<REF>]",
              text: "Only lint files changed since `REF`, plus untracked files. Write `--changed main` or `--changed=main`.",
              default: "`HEAD` when the flag has no value",
            },
            {
              flag: "--affected [<REF>]",
              text: "Only lint the workspace packages changed since `REF` and the packages that depend on them.",
              default: "`HEAD` when the flag has no value",
            },
            {
              flag: "--stdin-filename <PATH>",
              text: "Lint Python from stdin as if it were the file `PATH`. No other file is linted or changed. Only Python can be read from stdin, so a path with another extension is an error.",
            },
          ],
        },
        { h3: "Fixing" },
        {
          options: [
            {
              flag: "--fix",
              text: "Apply the safe fixes of every linter. [Fixing](#fixing) says what it leaves to you.",
            },
            {
              flag: "--unsafe-fixes",
              text: "Also apply ruff's unsafe fixes, except the removal of an import that another file of the project needs, or a move of it under `if TYPE_CHECKING:`.",
            },
            {
              flag: "--diff",
              text: "Write nothing and show a diff of what `--fix` would change in Python files. rasp has no such diff for the other languages: it lists their findings, names the files that `--fix` would change, and exits `2`.",
            },
            {
              flag: "--fix-suggestions, --fix-dangerously",
              text: "Also apply oxlint's suggestions, or its dangerous fixes.",
            },
          ],
        },
        { h3: "Output and exit code" },
        {
          options: [
            {
              flag: "--output-format <FORMAT>",
              text: "The format of the report, such as `concise`, `json`, `github`, `sarif`, `junit` or `gitlab`. [Output and exit codes](#output-and-exit-codes) lists them all. An unknown name ends with exit code `2`.",
              default:
                "rasp's pretty format for every linter, or `github` inside GitHub Actions",
            },
            {
              flag: "-f, --format <FORMAT>",
              text: "The same as `--output-format`, in the spelling of oxlint. Both options take the formats of either linter.",
            },
            {
              flag: "-o, --output-file <FILE>",
              text: "Write the report to this file, in the format that `--output-format` names, and print only the summary.",
            },
            {
              flag: "--exit-zero",
              text: "Exit `0` even when a linter finds problems. It never hides a wrong config, a path that does not exist, or a file or folder that rasp cannot read: those still exit `2`.",
            },
            {
              flag: "-q, --quiet",
              text: "Print only the problem count. `--quiet` also hides oxlint's warnings, `-q` counts them.",
            },
            {
              flag: "--deny-warnings",
              text: "Exit `1` on any warning of any linter. Also `deny_warnings = true` under `[lint]` in `rasp.toml`.",
            },
            {
              flag: "--max-warnings <N>",
              text: "Make oxlint exit `1` on more than `N` warnings. Warnings of the other linters do not count.",
            },
            {
              flag: "--statistics",
              text: "Print a count per ruff rule instead of each ruff finding. The other linters report as usual.",
            },
          ],
        },
        { h3: "Rules" },
        {
          options: [
            {
              flag: "--select, --ignore, --extend-select <RULE_CODE>",
              text: "Choose ruff rules for this run, such as `--select E,F,I`.",
            },
            {
              flag: "-c, --config <FILE>",
              text: "Use this `.toml` file with settings of rasp instead of `rasp.toml`. Its folder becomes the root. Any other `.toml` file, or a single setting such as `lint.select=['E']`, goes to ruff. A JSON, JavaScript or TypeScript file goes to oxlint.",
            },
            {
              flag: "-D, -W, -A <RULE or CATEGORY>",
              text: "Deny, warn on or allow oxlint rules or whole categories, such as `-D correctness -A no-unused-vars`.",
            },
            {
              flag: "--explain <CODE>",
              text: "Print the documentation of a ruff rule, such as `rasp lint --explain F401`.",
            },
            {
              flag: "--rules",
              text: "List every oxlint rule with its category and whether it is on.",
            },
          ],
        },
        { h3: "Other" },
        {
          options: [
            {
              flag: "--strict",
              text: "Exit `2` when a file that should have been linted was not, such as a Rust file outside a cargo package. Also `strict = true` under `[lint]` in `rasp.toml`, or `RASP_STRICT=1`.",
            },
            {
              flag: "--online",
              text: "Also check web links in Markdown, not just local files and headings. As in lychee, links to reserved example domains such as `example.com` and `example.org` are skipped. It also lets `go vet`, `go mod tidy` and `cargo clippy` download modules and crates that are missing.",
            },
            {
              flag: "--add-noqa[=REASON]",
              text: "Add `# noqa` comments to every Python line that fails.",
            },
            {
              flag: "--print-config, --init, --lsp, --type-aware",
              text: "Modes of oxlint: print its settings, write a starter `.oxlintrc.json`, run its language server, or lint with types. For `rasp.toml`, use [rasp init](/docs/commands/init/) and `type_aware = true`.",
            },
          ],
        },
        "The reference at the bottom of this page has the options of ruff. Run `rasp lint --help` in a folder with only JavaScript or TypeScript files to see those of oxlint, such as `--tsconfig`, `--no-ignore`, `--ignore-pattern`, `--threads`, `--silent` and `--import-plugin`. When the linter that owns an option rejects it, the run stops with its error.",
      ],
    },
    {
      title: "Output and exit codes",
      blocks: [
        "`--output-format concise` prints one line for each finding. These lines come from a project with a Dockerfile and a README with two broken links:",
        {
          code: "Dockerfile:1:1: error [hadolint/DL3006] the base image has no tag\nREADME.md:3:5: error [links/missing-file] File not found. Check if file exists and path is correct: setup.md\nREADME.md:3:27: error [links/missing-fragment] Cannot find fragment: README.md#intro",
        },
        {
          table: {
            head: ["Format", "What you get"],
            rows: [
              [
                "`json`, `sarif`, `junit`, `gitlab`, `github`, `concise`, `unix`, `pylint`",
                "Always the report of rasp, with the findings of every linter.",
              ],
              [
                "`full`, `grouped`, `json-lines`, `rdjson`, `azure`",
                "The output of ruff itself when ruff is the only linter with files. Otherwise one report of rasp.",
              ],
              [
                "`default`, `stylish`, `agent`, `checkstyle`",
                "The output of oxlint itself when oxlint is the only linter with files. Otherwise one report of rasp.",
              ],
            ],
          },
        },
        "With `--fix`, the summary says how many problems were fixed in how many files. In `--output-format json` these numbers are `fixesApplied` and `filesFixed` in `summary`. A problem counts once, however many places of the file its fix changes.",
        { h3: "Exit codes" },
        {
          table: {
            head: ["Exit code", "Meaning"],
            rows: [
              ["`0`", "No errors. Warnings alone do not fail the run."],
              [
                "`1`",
                "A linter found an error, or there are more warnings than `--max-warnings` or `--deny-warnings` allow, or a fix would change a file that [rasp must leave alone](/docs/commands/check/#what-a-fix-leaves-alone).",
              ],
              [
                "`2`",
                "Something was not checked, or the command is wrong. rasp names the file or the tool and the reason, and still prints the other findings.",
              ],
            ],
          },
        },
        "These are the usual reasons for exit code `2`:",
        {
          list: [
            "A wrong option, a path that does not exist, or a config that cannot be loaded.",
            "A file or folder that rasp cannot read, or a source file that is not UTF-8 text.",
            "A program that is missing, such as Java, the Dart SDK, `go`, `cargo` or clippy, or a project that needs a newer Go or Rust than yours.",
            "A managed tool that could not be downloaded.",
            "A tool that failed, such as `cargo clippy` when a build script fails, or a RuboCop plugin that is not installed.",
            "A SQL file that sqruff cannot parse, or a Ruby file that could not be checked with all of its [RuboCop setup](/docs/configuration/#ruby).",
            "A file that a linter did not finish within the [limits](/docs/configuration/#limits).",
            "`--diff` when `--fix` would change a file that is not Python.",
            "With `--fix-only`, `--diff`, `--add-noqa` or `--exit-zero`: a Python file that does not parse.",
          ],
        },
        "`--exit-zero` turns exit code `1` into `0`, but never `2`. In a project with JavaScript or TypeScript and no Python, a wrong option ends with `1`, as in oxlint. Go modules or crates that are not downloaded yet only skip their files: rasp warns and counts them, and the exit code comes from the other files.",
        { h3: "Levels" },
        "An error of a tool is an error of rasp, and its lower levels are warnings, with these differences:",
        {
          list: [
            "ShellCheck, hadolint, mago and RuboCop: their `warning` is an error too. In a script inside of another file, such as a makefile, a warning of ShellCheck stays a warning.",
            "PMD: priorities 1 and 2 are errors.",
            "actionlint, go vet, ktlint, buf and lychee: every finding is an error.",
            "Checkstyle: `violationSeverity` of the Maven plugin and `maxWarnings = 0` of the Gradle plugin turn warnings into errors.",
          ],
        },
        "To change a level, set it under [`[rules]`](#configuration).",
        { h3: "Skipped and incomplete" },
        {
          list: [
            "A file that lint selects and no linter read is counted, as in `Skipped 2 files: 1 not UTF-8 text, 1 left out of the Go build here`. `--output-format json` lists each one with `path` and `reason` under `skipped`. The number of linted files in the last line leaves them out.",
            "`✗ incomplete` at the end says that a linter could not do its work, and names it. The exit code is then `2`.",
            "`--strict` also exits `2` for a file that should have been linted and was skipped.",
          ],
        },
      ],
    },
    {
      title: "CI and git hooks",
      blocks: [
        "In CI, run the same command. Inside GitHub Actions, findings become annotations of the pull request without any option:",
        { code: "rasp lint", lang: "bash" },
        "The built-in `lint` step of [rasp run](/docs/commands/run/) runs `rasp lint` too, and its reports name the findings `ruff/<code>` and `oxlint/<rule>`. The rasp action keeps the managed tools between runs. On another CI, cache the folder in `RASP_TOOLS_DIR`. [CI](/docs/ci/) has complete examples.",
        "In a pre-commit hook, lint only the files of the commit:",
        {
          title: "rasp.toml",
          code: '[[hooks.pre-commit.commands]]\nname = "lint"\nrun = "rasp lint --fix {staged_files}"',
        },
        "`rasp hooks install` puts the hook into git. [Git hooks](/docs/hooks/) explains the rest.",
      ],
    },
    {
      title: "Recipes",
      blocks: [
        {
          recipes: [
            {
              command: "rasp lint",
              text: "Lint every language in the project.",
            },
            {
              command: "rasp lint --fix",
              text: "Apply every safe fix, then report what is left.",
            },
            {
              command: "rasp lint --changed main",
              text: "Lint only the files changed since `main`.",
            },
            {
              command: "rasp lint --output-format concise",
              text: "Print one line per finding, for every linter.",
            },
            {
              command: "rasp lint -D correctness -A no-unused-vars src",
              text: "Turn the group of rules for correct JavaScript into errors, and allow one rule.",
            },
            {
              command: "rasp lint --select E,F,I app",
              text: "Lint a folder with your own choice of ruff rules.",
            },
            {
              command: "rasp lint --explain F401",
              text: "Read the docs of a ruff rule.",
            },
            {
              command: "rasp lint --online",
              text: "Also check web links in Markdown, and let go vet and clippy download modules, crates and Go versions. Without it, they use only what is already there.",
            },
            {
              command: "rasp lint --exit-zero --output-format json > lint.json",
              text: "Save the findings of every linter as JSON without failing the step.",
            },
          ],
        },
      ],
    },
    {
      title: "What it replaces",
      blocks: [
        "`rasp lint` replaces ruff and Flake8 for Python, oxlint and most ESLint setups for JavaScript and TypeScript, and ShellCheck, hadolint, actionlint, sqruff, SwiftLint, ktlint, clang-tidy, Checkstyle, PMD, tflint, buf lint, buf breaking, mago, RuboCop, lychee, `go vet`, `cargo clippy` and `dart analyze` as separate steps.",
        "CI compares rasp with the official programs on Linux, macOS and Windows: every option of ruff 0.17.7 and oxlint 1.98.0, and the rule, file, line and column of each finding of the managed tools. So you can remove the original tool from the project.",
      ],
    },
    {
      title: "Limits and troubleshooting",
      blocks: [
        { h3: "A linter cannot run" },
        "When a linter fails, rasp prints the findings of the others, then a line such as `rasp: shellcheck failed: ...`, and exits `2`. When a program is missing, the report ends with `✗ incomplete: Java is not installed`, and a line before it says how to install it.",
        "To go without a linter, turn it off under `[rules]`, for everything or for some folders in `[[overrides]]`: `checkstyle`, `pmd`, `ktlint`, `dart`, `rubocop`, `govet`, `clippy`, `links` or the name of any other tool. rasp then counts its files as left out on purpose.",
        {
          list: [
            "When a tool inside rasp crashes on a file, rasp starts again without that file for that tool, checks everything else, names both and exits `2`. For tflint, buf and go vet, which read a folder or a module at once, that is the whole folder or module.",
            "Findings in other files that depend on such a file, such as those of import rules, can be missing until the crash is gone.",
            "A tool that crashes on ten files is stopped for the rest of the run. `RASP_CRASH_DETAILS=1` shows where it crashed.",
            "With `--statistics` and `--add-noqa`, and when rasp reads from a pipe, there is no second try.",
            "The first run that meets a managed language downloads its tool. [Downloads and offline use](/docs/languages/#how-tools-are-installed) explains retries, `RASP_OFFLINE=1` and what fails without a network.",
          ],
        },
        { h3: "JavaScript, TypeScript and Python" },
        {
          list: [
            "Rules that need types, such as `typescript/prefer-find`, need the npm package `oxlint-tsgolint` or `tsrs` in the project. When `type_aware` is on and neither is installed, every other rule still runs. rasp names the rules that were left out and the package to add, and exits `2`. It does the same when `type_aware` is off and `[rules]` turns such a rule on.",
            "A JavaScript or TypeScript file that is nested more than 20,000 levels deep, or that has a `switch` of more than 10,000 cases, is not linted. It gets an error, and the exit code is `2`. For Python the limit is 10,000 levels and the exit code `1`.",
            "`--threads` sets the number of threads. Without it, `RAYON_NUM_THREADS` counts, or else the number of cores, and never more than 64.",
            "Under a memory limit such as `ulimit -v`, rasp starts fewer threads and lowers the limits for nested code. A file past a lowered limit is named with `under this memory limit`, and the run exits `2`.",
          ],
        },
        { h3: "Go and Rust" },
        {
          list: [
            "`go vet` runs for each module. A package that does not compile is a `govet/compile` finding, next to the findings of the other packages.",
            "Go files outside of a module, files that are left out of the build on your machine and packages that go cannot load get only the checks of go vet that need no types. They are counted as skipped.",
            "An error in a package outside of the folder that you lint counts only when a linted file needs that package.",
            "When `go mod tidy` cannot find another module of the workspace, rasp does not judge whether that module is tidy.",
            "`cargo clippy` needs a package. Rust files outside of one, files that no target compiles and packages that their workspace does not list are counted as skipped.",
            "When an error stops a crate, the files that clippy did not reach are counted as skipped.",
            "Firmware for a target without `std`, such as `thumbv7em-none-eabi`, cannot build test code. rasp lints everything else and says so.",
            "A workspace that cargo cannot load is a failure that names the member at fault.",
          ],
        },
        { h3: "Dart" },
        {
          list: [
            "`dart analyze` runs for each package. Problems in `pubspec.yaml` and `analysis_options.yaml` are reported too, and hidden files are left out unless you name them.",
            "Without a Dart SDK, rasp checks Dart files itself with 130 rules that need only the files of the project, such as `unnecessary_new`, and exits `2`, because the rules that need types did not run. It names the rules that it could not check everywhere.",
            "Without an SDK, rasp knows the rules of `package:lints`, `package:flutter_lints`, `package:very_good_analysis` and ten other lint packages, also before `dart pub get`.",
            "When a run goes past the time or memory of `[limits]`, rasp splits it into smaller runs and names a file that still does not fit. After 8 such runs in a row it stops and names what is left.",
            "A folder whose `analysis_options.yaml` turns on analyzer plugins is not split. Raise `timeout` or `memory` in `[limits]` when it does not fit.",
          ],
        },
        { h3: "C and C++" },
        {
          list: [
            "A file that does not compile alone, such as a header that relies on the file that includes it, is read through a file of the project that includes it.",
            "`.inl` and `.ipp` files are linted only as part of the files that include them.",
            "An `.h++` or `.cuh` file that does not compile alone and that no file includes is counted as skipped. Any other file keeps its compile errors as findings.",
            "Without CUDA, `.cu` and `.cuh` files that do not compile are counted as skipped.",
            "A file that `compile_commands.json` does not list takes the flags of the listed file most like it. When the database cannot be read, rasp reads the files without flags and names the database.",
            "When clang-tidy crashes inside of one check, rasp runs the other checks and names the one that it left out.",
            "`__TIME__` and `__DATE__` are those of 1 January 1970, so that a message is the same in every run. `SOURCE_DATE_EPOCH` sets another moment.",
          ],
        },
        { h3: "Java" },
        {
          list: [
            "When the official Checkstyle or PMD crashes on a file or does not finish it, rasp names that file, reports what it finds in all others and exits `2`.",
            "Java runs with the serial garbage collector, which needs less memory. `JAVA_TOOL_OPTIONS`, `JDK_JAVA_OPTIONS` or `_JAVA_OPTIONS` can choose another one.",
          ],
        },
        { h3: "Ruby" },
        {
          list: [
            "When a project needs an installed RuboCop and a plugin of it is missing, the other cops still run. rasp names the plugin, what was not checked and the command that installs it, and exits `2`.",
            "When the missing gem holds the shared style of the project, or is one that rasp does not know, only the syntax is checked, and `--fix` leaves these files alone.",
            "A Ruby file that RuboCop leaves out, by its config or by its own defaults such as `tmp/`, is counted as skipped.",
          ],
        },
        { h3: "Protocol Buffers and Terraform" },
        {
          list: [
            "A `.proto` file outside of a `buf.yaml` may import a file from another source root of the project. rasp finds it and lints with both. An import that is nowhere in the project is an error, or, next to a Maven, Gradle or sbt build that may add it, a reason to skip the file.",
            "When an import could be any of several files, rasp names the file as not checked. A `buf.yaml` settles which one is meant.",
            "Files in different folders that declare the same name are linted apart. The same name twice in one folder and package is an error.",
            "A `.proto` file that needs a file with an error is skipped until that error is fixed.",
            "A Terraform file that does not parse is a `tflint/error` finding, and the other modules are still linted.",
          ],
        },
        { h3: "Shell" },
        {
          list: [
            "A shell script whose data flow is too large for ShellCheck within `[limits]` is linted again without the data flow analysis. Its other findings are reported, and rasp names the script and the rules that were left out. Raise `limits.memory` or split the script to check those too. `# shellcheck extended-analysis=false` at the top of the script avoids the second run as well, but SC2086 and SC2223 then also report variables that need no quotes. A script inside a workflow or a Dockerfile gets the same second run. When ShellCheck takes too much for it there too, rasp still checks the rest of that file, names the script by its line and exits `2`.",
          ],
        },
      ],
    },
  ],
  related: [
    { href: "/docs/commands/fmt/", label: "rasp fmt" },
    { href: "/docs/commands/check/", label: "rasp check" },
    { href: "/docs/languages/", label: "Languages" },
    { href: "/docs/commands/run/", label: "rasp run" },
    { href: "/docs/ci/", label: "CI" },
  ],
};

export default guide;
