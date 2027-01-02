import type { CommandGuide } from "../commands";
import { version } from "../site";
import checkPretty from "../../../../tests/fixtures/docs/check-pretty/output.txt?raw";
import checkHook from "../../../../tests/fixtures/docs/check-hook/output.txt?raw";

const guide: CommandGuide = {
  group: "Check and fix",
  lead: "`rasp check` finds small mistakes that slip into any project: committed secrets, merge conflict markers, invisible characters, debug calls, stray blanks, files that are too big, and broken JSON or TOML. It reads every text file, in every language, needs no setup and repairs much of what it finds. It is the default command, so `rasp` alone does the same.",
  sections: [
    {
      title: "Try it",
      blocks: [
        "Run it at the top of your project. In a small project with a broken JSON file and some debug calls it prints:",
        {
          code: checkPretty,
        },
        "Each line names the place, the level, the problem and, at the end, the rule that found it. An `error` makes the command exit with code `1`, which stops a git hook or a CI job. A `warn` is only printed, unless you pass `--deny-warnings`.",
        {
          steps: [
            "Run `rasp check --fix`. It repairs what is marked `(fixable)` and prints what is left for you.",
            "Run `rasp explain debug-leftovers` to read what a rule looks for. [All rules](/docs/rules/) has a page for each one.",
            "Change the level of a rule, or leave files out, in [`rasp.toml`](#configuration).",
            "Run the check before each commit, [in a git hook](#in-git-hooks), and on each pull request, [in CI](#in-ci).",
          ],
        },
      ],
    },
    {
      title: "How it works",
      blocks: [
        "rasp reads each file once, finds out its language, and runs every rule that is switched on. Results are kept in the [result cache](/docs/performance/#the-result-cache), so the next run reads only files that changed.",
        { h3: "Which rules run" },
        "`rasp check` runs [rasp's own rules](/docs/rules/). A preset gives each rule a level. Without a `rasp.toml` that is the `recommended` preset.",
        "Some rules read only some files: `json-syntax` reads JSON, `toml-syntax` reads TOML, `no-smart-quotes` reads code, and `debug-leftovers` reads JavaScript, TypeScript, Vue, Svelte, Astro, Python, Rust and Ruby. Most rules for CSS, HTML and JSON, whose names start with `css-`, `html-` and `json-`, run only when you turn them on.",
        "Formatting, the linters of each language and spelling are commands of their own: [`rasp fmt`](/docs/commands/fmt/), [`rasp lint`](/docs/commands/lint/) and [`rasp spell`](/docs/commands/spell/). [`rasp ci`](/docs/commands/ci/) runs them all.",
        { h3: "Which files it reads" },
        "rasp reads every text file below the project root, or below the paths that you name, also hidden ones such as `.github/workflows/ci.yml`. It leaves out:",
        {
          list: [
            "what `.gitignore`, `.ignore`, `.git/info/exclude`, [`.raspignore`](/docs/raspignore/) and `exclude` under `[files]` in `rasp.toml` name;",
            "installed packages, build output and vendored code, in folders such as `node_modules`, `dist` and `vendor`;",
            "lock files such as `Cargo.lock`, files with a minified name such as `app.min.js`, source maps, snapshots, encrypted files and binary files.",
          ],
        },
        "The last lines of the output count what was left out, as in `Skipped 2 files: 1 binary, 1 lock file` and `Left out 2 folders by default: dist, vendor; name a folder to include it`. [How rasp chooses files](/docs/raspignore/#how-rasp-chooses-files) has the full list, and says when a folder such as `build` is read because it holds source code.",
        {
          table: {
            head: ["Special file", "What happens"],
            rows: [
              [
                "Larger than the budget of `max-file-size`",
                "The size is reported, and the other rules still read the file up to 10 MiB. With that rule off, a file over 10 MiB is counted as skipped.",
              ],
              [
                "In another encoding, such as Latin-1, or UTF-16 with a byte order mark",
                "It is checked, and `--fix` never writes it.",
              ],
              [
                "Source code with a NUL byte",
                "It cannot be checked and is counted as skipped. [`--strict`](#options) fails for it.",
              ],
            ],
          },
        },
        { h3: "Which rasp.toml counts" },
        "For each file, rasp looks for a `rasp.toml` or `.rasp.toml` in the folder of the file and in each folder above it, up to the one that holds `.git`. It merges them, and the nearest one wins. A config with `root = true` ends the search.",
        "The folder of the config nearest to you is the project root, and all paths in the output start there. Without a config it is the root of the git repository. `--config team.toml` skips the search and reads only that file.",
        { h3: "How a fix works" },
        "`--fix` applies every safe fix to a file, runs the rules again until nothing is left to apply, writes the file once and reports what remains. A line with a [`rasp-ignore` comment](/docs/configuration/#suppressing) keeps the problem that the comment names. A file that still changes after 16 rounds stays as it was, is named, and makes the run fail.",
      ],
    },
    {
      title: "What a fix leaves alone",
      blocks: [
        "In some files a changed blank breaks something: a test, a signature or a checksum. So a fix never changes a value that a program reads, and never touches some kinds of files. The problem is still reported, and the message says why it was not fixed, as in `trailing whitespace (not fixed: a file listed in a checksum file)`. A run with `--fix` that leaves such a problem exits `1`, also when it is only a warning.",
        { h3: "Files that no fix changes" },
        "This holds for every `--fix` of rasp and for `rasp fmt`. They name the files that they left alone, also with `-q`, up to twenty of each kind.",
        {
          table: {
            head: ["Kind", "Which files"],
            rows: [
              ["Encrypted", "SOPS, Ansible Vault, age, PGP and git-crypt."],
              [
                "Signed",
                "Files with a signature inside or beside them, such as `install.sh` next to `install.sh.asc`, and signed PowerShell scripts.",
              ],
              [
                "Listed in a checksum file",
                "Lists such as `SHA256SUMS` and `.sfv`, and every file that a list names. See [checksum lists](#checksum-lists).",
              ],
              [
                "With a hash of their own content",
                "Files with that hash in a comment, and blocks that Argument Clinic or cog wrote. rasp computes the hash, so any other hash in a comment does not count.",
              ],
              [
                "Secret",
                "Keys and certificates, `known_hosts`, `.netrc`, `.env` and other credentials files.",
              ],
              [
                "Written by other programs",
                "Lock files, Git LFS pointers, patches, emails, and files in another encoding than UTF-8.",
              ],
              [
                "Database migrations",
                "`.sql` files whose name starts with a number in a folder such as `migrations`, `migrate` or `drizzle`, the `migration.sql` files of Prisma, Flyway names such as `V1__init.sql`, and Liquibase changelogs. Tools compare these by checksum.",
              ],
              [
                "Snapshots and recorded responses",
                "`.snap` files, and JSON, YAML, text and HTML files in a `__snapshots__` or `cassettes` folder. In a path with `test`, `spec` or `snapshot` in it also `*.approved.*`, `*.received.*`, `*.verified.*` and `*.expected.*`. Source code in such a folder is fixed like other code.",
              ],
              [
                "Test data",
                "`fixtures` and `testdata` folders, `invalid`, `data`, `resources`, `files` and `issue_files` folders inside `tests`, and text, Markdown and HTML files anywhere below `tests`, except a readme. `rasp fmt` formats these.",
              ],
              [
                "Generated",
                "Files with the [header of a generator](#generated-files). `rasp fmt` formats these.",
              ],
              ["Licence texts", "`rasp fmt` formats these."],
              [
                "Minified",
                "Minified JavaScript and CSS, source maps, and files that end in a `sourceMappingURL` comment. `rasp fmt` names them and still exits `0`.",
              ],
            ],
          },
        },
        "`rasp fmt --check`, `--diff` and `-l` count such a file as not formatted when `rasp fmt` would change it, name it with the reason and exit `1`. To make it pass, leave it out with `exclude` under `[files]` or with `.raspignore`, or let rasp fix its kind:",
        {
          code: '[fix]\ninclude = ["snapshots", "migrations"]',
        },
        "`include` takes `migrations`, `snapshots`, `fixtures`, `generated`, `licences` and `minified`. The other kinds are never fixed. See [`[fix]`](/docs/configuration/#fix).",
        { h3: "What a fix never touches" },
        "In all other files, a fix leaves these alone. Only the `replace` of a [custom rule](/docs/configuration/#custom) is applied wherever its pattern matches.",
        {
          list: [
            "Text in a string, a here-document, a YAML block, an attribute or a `<pre>` element of HTML, an XML element, or a code example in Markdown.",
            "A comment that a program reads, such as `//go:embed`, `webpackChunkName`, the output of a Go example, or the `## help` text of a Makefile.",
            "Blanks at the end of an assignment or of a `define` block in a Makefile, and an empty line at the end of a CSV file.",
            "Trailing blanks in a page whose style keeps them: HTML, Vue, Svelte, Astro or PHP with `white-space: pre`, `pre-wrap` or `break-spaces`.",
            "An invisible character that keeps two others apart, such as `*` and `/` in a comment.",
            "Blanks and values in a kind of file that rasp does not know, in `.properties` and `.env` files, in Helm templates, and in a file that rasp cannot read with certainty, such as one that ends inside an open string.",
            "In languages that rasp reads only in part, such as Lua, Dart, Scala, Groovy, Elixir, R, GraphQL, Zig, Haskell, CMake and INI files, everything after the first line that may start a string over several lines. An em-dash or invisible character there is changed only in a comment on a line of its own.",
          ],
        },
        "`rasp spell` never changes a word inside a key, a token, a hash or base64 text.",
        { h3: "Generated files" },
        "A file counts as generated when a comment at its top has the header of a generator:",
        {
          list: [
            "in Go the line `// Code generated ... DO NOT EDIT.` before the package clause;",
            "in every language a sentence such as `This file was automatically generated by x`, `<auto-generated>`, `@generated` or `DO NOT EDIT THIS FILE`;",
            "the first line that protoc, gRPC, Thrift, FlatBuffers, OpenAPI Generator, sqlc, bindgen, Cython, Qt, ANTLR, SWIG, GraphQL Code Generator and others write.",
          ],
        },
        "A comment that only talks about generated code does not count. Neither does a template such as a `.mustache` or `.tmpl` file, or a header that invites you to edit the file.",
        { h3: "Checksum lists" },
        "Besides `SHA256SUMS` and its like, these count as lists: `PKGBUILD`, `.cargo-checksum.json`, `atlas.sum`, Python `RECORD` files, the `MD5` file of an R package, the `SIGNATURE` file of a Perl package, Debian `.dsc` and `.changes` files, SPDX documents, `FILES.json` and `MANIFEST.json` of an Ansible collection, and `entry.json` of an F-Droid repository.",
        {
          list: [
            "A name is read from the folder of the list, so `release/SHA256SUMS` can name `../src/app.ts`. A list can also name files from up to three folders above it, and then counts when one of its hashes is the hash of the file.",
            "rasp reads the lists that git tracks and those in folders it checks. A list in a folder that git ignores counts when the folder is named `dist`, `build`, `out`, `target`, `release`, `releases`, `checksums` or `artifacts` and is next to the file or to a folder above it.",
            "When you name files or folders on the command line, a list that git does not track yet counts only in a folder above them.",
            "Hashes in an HTML `integrity` attribute and in the metadata of The Update Framework are not read as a list.",
          ],
        },
      ],
    },
    {
      title: "When to use it",
      blocks: [
        {
          list: [
            "Before every commit, with `--staged`, to stop secrets, conflict markers and debug calls from landing.",
            "In CI on every pull request, where it prints GitHub annotations by itself.",
            "After an agent or a large paste, with `--fix`, to clean whitespace, line endings and invisible characters.",
            "To enforce a rule of your own in every language, such as no em-dashes or no comments.",
          ],
        },
        "It does not know the types or the best practices of a language. For that, run [`rasp lint`](/docs/commands/lint/) too.",
      ],
    },
    {
      title: "Options",
      blocks: [
        { h3: "Choosing what to check" },
        {
          options: [
            {
              flag: "[PATHS]...",
              text: "Files or directories to check, relative to the current directory. Inside a directory, ignore files and `exclude` under `[files]` still apply.",
              default: "the project root",
            },
            {
              flag: "--changed [<REF>]",
              text: "Only check files that differ from `REF` in the working tree, plus untracked files. Deleted files are left out. Write `--changed main` or `--changed=main`.",
              default: "`HEAD` when the flag has no value",
            },
            {
              flag: "--staged",
              text: "Only check files staged in git. This is the flag for pre-commit hooks. It checks the files as they are on disk, so stage your changes first. When a staged file is missing from the disk, rasp names it and exits with code 2. Git LFS pointers are left out and named in a warning.",
            },
            {
              flag: "--affected [<REF>]",
              text: "In a monorepo, only check the packages changed since `REF` and every package that depends on them. Combined with `--changed` or `--staged`, only files in both sets are checked. Outside a workspace it fails with exit code 2. See [Monorepos](/docs/monorepos/).",
              default: "`HEAD` when the flag has no value",
            },
            {
              flag: "--rule <ID>",
              text: "Only run this rule. Repeat the flag for more rules: `--rule secrets --rule conflict-markers`. A custom rule is named by its `id`, with or without `custom/` before it. A rule the preset turns off runs at its `strict` level, or as an error when `strict` has it off too, and an id rasp does not know is an error that names the closest one.",
            },
          ],
        },
        { h3: "Fixing" },
        {
          options: [
            {
              flag: "--fix",
              text: "Apply safe fixes in place and report what is left. Only the rules marked autofix in [the rules list](/docs/rules/) and custom rules with `replace` change files.",
            },
          ],
        },
        { h3: "Output and exit code" },
        {
          options: [
            {
              flag: "--format <FORMAT>",
              text: "One of `pretty`, `compact`, `json`, `sarif`, `github`, `junit` or `gitlab`. See the table below.",
              default:
                "`pretty`, or `github` when the `GITHUB_ACTIONS` environment variable is set",
            },
            {
              flag: "-q, --quiet",
              text: "Print only the problem count, without findings or the timing line. `json`, `sarif`, `junit` and `gitlab` print in full, and `github` keeps its annotations.",
            },
            {
              flag: "--deny-warnings",
              text: "Exit with code 1 when there are warnings, not only errors.",
            },
            {
              flag: "--strict",
              text: "Exit with code 2 when a file that should have been checked was not, such as a source file with a NUL byte. Files left out on purpose, such as lock files and binary files, do not fail the run. `strict = true` under `[check]` in `rasp.toml` and `RASP_STRICT=1` do the same. Under GitHub Actions, rasp adds one warning annotation for each reason.",
            },
          ],
        },
        { h3: "Configuration" },
        {
          options: [
            {
              flag: "--config <CONFIG>",
              text: "Use this `rasp.toml` instead of searching for one. Its directory becomes the project root.",
            },
          ],
        },
      ],
    },
    {
      title: "Configuration",
      blocks: [
        "Everything `rasp check` does can be set in `rasp.toml`. A typical setup for an app repository:",
        {
          code: 'preset = "recommended"\n\n[files]\nexclude = ["fixtures/**", "*.generated.ts"]\n\n[rules]\nno-em-dash = "error"\ntodo-comments = "warn"\nmax-lines = { level = "warn", max = 1000 }\ndebug-leftovers = { level = "error", allow_paths = ["scripts/"] }\n\n[[overrides]]\nfiles = ["tests/**"]\nrules = { debug-leftovers = "off", max-lines = "off" }\n\n[[custom]]\nid = "no-lodash"\npattern = "from [\'\\"]lodash[\'\\"]"\nmessage = "import from lodash-es instead"\nfiles = ["src/**/*.ts"]\nreplace = "from \\"lodash-es\\""',
        },
        {
          defs: [
            [
              "`preset`",
              "Starting level for every rule: `recommended` (default), `strict` or `none`.",
            ],
            [
              "`files.exclude`",
              "Globs to skip, relative to the folder of the config that holds them. A pattern without a slash matches at any depth.",
            ],
            [
              "`fix.include`",
              "Kinds of files that fixes leave alone by default and may change in this project. See [What a fix leaves alone](#what-a-fix-leaves-alone).",
            ],
            [
              "`[rules]`",
              'A level per rule, `"error"`, `"warn"` (or `"warning"`) or `"off"`, or a table with `level` and the rule\'s options.',
            ],
            [
              "`[[overrides]]`",
              'Rule levels and options for files matching `files` globs, such as `max-lines = { level = "error", max = 500 }`. Later entries win.',
            ],
            [
              "`[[custom]]`",
              "Your own regex rules. With `replace`, `--fix` rewrites each match.",
            ],
          ],
        },
        "The [configuration guide](/docs/configuration/) explains every key, and each [rule page](/docs/rules/) lists that rule's options.",
      ],
    },
    {
      title: "Output and exit codes",
      blocks: [
        "Without `--format` you get the output shown [at the top](#try-it): findings grouped by file, each with its line of code, and then a summary.",
        {
          table: {
            head: ["Format", "What it prints", "Use it for"],
            rows: [
              [
                "`pretty`",
                "Findings grouped by file with source excerpts, then a summary. Colored on a terminal.",
                "Reading in a terminal.",
              ],
              [
                "`compact`",
                "One `path:line:col: level [rule] message` line per finding, then a count line.",
                "Editors, `grep` and quick scripts.",
              ],
              [
                "`json`",
                "One JSON object. Its [fields](#fields-of-the-json-output) are below.",
                "Your own tooling.",
              ],
              [
                "`sarif`",
                "A SARIF 2.1.0 log with one run, the rules that fired and their help links.",
                "GitHub code scanning and other SARIF viewers.",
              ],
              [
                "`github`",
                "`::error` and `::warning` workflow commands, then the plain pretty output. When `GITHUB_STEP_SUMMARY` is set, it also appends a table of findings per rule to the job summary.",
                "GitHub Actions annotations on the pull request.",
              ],
              [
                "`junit`",
                "A JUnit XML report with one test case per file that has findings and one skipped test case per file that was left out. Errors are failures, warnings go to `system-out`.",
                "CI systems that show test reports.",
              ],
              [
                "`gitlab`",
                "A GitLab Code Quality JSON array with a stable fingerprint per finding. Errors are `major`, warnings `minor`.",
                "GitLab merge request widgets.",
              ],
            ],
          },
        },
        "The exit code says how the run ended:",
        {
          table: {
            head: ["Exit code", "Meaning"],
            rows: [
              [
                "`0`",
                "No errors, and no warnings when `--deny-warnings` is set.",
              ],
              [
                "`1`",
                "At least one error, or a warning with `--deny-warnings`. With `--fix`, also a problem of any severity that a fix [must leave alone](#what-a-fix-leaves-alone).",
              ],
              [
                "`2`",
                "rasp could not run: an invalid `rasp.toml`, a path that does not exist, `--changed` or `--staged` outside git, a staged file that is missing from the disk, `--affected` outside a workspace, a file or folder that cannot be read, or a system that refuses the threads rasp needs. The reason is printed on stderr after `rasp:`. Also when a tool crashed on a file: that file is named and left out, and every other file is still checked.",
              ],
            ],
          },
        },
        "The exit code is the same when a program stops reading the output early, as in `| head` or `2>&1 | head`.",
        "Colors follow the terminal. Set `NO_COLOR=1` to turn them off, or `FORCE_COLOR=1` to keep them when piping.",
        { h3: "Fields of the JSON output" },
        {
          table: {
            head: ["Field", "Holds"],
            rows: [
              [
                "`version`, `root`, `filesChecked`, `durationMs`",
                "The version of rasp, the project root, the number of checked files and the time in milliseconds.",
              ],
              [
                "`summary`",
                "The counts `errors`, `warnings` and `fixable`, then `filesFixed`, the files that `--fix` changed, and `fixesApplied`, the problems that are gone. `complete` is `false` when something could not be checked. `fixesApplied` is `null` when a linter of `rasp lint` changed files and did not say how many problems it fixed.",
              ],
              [
                "`diagnostics`",
                "The findings, each with `rule`, `severity`, `path`, `line`, `column`, `end_line`, `end_column`, `message`, `source` and `fixable`. `unsafe_fix` is there when the repair needs `--unsafe-fixes` of `rasp lint`.",
              ],
              ["`failed`", "What could not be checked."],
              [
                "`skipped`",
                "Each file that was not checked, with `path` and `reason`. `byDesign` is `true` for files that rasp never checks, such as lock files.",
              ],
              ["`leftOut`", "The folders left out by default."],
              [
                "`partlyLeftOut`",
                "Only when there are any: folders that were read in part, with what was not read (`Python`, `all but Python` or `some`).",
              ],
              [
                "`withoutLinter`",
                "For `rasp lint`, only when there are any: the number of files for each file ending of a programming language that has no linter in rasp.",
              ],
              [
                "`noFileChecked`",
                "Only when no file was checked: a `message`, and in `leftOutBy` the files that left them out.",
              ],
            ],
          },
        },
      ],
    },
    {
      title: "In git hooks",
      blocks: [
        "Run it on staged files before each commit with [rasp hooks](/docs/hooks/):",
        {
          code: '[[hooks.pre-commit.commands]]\nname = "rasp"\nrun = "rasp check --staged --deny-warnings"',
        },
        "Then `rasp hooks install` writes the git hook. A failing check blocks the commit and prints the findings:",
        {
          code: checkHook,
        },
      ],
    },
    {
      title: "In CI",
      blocks: [
        "On GitHub Actions, the `pulkitxm/rasp` action installs rasp and puts it on `PATH`. Inside Actions the format switches to `github` by itself, so findings show up as annotations on the pull request:",
        {
          title: ".github/workflows/rasp.yml",
          code:
            "- uses: actions/checkout@v5\n  with:\n    fetch-depth: 0\n- uses: pulkitxm/rasp@v" +
            version +
            "\n  with:\n    run: \"false\"\n- run: rasp check --changed origin/${{ github.base_ref || 'main' }}",
        },
        "To run check together with fmt and lint, use the action's default `ci` pipeline instead. See [CI](/docs/ci/).",
        "On GitLab, write a Code Quality report:",
        {
          title: ".gitlab-ci.yml",
          code: "rasp:\n  script:\n    - rasp check --format gitlab > gl-code-quality.json\n  artifacts:\n    when: always\n    reports:\n      codequality: gl-code-quality.json",
        },
      ],
    },
    {
      title: "Recipes",
      blocks: [
        {
          recipes: [
            {
              command: "rasp",
              text: "Check the whole project with the default preset.",
            },
            {
              command: "rasp --fix",
              text: "Fix trailing whitespace, final newlines, and invisible characters and em-dashes outside of values in place. Line endings and curly quotes are fixed too once you turn on `no-crlf` and `no-smart-quotes`.",
            },
            {
              command: "rasp --changed main",
              text: "Check only the files that differ from `main`, plus untracked files.",
            },
            {
              command: "rasp --staged --deny-warnings",
              text: "Gate a commit on the staged files, failing on warnings too.",
            },
            { command: "rasp src docs", text: "Check two directories only." },
            {
              command: "rasp --rule secrets --rule conflict-markers",
              text: "Run two rules and nothing else.",
            },
            {
              command: "rasp --fix --rule trailing-whitespace",
              text: "Apply one kind of fix across the repository.",
            },
            {
              command: "rasp --format sarif > rasp.sarif",
              text: "Write a SARIF file for code scanning.",
            },
            {
              command: "rasp --format json | jq '.summary'",
              text: "Read the error and warning counts from a script.",
            },
            { command: "rasp -q", text: "Print just the summary line." },
            {
              command: "rasp --affected=origin/main",
              text: "In a monorepo, check only changed packages and their dependents.",
            },
          ],
        },
      ],
    },
    {
      title: "What it replaces",
      blocks: [
        "`rasp check` does the work of these hooks and rules in one run:",
        {
          table: {
            head: ["Tool or hook", "rasp rule"],
            rows: [
              [
                "pre-commit-hooks `trailing-whitespace`",
                "[trailing-whitespace](/docs/rules/trailing-whitespace/)",
              ],
              [
                "pre-commit-hooks `end-of-file-fixer`",
                "[final-newline](/docs/rules/final-newline/)",
              ],
              [
                "pre-commit-hooks `mixed-line-ending` with `--fix=lf`",
                "[no-crlf](/docs/rules/no-crlf/)",
              ],
              [
                "pre-commit-hooks `check-merge-conflict`",
                "[conflict-markers](/docs/rules/conflict-markers/)",
              ],
              [
                "pre-commit-hooks `check-json` and `check-toml`",
                "[json-syntax](/docs/rules/json-syntax/) and [toml-syntax](/docs/rules/toml-syntax/)",
              ],
              [
                "pre-commit-hooks `detect-private-key` and `detect-aws-credentials`",
                "[secrets](/docs/rules/secrets/)",
              ],
              [
                "pre-commit-hooks `check-added-large-files`",
                "[max-file-size](/docs/rules/max-file-size/)",
              ],
              [
                "ESLint `no-console` and `no-debugger`",
                "[debug-leftovers](/docs/rules/debug-leftovers/), also for Python, Rust and Ruby",
              ],
            ],
          },
        },
        "These rules are written for rasp, so they can differ from the originals in details. Each rule page says what it matches. [`rasp hooks migrate`](/docs/hooks/#migrating) turns the pre-commit hooks into `rasp check --rule` commands.",
      ],
    },
    {
      title: "Limits and troubleshooting",
      blocks: [
        {
          defs: [
            [
              "A file I expected is not checked",
              "It is probably ignored by `.gitignore`, `.raspignore` or `files.exclude`, lies in a folder that rasp leaves out by default, or is a lock file, a minified file or binary. Name the file, as in `rasp check path/to/file`: a named file is checked even when `.gitignore` or `.raspignore` leaves it out. What `files.exclude` names, lock files, minified files and binary files are still left out.",
            ],
            [
              "A nested `rasp.toml` is not applied",
              "Config is found per file, but a `rasp.toml` inside a directory that `files.exclude` of the config above it covers is read only when you run rasp inside that directory, and `--config` uses the file you name for every file. Settings for the run itself, such as `[hooks]` and `[tasks]`, [come from the config nearest the directory you run rasp in](/docs/maintaining-config/#per-run).",
            ],
            [
              "A `rasp-ignore my-rule` comment does not silence my custom rule",
              "A comment needs the name in the output, with the prefix: `rasp-ignore custom/my-rule`. `--rule`, `[rules]` and `[[overrides]]` take both spellings.",
            ],
            [
              "`rasp: invalid config ... unknown field`",
              "rasp rejects keys it does not know, so a typo stops the run. The message lists the accepted keys. A misspelled rule id in `[rules]` or `[[overrides]]` fails the same way with `unknown rule` and the closest id.",
            ],
            [
              "`--staged` misses my latest edit",
              "It selects staged files but reads them from disk. Stage the edit, or use `rasp hooks run pre-commit`, which stashes unstaged changes first.",
            ],
            [
              "`rasp: not inside a git repository`",
              "`--changed` and `--staged` need git. Drop them, or run inside a repository.",
            ],
          ],
        },
      ],
    },
    {
      title: "Changelog",
      blocks: [
        "Every change to what `--fix` writes, or to when a run fails, is listed here with an example. `·` stands for a blank.",
        { h3: "After 0.1.6" },
        {
          table: {
            head: ["Rule", "Text", "Before", "Now"],
            rows: [
              [
                "`trailing-whitespace`",
                '`text = """a··` in a Python string of several lines, `a··` in a here-document, `··b··` in a YAML block',
                "The blanks at the end were removed, which changed the value.",
                "Reported with `(not fixed: part of a value)`.",
              ],
              [
                "`trailing-whitespace`",
                "`` `c··`` in a template literal of several lines, also next to a lone backtick in JSX text or in `{{ }}` of a Vue template, `title=\"a··` in an attribute of several lines, `a··` after `__halt_compiler();` in PHP, `'b··` in an Elixir charlist",
                "The blanks at the end were removed, which changed the value.",
                "Reported with `(not fixed: part of a value)`. In `class`, `style` and other attributes where blanks mean nothing they are still removed.",
              ],
              [
                "`trailing-whitespace`",
                "`a··` in `notes.xyz`, a format rasp does not know",
                "The blanks were removed.",
                "Reported with `(not fixed: rasp does not know this format)`.",
              ],
              [
                "`trailing-whitespace`",
                "`a|b··` in a `.psv` table",
                "The blanks were removed.",
                "Not reported, as in `.csv` and `.tsv`.",
              ],
              [
                "`final-newline`",
                "`let a = 1;`, a line break, then `···` at the end of the file",
                "A line break was added, so the file ended in an empty line.",
                "The last line is removed. The file ends in `let a = 1;` and one line break after one run.",
              ],
              [
                "`final-newline`",
                "An empty line at the end of a `.csv` file",
                "The line was removed.",
                "Reported with `(not fixed: part of a value)`, because it can be a row.",
              ],
              [
                "`final-newline`",
                "A file with CRLF line endings and none at its end",
                "`LF` was added.",
                "`CRLF` is added.",
              ],
              [
                "`no-crlf`",
                "`echo a` with a CRLF in `a.bat`",
                "Changed to `LF`, which Windows cannot always run.",
                "Not reported, as in `.cmd` files.",
              ],
              [
                "`invisible-unicode`",
                "A zero width space between `*` and `/` in a comment",
                "Removed, which ended the comment early.",
                "Reported with `(not fixed: it keeps two characters apart)`.",
              ],
              [
                "`invisible-unicode`",
                "A zero width space in the text of an HTML, XML or SVG page",
                "Removed, which changed where a line can break.",
                "Reported with `(not fixed: part of a value)`.",
              ],
              [
                "Every rule",
                "A file from the [list above](#what-a-fix-leaves-alone), such as one named in `SHA256SUMS`",
                "Fixed, and the exit code was `0`.",
                "Left as it is and named. The exit code is `1`.",
              ],
              [
                "Every rule",
                "A file or folder that could not be read, for example without permission",
                "A warning, and the exit code was `0`.",
                "The same warning, and the exit code is `2`.",
              ],
              [
                "Every rule",
                "A conflict marker in `a.js` saved as Latin-1 or UTF-16",
                "The file was not read, and the exit code was `0`.",
                "Reported, and the exit code is `1`. `--fix` does not write the file.",
              ],
              [
                "Every rule",
                "A conflict marker in a file of 2 MiB, over the `max-file-size` budget",
                "Only the size was reported.",
                "Both are reported. Of a file over 10 MiB, only the size is.",
              ],
              [
                "`trailing-whitespace`",
                "A file with the header of a generator such as Stencil, glad, MIDL, versioneer or the SQLite scripts",
                "The blanks were removed.",
                "Reported with `(not fixed: a generated file)`.",
              ],
            ],
          },
        },
        "The changes to `rasp spell --fix` are in [its own changelog](/docs/commands/spell/#changelog), those to `rasp fmt` in [the one of fmt](/docs/commands/fmt/#changelog).",
      ],
    },
  ],
  related: [
    { href: "/docs/rules/", label: "All rules" },
    { href: "/docs/configuration/", label: "Configuration" },
    { href: "/docs/raspignore/", label: ".raspignore" },
    { href: "/docs/hooks/", label: "Git hooks" },
    { href: "/docs/ci/", label: "CI" },
    { href: "/docs/commands/lint/", label: "rasp lint" },
  ],
};

export default guide;
