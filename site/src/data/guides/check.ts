import type { CommandGuide } from "../commands";
import { version } from "../site";
import checkPretty from "../../../../tests/fixtures/docs/check-pretty/output.txt?raw";
import checkHook from "../../../../tests/fixtures/docs/check-hook/output.txt?raw";

const guide: CommandGuide = {
  group: "Check and fix",
  lead: "`rasp check` runs rasp's [native rules](/docs/rules/) over every text file in the project: secrets, conflict markers, invisible Unicode, debug leftovers, whitespace, line endings, file budgets and broken JSON or TOML. It is the default command, so `rasp` and `rasp check` do the same thing. Use it as the fast first gate in your editor, your git hooks and CI.",
  sections: [
    {
      title: "How it works",
      blocks: [
        { h3: "Finding the project and its config" },
        "For each file it checks, rasp looks for `rasp.toml` or `.rasp.toml` in the directory of that file and then in each parent, stopping at the directory that holds `.git`. Every config it finds on the way is merged, the nearest one winning, unless one of them sets `root = true`, and globs match from the directory of the config that declares them. The directory of the config nearest the current directory becomes the project root, and all paths in the output are relative to it. With no config at all, the root is the git repository root and the recommended preset applies.",
        "`--config path/to/rasp.toml` skips the search, reads only that file and makes its directory the root. The file may have another name, such as `team.toml`.",
        { h3: "Choosing files" },
        "rasp walks the root, or the paths you pass, in parallel. It honors `.gitignore`, `.ignore`, `.git/info/exclude` and [`.raspignore`](/docs/raspignore/) files, even outside a git repository, plus `files.exclude` from `rasp.toml`. It always skips dependency folders such as `node_modules` and `.venv`, and build output folders such as `target`, `dist`, `build`, `out` and `.next`. A `build`, `dist`, `out`, `target` or `coverage` folder inside a `src` tree is source, like the Java package `src/main/java/org/acme/build`, so rasp checks it. So is an `out`, `target` or `coverage` folder with files git tracks, such as `video/out` in a C project, unless it sits next to a `package.json`, and a `build` folder with files git tracks, unless the `package.json` beside it publishes it. A `build`, `dist`, `out`, `target` or `coverage` folder that holds an `__init__.py` is a Python package, so rasp checks it too, even when git does not track it or a `package.json` sits beside it. `rasp lint` and `rasp fmt` still skip the Python files of a `dist` folder unless you name them, because ruff excludes `dist` by default. rasp also checks any of these folders that is a Rust crate or directly holds one, and any that directly holds a Rust, Swift or Dart file that git tracks, like the modules of a `build.rs`. These crate, package and Rust, Swift or Dart rules leave out a folder with a `CACHEDIR.TAG`, which cargo writes into its output. Vendored folders (`vendor`, `external`, `third_party`, `3rdparty` and other spellings of the last two) are skipped too unless `[files] vendored = true`. A folder whose Java or Kotlin files declare it as their package, like `org/acme/external`, is source and is checked. Hidden files like `.github/workflows/ci.yml` are checked; `.git` is not.",
        "Some files are skipped: lockfiles (`package-lock.json`, `Cargo.lock`, `go.sum` and the like), files with a minified name (`*.min.*`), `.map` files, snapshots, encrypted files (`.enc`, `.encrypted`, `.gpg`, `.pgp`, `.age`), binary formats by extension, and files of an unknown format with a NUL byte in the first 8 KiB. Only the rule [`secrets`](/docs/rules/secrets/) looks into minified files and source maps, because a key that a bundler wrote there is public as soon as it is pushed. The summary counts them all, as in `Skipped 5 files: 3 binary, 2 lock file`, and `--format json` names each with its reason. The folders that rasp leaves out by default, such as `node_modules`, `dist` and `vendor`, get a line of their own, `Left out 2 folders by default: dist, vendor; name a folder to include it`, and are listed under `leftOut` in the JSON and SARIF reports. Of a build output such as `dist`, the rule [secrets](/docs/rules/secrets/) still reads the files that Git tracks. The other machine formats print that line on stderr.",
        "A text file in another encoding, such as Latin-1 or UTF-16 with a byte order mark, is checked too, but `--fix` never writes it: a problem that it would fix is reported with `(not fixed: a file in another encoding than UTF-8)`, and `check --fix` exits `1`. A source file with a NUL byte cannot be checked: it is counted as skipped, and `--strict` fails for it.",
        { h3: "Running the rules" },
        "Each file is read once, matched to a language by its name, or by its first line when it is a script without an extension, and every enabled rule runs on it. Some rules only apply to some files: `json-syntax` to JSON, `toml-syntax` to TOML, `debug-leftovers` to JavaScript, TypeScript, Vue, Svelte, Astro, Python, Rust and Ruby, and `no-smart-quotes` to code. A file larger than the `max-file-size` budget is reported, and the other rules read it up to 10 MiB. With that rule off, such a file is counted as skipped. `lockfile-conflict` looks at the whole file list once.",
        "With `--fix`, rasp applies every safe fix to the file, runs the rules again until none is left to apply, writes the file once and reports what remains. A line with a `rasp-ignore` comment keeps the problems it names. Fixes never overlap: when two fixes touch the same text, one wins and the other rule looks at the new text. The `replace` of a custom rule is applied once per run, in the order of the rules.",
        { h3: "What a fix never touches" },
        "A fix never changes a value that a program reads. A problem inside such a value is reported and left for you. Only the `replace` of a custom rule is applied wherever its pattern matches.",
        {
          list: [
            "A comment that a program reads, such as `//go:embed`, `webpackChunkName`, the output of a Go example, or the `## help` text that a Makefile prints.",
            "Text in a string, a heredoc, a YAML block, an XML element or a code example in Markdown.",
            "The trailing spaces of an assignment line and of a `define` block in a Makefile.",
            "Trailing spaces in an HTML, Vue, Svelte or Astro page that sets `white-space: pre`, `pre-wrap` or `break-spaces`, and in a PHP template that does so or that prints a `<pre>` or `<textarea>` from PHP code.",
            "Every space, line break and value in a file whose strings or comments cannot be followed, such as a file that ends inside an unclosed string or comment.",
            "A file of a kind rasp does not know, such as `.properties` or `.env`, a Helm template, and any file that rasp cannot read with certainty.",
            "In Lua, Dart, Scala, Groovy, Erlang, Elixir, Lisp, Nim, Julia, R, CMake, GraphQL, Zig, Haskell, fish, just and INI files, everything from the first line that may start a string over several lines. In these languages an em-dash or an invisible character is changed only in a comment on its own line.",
            "Every value in a file that [a fix leaves alone](#what-a-fix-leaves-alone). The `replace` of a custom rule leaves such a file alone too.",
          ],
        },
        "A fix that uncovers another problem is applied too, and the count names every fix. A file that still changes after 16 passes is left as it was and named, and the run exits non-zero. [Some files and values](#what-a-fix-leaves-alone) are never changed.",
        "Results are kept per file in the [result cache](/docs/performance/#the-result-cache), so files that did not change since the last run with the same config are not checked again. On a large project, also scope runs with `--changed` or `--staged`.",
        { h3: "What it does not do" },
        "`rasp check` runs only rasp's own rules. Formatting, language linters and spelling are separate commands: [`rasp fmt`](/docs/commands/fmt/), [`rasp lint`](/docs/commands/lint/) and [`rasp spell`](/docs/commands/spell/). The [`ci` pipeline](/docs/pipelines/) runs check, fmt and lint together.",
      ],
    },
    {
      title: "What a fix leaves alone",
      blocks: [
        "In some files a changed blank is a broken file. No `--fix` changes the files in this list. A problem in them is still reported, and the message says why it was not fixed, such as `trailing whitespace (not fixed: a file listed in a checksum file)`. `rasp fmt`, `rasp lint --fix` and `rasp deadcode --fix` name the files they left alone, also with `-q`, up to twenty of each kind.",
        {
          list: [
            "Encrypted files: SOPS, Ansible Vault, age, PGP and git-crypt.",
            "Signed files, also when the signature is in a file beside them, such as `install.sh.asc`, and signed PowerShell scripts.",
            "Checksum files such as `SHA256SUMS` and `.sfv`, and every file that a list names. A name is read from the folder of the list, so `release/SHA256SUMS` can name `../src/app.ts`; a list can also name files from up to three folders above it, and then counts when one of its hashes is the hash of the file. `PKGBUILD`, `.cargo-checksum.json`, `atlas.sum`, Python `RECORD` files, the `MD5` file of an R package, the `SIGNATURE` file of a Perl package, Debian `.dsc` and `.changes` files, SPDX documents, the `FILES.json` and `MANIFEST.json` of an Ansible collection, and the `entry.json` of an F-Droid repository count as lists.",
            "Files that hold a hash of their own content in a comment. rasp computes the hash, so any other hash in a comment does not count. The same goes for the hash of a block that Argument Clinic or cog wrote into a file.",
            "Keys and certificates, `known_hosts`, `.netrc`, `.env` and other credentials files.",
            "Lock files, Git LFS pointers, patches, emails and files in another encoding than UTF-8.",
            "Database migrations, which tools such as Flyway compare by checksum: `.sql` files whose name starts with a number in a folder such as `migrations`, `migrate` or `drizzle`, the `migration.sql` files of Prisma, Flyway names such as `V1__init.sql` and `R__view.sql` in any folder, and Liquibase changelogs in SQL, YAML, JSON and XML.",
            "Golden files, snapshots and recorded responses, such as `.snap` files and the JSON, YAML, text and HTML files in a `__snapshots__` or `cassettes` folder. In a path with `test`, `spec` or `snapshot` in it, `*.approved.*`, `*.received.*`, `*.verified.*` and `*.expected.*` count too. Source code in such a folder is fixed like any other code.",
            "Generated files, licence texts and test data such as `fixtures` and `testdata` folders, or `invalid`, `data`, `resources`, `files` and `issue_files` folders inside of `tests`, and text, Markdown and HTML files anywhere below `tests`, except a readme. `rasp fmt` still formats these.",
            "Minified JavaScript and CSS, source maps, and files that end in a `sourceMappingURL` comment, known by their content. `rasp fmt` skips these and names them, and still exits `0`.",
          ],
        },
        "A file counts as generated when a comment at its top has the header of a generator. In Go that is the line `// Code generated ... DO NOT EDIT.` before the package clause, at any depth. In every language it is a sentence such as `This file was automatically generated by x`, `<auto-generated>`, `@generated` or `DO NOT EDIT THIS FILE`, or the first line that protoc, gRPC, Thrift, FlatBuffers, OpenAPI Generator, sqlc, bindgen, cbindgen, Cython, Qt, ANTLR, SWIG, GraphQL Code Generator and others write. A comment that only talks about generated code, such as `// Code generated by the server is checked here.`, does not count. Neither does a template such as a `.mustache` or `.tmpl` file, or a header that invites you to edit the file.",
        "A `--fix` run that leaves such a file with a problem in it exits `1`, also when the problem is only a warning, and `rasp fmt` exits `1` when it leaves a file that it would change.",
        "`rasp fmt --check`, `--diff` and `-l` count a file that `rasp fmt` would change and must leave alone as not formatted. They name it with the reason and exit `1`, and `json`, `sarif` and the other report formats list it. To make such a file pass, exclude it with `files.exclude` or `.raspignore`, or let rasp fix its kind:",
        {
          code: '[fix]\ninclude = ["snapshots", "migrations"]',
        },
        "`include` takes `migrations`, `snapshots`, `fixtures`, `generated`, `licences` and `minified`. The other kinds are never fixed. See [`[fix]`](/docs/configuration/#fix).",
        "rasp reads the checksum lists that git tracks and those in folders it checks. A list in a folder that git ignores counts when the folder is named `dist`, `build`, `out`, `target`, `release`, `releases`, `checksums` or `artifacts` and is next to the file or to a folder above it. rasp does not look in other ignored folders. When you name files or folders on the command line, a list that git does not track yet counts only in a folder above them. The hashes in an HTML `integrity` attribute and in the metadata of The Update Framework are not read as a list.",
        "In every other file, a fix leaves values alone. rasp does not remove blanks inside a string of more than one line, an HTML attribute such as `title`, a here-document, a YAML block, a `.properties` or Makefile value, or a `<pre>` element. It keeps a blank line at the end of a CSV file, and an invisible character that holds two others apart, such as `*` and `/` in a comment. In a text format rasp does not know, it reports trailing blanks and does not remove them. `rasp spell` never changes a word inside armour, a token, a hash or base64 text.",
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
            "As a policy gate for things no linter checks across languages, such as a ban on em-dashes or on comments.",
          ],
        },
        "It is not a type checker or a linter for one language. Pair it with `rasp lint` for that.",
      ],
    },
    {
      title: "Options",
      blocks: [
        { h3: "Strict runs" },
        {
          options: [
            {
              flag: "--strict",
              text: "Exit `2` when a file that should have been checked was not, such as a source file with a NUL byte. Also `strict = true` under `[check]` in `rasp.toml`, or `RASP_STRICT=1`. Files left out on purpose, such as lockfiles and binary files, do not fail the run. Under GitHub Actions, rasp adds one warning annotation for each reason.",
            },
          ],
        },
        { h3: "Choosing what to check" },
        {
          options: [
            {
              flag: "[PATHS]...",
              text: "Files or directories to check, relative to the current directory. Ignore files and `files.exclude` still apply inside them.",
              default: "the project root",
            },
            {
              flag: "--changed [<REF>]",
              text: "Only check files that differ from `REF` in the working tree, plus untracked files. Deleted files are left out. Write `--changed main` or `--changed=main`.",
              default: "`HEAD` when the flag has no value",
            },
            {
              flag: "--staged",
              text: "Only check files staged in git. This is the flag for pre-commit hooks. It checks the files as they are on disk, so stage your changes before you run it. A staged file that is missing from the disk is named in a warning, and rasp exits with code 2 when it would have checked that file. Git LFS pointers are left out and named in a warning.",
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
        "The default `pretty` output groups findings by file and underlines the offending text, then prints a summary. In a small project with a broken JSON file, a Python `breakpoint()` and a TypeScript debug call it looks like this:",
        {
          code: checkPretty,
        },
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
                "An object with `version`, `root`, `filesChecked`, `durationMs`, a `summary` of errors, warnings, fixable, `filesFixed`, the files that `--fix` changed, `fixesApplied`, the problems that are gone, which is `null` when `rasp lint` changed files and a linter did not say how many problems it fixed there, and whether the run was `complete`, a `failed` array of what could not be checked, a `skipped` array with the path and reason of each file left out, a `leftOut` array with the folders left out by default, a `partlyLeftOut` array, only when there is something in it, with the folders that were read in part and what was not read (`Python`, `all but Python` or `some`), a `noFileChecked` object, only when no file was checked, with a `message` and the files that left them out in `leftOutBy`, and a `diagnostics` array with rule, severity, path, line, column, end position, message, source line and `fixable`, and with `unsafe_fix` when the repair needs `--unsafe-fixes`.",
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
        "`rasp check` covers the file hygiene hooks that projects usually collect from several tools, in one parallel pass over every language:",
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
        "These are rasp's own implementations, not ports, so there is no parity number. Each rule page states exactly what it matches. `rasp hooks migrate` maps these pre-commit hooks to `rasp check --rule` for you.",
      ],
    },
    {
      title: "Limits and troubleshooting",
      blocks: [
        {
          defs: [
            [
              "A file I expected is not checked",
              "It is probably ignored by `.gitignore`, `.raspignore`, `files.exclude` or the built-in excludes, or it is a lockfile, a minified file or binary. Pass the file directly, as in `rasp check path/to/file`: an explicit file is checked even when `.gitignore` or `.raspignore` would skip it. `files.exclude` and the lockfile, minified and binary skips still apply.",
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
              "rasp rejects keys it does not know, so a typo fails loudly. The message lists the accepted keys. A misspelled rule id in `[rules]` or `[[overrides]]` fails the same way with `unknown rule` and the closest id.",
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
