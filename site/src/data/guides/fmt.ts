import type { CommandGuide } from "../commands";
import {
  biomeOptions,
  engines,
  parity,
  prettierOptions,
  sources,
} from "../fmt";
import {
  battle,
  causes,
  changedFaults,
  costs,
  largeCosts,
  largeFaults,
  peerCosts,
  peerFaults,
  plainFaults,
} from "../battle";
import fmtUnsupported from "../../../../tests/fixtures/docs/fmt-unsupported/output.txt?raw";
import fmtParser from "../../../../tests/fixtures/docs/fmt-parser/output.txt?raw";
import fmtCheck from "../../../../tests/fixtures/docs/fmt-check/output.txt?raw";
import fmtDiff from "../../../../tests/fixtures/docs/fmt-diff/output.txt?raw";

const percentRows = (
  rows: Record<string, { files: number; matched: number; percent: number }>,
) =>
  Object.entries(rows).map(([language, row]) => [
    language,
    String(row.files),
    String(row.matched),
    `${row.percent}%`,
  ]);

const biomeParity = (
  parity as {
    againstBiome?: Record<
      string,
      { files: number; matched: number; percent: number }
    >;
  }
).againstBiome;

const guide: CommandGuide = {
  group: "Check and fix",
  lead: "`rasp fmt` formats every supported file in your project in place, with formatters compiled into rasp, so there is nothing else to install. It covers web languages, Python, Rust, Swift, Dart, Go, Ruby, PHP, Terraform, shell, SQL, C, C++, Java and Kotlin. It reads the Prettier, Biome, EditorConfig and ruff settings you already have, so the style of your project does not change when you switch.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "rasp walks the paths you give it, or the folder you are in, and picks a formatter for each file from its extension or name. A script without an extension, such as `hooks/pre-commit`, is formatted by its first line: shell, Python, Ruby, JavaScript for `node` and `deno`, and PHP. `gradlew` and `mvnw` stay as Gradle and Maven write them. The walk skips what `.gitignore`, `.raspignore`, `[files] exclude` and `.prettierignore` exclude, plus the files listed with `--ignore-path`. ruff finds the Python files itself, and rasp passes it the paths that `.raspignore` and `[files] exclude` skip, so one exclude list covers every language; `.prettierignore` and `--ignore-path` do not apply to Python. Files no formatter handles are left alone.",
        "One run has two parts. Python files (`.py`, `.pyi`, `.ipynb` and Python scripts without an extension) go to ruff's formatter, which runs inside rasp with ruff's own command line parser, so every `ruff format` flag works and the output is what ruff prints. In rare cases the text that ruff writes would no longer parse. rasp then leaves the file as it was, names it and exits `2`. Every other file goes to the engine in the tables below. Python code blocks in a `.md` file, fenced as `python`, `py`, `python3`, `py3`, `pyi` or `pycon`, are formatted by ruff with the settings it would use for that file, as `ruff format` does, and the file still counts once. A fence inside an HTML block, such as one right under a `<div>` with no blank line between them, is raw HTML in Markdown, so rasp leaves it as written. So is a fence that holds a piece copied out of a list or a call, such as `timeout=30,`, because on its own the comma would turn it into a tuple. A fence that ruff would turn into code that does not parse also stays as it was. ruff prints its report for each Python file first, then rasp prints one line per other changed file and one total that counts the files of both parts, so the ✓ or ✗ matches the exit code. The exit code is the higher of the two parts. When a run has only Python files, the output is exactly ruff's, summary included. With `--diff`, or with `pylint` or `azure` as the `--output-format`, rasp's total counts only the other files. With `--check --output-format json`, the whole output is one object: `diagnostics` holds entries in ruff's shape (ruff's entries for Python files, an `unformatted` entry for each other file that would change and a `failed-to-format` entry for each file rasp could not format) and `skipped` holds the `path` and `reason` of each file that was left out, with `byDesign: true` when that was on purpose. With `json-lines`, each entry of `diagnostics` is one line, and each left out file is one line of the form `{\"skipped\": {\"path\": ..., \"reason\": ...}}`. There is no text summary. `github`, `gitlab`, `junit`, `rdjson` and `sarif` also give one report with all files.",
        "`rasp fmt --help` lists ruff format's flags, which pass straight through for Python, together with the flags rasp adds for the other languages, such as `--staged`, `--changed`, `-l` and `--stdin-filepath`. Every option is described under Options on this page.",
        { h3: "Engines compiled into rasp" },
        {
          table: {
            head: ["Files", "Engine"],
            rows: engines.map((row) => [row.files, row.engine]),
          },
        },
        "SQL is also compiled in: `.sql` files are rewritten with the layout and keyword case rules of sqruff 0.44.0 that your config enables. Its other fixes can change what a query does, so only `rasp lint --fix` applies them. `rasp fmt` and `rasp lint` leave out what `.sqruffignore` and `.sqlfluffignore` name. `rasp fmt` formats a file statement by statement and has no size limit of its own below 10 MiB. A file with `noqa` comments, settings inside it, a templater, mixed line endings, a statement or client command that only the [second reading](/docs/languages/) of rasp knows or, if the dialect is ANSI, Athena or Redshift, a backslash is formatted as a whole, and sqruff gives up on such a file when it has more than a few hundred kilobytes. `rasp lint` skips a file larger than 20,000 bytes and prints a warning. If your config sets `large_file_skip_byte_limit`, both follow it; `0` turns the limit off. With `large_file_skip_fail = True` such a file fails the run.",
        "Before rasp writes a SQL file, it reads the old and the new text with a second reader that sqruff has no part in, and compares them word by word: names, values, strings, operators and comments. White space may differ, the case of a word may differ only where a capitalisation rule fixed that very word, and a comma or an operator may move past a comment. When anything else differs, the file stays as it was, rasp names it with the line, and `rasp fmt` ends with exit code 2. A file that sqruff cannot parse also stays as it was, is named in a warning and makes the run end with exit code 2, so check that the dialect is right when you see one. When no config sets a dialect, rasp [chooses one](/docs/languages/) for each file that `ansi` cannot read, and says which. With `--range`, a SQL file stays as it was when formatting only those lines would change the code or the case of a name. `rasp fmt --check` then ends with exit code 2, because it could not check the file. So does `rasp lint` for a file that sqruff cannot parse. If sqruff crashes on a file, or runs past [`[limits]`](/docs/configuration/#limits) on it, rasp names that file, leaves it as it was, formats the others and ends with exit code 2.",
        "Client commands such as `\\connect` and template tags such as `{{ ref('a') }}` stay byte for byte in a SQL file, and the SQL around them is formatted. Such a file is formatted as a whole, up to 1 MiB.",
        "Terraform is compiled in too: `.tf`, `.tfvars`, `.tftest.hcl`, `.tfmock.hcl` and `.tfquery.hcl` files get the output of `terraform fmt` 1.17.3, checked on the files of 240 public repositories, without the Terraform binary. `.proto` files get the output of `buf format` 1.76.0, checked on the files of 248 public repositories, without buf.",
        "Shell is compiled in too: `.sh`, `.bash`, `.ksh`, `.mksh` and `.bats` files are formatted by a port of shfmt 3.15.0, with your `.editorconfig` or the options in `[fmt.shell]`, without the shfmt binary. Before rasp writes a script, it reads the old and the new text and compares them. When the result would do something else, rasp names the file, leaves it as it is and `rasp fmt --check` ends with exit code 2.",
        "Go is compiled in too: `.go` files are formatted by a port of gofmt from Go 1.27.5 that gives the same bytes as gofmt, so no Go toolchain is needed.",
        "Dart is compiled in as well: `.dart` files are formatted by a port of dart_style, with the output of `dart format` from Dart 3.14. The language version comes from `.dart_tool/package_config.json`, or from the SDK constraint in `pubspec.yaml` before `dart pub get`, so packages below 3.7 keep the older style, and `page_width` and `trailing_commas` come from `analysis_options.yaml`. No Dart SDK is needed. A file with a syntax error is reported with its line and left as it was.",
        "PHP is compiled in as well: `.php` files are formatted by mago 1.66.3, built from mago's own source, the same as `mago fmt`. They are formatted in a second rasp process, so a file that mago cannot finish does not stop the others. Before rasp writes a PHP file, it reads the old and the new text and compares them: names, values, strings, operators, how they nest, and comments. When the result would no longer be valid PHP or would do something else, rasp reports the file, leaves it as it is and ends with exit code 2. The same happens to a file with Windows line endings when mago would change them inside a string, such as a heredoc of several lines.",
        "Ruby is compiled in as well: Ruby files get the corrections of RuboCop's layout cops from a port of RuboCop 1.93.0, with the project's own `.rubocop.yml` or `.standard.yml`, so neither Ruby nor RuboCop is needed. When a Ruby setup needs more than rasp has built in and no RuboCop is installed, the files stay as they are, rasp names what it did not follow and `rasp fmt` ends with exit code 2; [`[ruby]`](/docs/configuration/#ruby) can accept the gap. The same happens when the RuboCop setup can load code of the project, such as `require: ./lib/cops`, a plugin given by its path or a `<%` tag in `.rubocop.yml` that rasp cannot work out itself: `rasp fmt` runs no code of a project, unless a task or a hook of rasp.toml starts it.",
        "Rust is compiled in too: `.rs` files go through a port of rustfmt 1.11.0, the version in Rust 1.100, with your `rustfmt.toml` and the edition from `Cargo.toml`. No Rust toolchain is needed. A `Cargo.toml` that was only reformatted, with the same values, does not format the files again. [Languages](/docs/languages/) lists the few cases where rasp leaves a file alone that rustfmt would damage.",
        "Swift is compiled in too: `.swift` files get the output of swift-format 6.4.4, with your `.swift-format`, and no Swift toolchain is needed.",
        "Java and Kotlin are compiled in as well, so neither needs Java or a download. `.java` files are formatted by a port of google-java-format 2.0.0, and `.kt` and `.kts` files get the output of `ktlint --format` from ktlint 2.0.0, with your `.editorconfig`. [Languages](/docs/languages/) lists where rasp differs on purpose and which settings of a Maven or Gradle build it follows.",
        { h3: "Official tools" },
        'Every formatter above is compiled into rasp, so `rasp fmt` downloads nothing. The one program it may start is the RuboCop you have installed, for Ruby files whose setup needs more than rasp has built in, or for every Ruby file when `RASP_RUBOCOP` names one. When it is not found, rasp names what it did not follow, fails the files and exits `2`. To leave a language alone, name its formatter under `[fmt]`, as in `off = ["rubocop", "ktlint"]`: `buf`, `clang-format`, `dart`, `gofmt`, `google-java-format`, `ktlint`, `mago`, `rubocop`, `rustfmt`, `shfmt`, `sqruff`, `swift-format` or `terraform`. rasp then does not run it and counts the files as left out on purpose. Each file\'s result is kept in rasp\'s [result cache](/docs/commands/cache/), so a repeat run skips the formatter for files that have not changed, until a config file it reads, such as `.editorconfig`, or for RuboCop its version, an environment variable it reads or an installed gem changes. `RASP_NO_CACHE=1` runs every formatter again.',
        'rasp does not format encrypted, signed or recorded files, files listed in a checksum file, or database migrations that a tool compares by checksum, such as `V1__init.sql`, `migrations/001_init.sql` and the `migration.sql` files of Prisma. When one of them is not formatted, rasp names it with the reason and the run exits `1`, with `--check` and without. To format migrations too, set `include = ["migrations"]` under [`[fix]`](/docs/configuration/#fix). See [the files a fix leaves alone](/docs/commands/check/#what-a-fix-leaves-alone).',
        "See [Languages](/docs/languages/) for the config files each tool reads and the environment variables that point rasp at your own binaries.",
      ],
    },
    {
      title: "When to use it",
      blocks: [
        {
          list: [
            "As the one formatter for a repository that mixes languages, instead of Prettier, Biome, ruff, shfmt, gofmt and the rest side by side.",
            "In CI with `--check`, to fail a pull request that is not formatted.",
            "In a pre-commit hook with `--staged`, to format only what you are about to commit.",
            "In an editor with `--stdin-filepath`, to format the buffer you are editing.",
          ],
        },
        "Do not use it to lint. Formatting never reports bugs or style rules beyond layout. Use [rasp lint](/docs/commands/lint/) for that, and [rasp check](/docs/commands/check/) for rasp's own policy rules.",
      ],
    },
    {
      title: "Options",
      blocks: [
        { h3: "Check instead of write" },
        {
          options: [
            {
              flag: "--check",
              text: "Write nothing. List the files that would change and exit `1` if any would.",
            },
            {
              flag: "--diff",
              text: "Write nothing. Print a unified diff of every change and exit `1` if there is one.",
            },
            {
              flag: "--strict",
              text: "Exit `2` when a file that should have been formatted or checked was not. Also `strict = true` under `[fmt]`, or `RASP_STRICT=1`.",
            },
            {
              flag: "-u, --ignore-unknown",
              text: "Do not fail for a named file that rasp has no formatter for, as with Prettier's flag of the same name. It is still counted as skipped. Files that a `rasp hooks` command selects through a placeholder such as `{staged_files}` are treated the same way.",
            },
            {
              flag: "-l, --list-different",
              text: "Write nothing. Print only the paths of files that would change, one per line, for scripts. Python files are listed too, and files that cannot be formatted are reported on stderr.",
            },
          ],
        },
        { h3: "Choosing files" },
        {
          options: [
            {
              flag: "[FILES]...",
              text: "Files or directories to format. `-` reads Python from stdin.",
              default: "the current directory",
            },
            {
              flag: "--staged",
              text: "Only format files staged in git. One that is missing from the disk is named in a warning. Git LFS pointers are left out and named in a warning.",
            },
            {
              flag: "--changed [<REF>]",
              text: "Only format files changed since `REF`, plus untracked files. Write `--changed main` or `--changed=main`.",
              default: "`HEAD` when the flag has no value",
            },
            {
              flag: "--affected [<REF>]",
              text: "Only format the workspace packages changed since `REF` and the packages that depend on them. See [Monorepos](/docs/monorepos/).",
              default: "`HEAD` when the flag has no value",
            },
            {
              flag: "--ignore-path <FILE>",
              text: "Read ignore patterns from this file instead of `.prettierignore`. Repeat it for more files. A file that does not exist is an error.",
            },
          ],
        },
        { h3: "Configuration" },
        {
          options: [
            {
              flag: "--config <FILE>",
              text: 'A file with settings of rasp, under any name that ends in `.toml`, is read instead of every `rasp.toml`. With a Prettier, oxfmt or Biome config file, such as `.prettierrc.json`, `.oxfmtrc.json` or `biome.json`, use it for every web file and skip discovery. Anything else goes to ruff: a `pyproject.toml`, a `ruff.toml`, or a single setting such as `--config "indent-width = 2"`.',
            },
            {
              flag: "--no-config",
              text: "Ignore every config file and use the defaults: Prettier's for web files and ruff's for Python.",
            },
          ],
        },
        { h3: "Part of a file" },
        {
          options: [
            {
              flag: "--stdin-filepath <PATH>",
              text: "Read the file from stdin, format it as if it lived at `PATH`, and print the result. The path picks the language and the config. A path that no formatter handles is an error, unless ruff's `extension` setting maps it to Python. A `-` after it changes nothing, except that a name without an extension, like `SConstruct`, is then read as Python, as `ruff format` does. A file or a flag that chooses files cannot be given beside it. `--stdin-filename` is an alias.",
            },
            {
              flag: "--range <START-END>",
              text: "Only change lines `START` to `END`, such as `10-20`. Both ends are required. Columns, as in `10:1-20:5`, count only for Python. Needs exactly one file or `--stdin-filepath`. Python uses ruff's range formatting. Other languages are formatted whole and only the changed lines that touch the range are kept. When a file with only those lines changed would not format to the same result, such as one item of a list, more lines around them are formatted too, up to the whole file. In YAML and in front matter, lines next to each other that need a change are always formatted together.",
            },
            {
              flag: "--range-start <BYTE>, --range-end <BYTE>",
              text: "The same as `--range`, in byte offsets, as Prettier takes them. Give both, with start before end. Needs exactly one file or `--stdin-filepath`.",
            },
          ],
        },
        { h3: "Logging" },
        {
          options: [
            {
              flag: "--log-level <LEVEL>",
              text: "One of `silent`, `error`, `warn`, `log` or `debug`. `debug` prints which config file each file used.",
              default: "`log`",
            },
            {
              flag: "-q, --quiet",
              text: "Print errors only, on stderr: files that cannot be formatted, including Python files. No per-file lines, ruff report or total.",
            },
            {
              flag: "-s, --silent",
              text: "Print nothing. The exit code still reports the result.",
            },
          ],
        },
        { h3: "Python only" },
        "Every other `ruff format` flag applies to Python files, including `--line-length`, `--target-version`, `--preview`, `--exclude`, `--extend-exclude`, `--exit-non-zero-on-format`, `--no-cache` and `--isolated`. They are listed in the reference at the bottom of this page.",
      ],
    },
    {
      title: "Configuration",
      blocks: [
        "Settings are resolved per file from the nearest config. From lowest to highest precedence:",
        { numbered: [...sources].reverse() },
        "The `[fmt]` table in `rasp.toml` takes Prettier's options in snake case. Top-level keys apply to every language, a language table applies to one, and `[[fmt.overrides]]` applies to the files that match its globs.",
        {
          code: '[fmt]\nprint_width = 100\nsingle_quote = true\n\n[fmt.python]\nprint_width = 88\n\n[fmt.javascript]\nsemi = false\n\n[[fmt.overrides]]\nfiles = ["legacy/**"]\noptions = { tab_width = 4 }\n\n[fmt.shell]\nindent = 4\nswitch_case_indent = true\n\n[fmt.go]\nsimplify = true\n\n[fmt.java]\nstyle = "aosp"',
        },
        {
          defs: [
            [
              "`[fmt]`",
              'Options for every file: `print_width`, `tab_width`, `use_tabs`, `end_of_line`, `single_quote`, `semi`, `trailing_comma` and the rest of the Prettier options in the table below except `plugins`, in snake case. `enabled = false` leaves files as they are, for one language or in an override, and `[fmt.python]` has it too. rasp then names the files and the table that left them out. Python code inside Markdown belongs to `[fmt.markdown]`. `max_size` does the same for files with more bytes. `exclude` lists files that rasp does not format, written like a `.prettierignore`. It covers every language except Python, which `[files] exclude` covers too. `off` lists the formatters of other languages that rasp must not run, such as `off = ["rubocop"]`; a language with a table, such as CSS, is turned off there.',
            ],
            [
              "`style`",
              '`style = "biome"` under `[fmt]` formats JavaScript, TypeScript, JSON, CSS and GraphQL as Biome does, without a `biome.json`. The options are the same ones, in the names above. `expand`, `delimiter_spacing`, `trailing_newline`, `json_comments`, `json_trailing_commas`, `parameter_decorators`, `css_modules`, `css_tailwind` and `css_line_comments` are the options that only Biome has. Biome leaves Markdown, YAML and TOML alone; `[fmt.markdown] enabled = true` formats them in the style of Prettier. HTML files are formatted with `[fmt.html] enabled = true`, and Vue, Svelte and Astro files as a whole with `whole_components = true`. `style = "prettier"` ignores a `biome.json`. With a `style`, the formatter settings of a `biome.json` are not read, and rasp says so.',
            ],
            [
              "`[fmt.javascript]`, `[fmt.json]`, `[fmt.css]`, `[fmt.markdown]`, `[fmt.html]`, `[fmt.yaml]`, `[fmt.toml]`, `[fmt.graphql]`",
              "The same options for one language group. They win over `[fmt]`.",
            ],
            [
              "`[fmt.python]`",
              "`print_width`, `tab_width`, `use_tabs`, `single_quote` and `end_of_line` become ruff's `line-length`, `indent-width`, `indent-style`, `quote-style` and `line-ending`. The same keys at the top of `[fmt]` reach Python too, and `[fmt.python]` wins over them. They are passed as ruff overrides, so they win over `ruff.toml` and `pyproject.toml`.",
            ],
            [
              "`[[fmt.overrides]]`",
              "`files` is a list of globs, `exclude_files` a list of globs to leave out of it, and `options` a table of options for the matching files. Later overrides win.",
            ],
            [
              "`[fmt.shell]`",
              "shfmt flags: `indent` (`-i`), `binary_next_line` (`-bn`), `switch_case_indent` (`-ci`), `space_redirects` (`-sr`), `keep_padding` (`-kp`), `func_next_line` (`-fn`), `simplify` (`-s`), `minify` (`-mn`) and `language_dialect` (`-ln`: `auto`, `bash`, `posix`, `mksh`, `bats` or `zsh`). With none set, rasp reads `.editorconfig` as shfmt does.",
            ],
            ["`[fmt.go]`", "`simplify = true` runs `gofmt -s`."],
            [
              "`[fmt.java]`",
              "`style` is `google` or `aosp`; without it, rasp follows the google-java-format setup in your Maven or Gradle build. `sort_imports`, `remove_unused_imports`, `reflow_long_strings` and `format_javadoc` follow the Spotless setup of the build too and are `true` otherwise; set one to `false` to skip that step.",
            ],
          ],
        },
        "`rasp config migrate` moves the formatter settings of a `biome.json`, a Prettier config that is not code, and `.prettierignore` into this table, and proves that every file is formatted as before. With a `biome.json` and a Prettier config in the same folder, `rasp fmt` follows the Prettier config. The table follows Biome for the files that Biome formats and Prettier for the rest, as a project that runs both tools does, and the output says so. The settings of `.editorconfig` have the same names here as Prettier's, `max_line_length = off` is `print_width = 65535`, but keep the file for your editor.",
        "In a monorepo, a `rasp.toml` inside a package inherits the `[fmt]` settings of the ones above it. See [Configuration](/docs/configuration/).",
        { h3: "Prettier options" },
        {
          table: {
            head: ["Option", "Supported by"],
            rows: prettierOptions.map((row) => [
              `\`${row.option}\``,
              row.support,
            ]),
          },
        },
        "A `parser` in the config, or in one of its `overrides`, picks the formatter as it does in Prettier. A `parser` for the whole config only reaches files of its own language: with `typescript`, YAML, JSON and Markdown files keep their own formatter, where Prettier would write TypeScript into them. Here `lerna.json` is formatted the way `json-stringify` prints it, a `.css` file as SCSS, and a Lightning Web Components template is left alone:",
        {
          code: fmtParser,
        },
        { h3: "Biome formatter options" },
        "In a project with a `biome.json` or `biome.jsonc`, also with a dot in front of the name, rasp formats JavaScript, TypeScript, JSON, CSS and GraphQL with Biome's own formatter crates. A file Biome does not format, such as SCSS, Vue, Markdown or a file the Biome config ignores, takes the nearest Prettier config instead, as a project that runs both tools does. `extends` may name a file or a package in `node_modules`; a warning names one that is not there. Without a Prettier config, rasp formats SCSS and Less with Biome's settings, the first script of a Vue, Svelte or Astro file as Biome does, and HTML when `html.formatter.enabled` is true. It leaves the rest alone. `.editorconfig` counts only with `useEditorconfig: true`, as in Biome.",
        {
          table: {
            head: ["Option", "Handling"],
            rows: biomeOptions.map((row) => [`\`${row.option}\``, row.support]),
          },
        },
        "An option rasp cannot honor is reported as a warning on stderr, and the rest of the config still applies:",
        {
          code: fmtUnsupported,
        },
      ],
    },
    {
      title: "Output and exit codes",
      blocks: [
        "`rasp fmt --check` in a project with two Python files and five web files prints ruff's report for the Python file that needs formatting, then one line per web file with the lines added and removed, then a total for all seven files:",
        {
          code: fmtCheck,
        },
        "Without `--check` the same lines read `formatted README.md  +2 -2` and the files are written. `--diff` prints a unified diff above the summary:",
        {
          code: fmtDiff,
        },
        {
          table: {
            head: ["Exit code", "Meaning"],
            rows: [
              [
                "`0`",
                "Every file rasp could format is formatted, or was formatted. Files left out on purpose are counted as `skipped`. When ruff formatted the Python in a folder that rasp leaves out, the summary says so, as in `coverage (all but its Python files)`.",
              ],
              [
                "`1`",
                "With `--check`, `--diff` or `-l`, at least one file is not formatted. In every mode, at least one file would change and is one [rasp must leave alone](/docs/commands/check/#what-a-fix-leaves-alone). The run names it.",
              ],
              [
                "`2`",
                "A file could not be formatted, for example because it does not parse, SQL that sqruff cannot parse, MDX that MDX cannot read and a Svelte component with code that does not parse included, cannot be read, its formatter is not installed or ran past the limits, a Prettier or Ruff config could not be loaded, a RuboCop config names a gem that is not installed and can change the layout, or a usage error such as `--range` with more than one file. So does a named file that rasp has no formatter for, unless `--ignore-unknown` is set, a named path that is not a regular file, and with `--check` a file whose formatter never settles, one with a Prettier `parser` rasp does not have, a YAML file that only ERB completes, an MDX file that is not safe to format, or text from `--stdin-filepath` that is not UTF-8. With `--strict`, so does any file that should have been formatted or checked and was not. With `--check`, `--diff` or `-l`, so does every other file that should have been checked and was not, such as one past a time or size limit. Prettier exits `2` in most of the same cases.",
              ],
            ],
          },
        },
        "The exit code is the same when a program stops reading the output early, as in `| head` or `2>&1 | head`.",
        "A crash does not stop a run. When a tool inside rasp panics on a file, rasp starts again without that one file for that one tool, formats everything else, names the tool and the file, and exits `2`. A tool that crashes on ten files, or on one more file after twenty crashes in the same run, is stopped for the rest of the run, and the files it did not get to are named too. Set `RASP_CRASH_DETAILS=1` to see where it crashed.",
        "A file that is not UTF-8 text, such as a README saved as UTF-16, is left untouched with one line like `warning: README.md could not be read as UTF-8 text, so it was left unformatted`, and `rasp fmt` still ends with exit code 0 unless the run is strict. `rasp fmt --check` fails with exit code 2, since the file was not checked. Text on stdin that is not UTF-8 or holds a NUL byte is printed as it came, and makes `--check`, `--diff` and `-l` exit with `2`.",
        "`.mdx` files are formatted as Prettier formats them, unless that would change what MDX reads. Then the JSX blocks that cause it stay as written, or the whole file is left untouched with one line like `warning: page.mdx is not safe to format: formatting it would change what MDX reads, so it was left unformatted`. That does not change the exit code when rasp writes files, unless the run is strict, and `--check` fails for it. A file that MDX itself cannot read is left untouched and named too, and every run on it exits `2`.",
        "A GraphQL file that holds only comments, such as a query that is switched off, is left untouched with one line like `warning: seed.gql holds only comments, so it was left unformatted`. `rasp fmt` still exits `0`; `rasp fmt --check` and a strict run exit `2`, because the layout of the comments was not checked. Prettier stops with a syntax error on such a file. In a project that uses Biome it is formatted, as Biome does.",
        'A syntax error in a `<script>`, a `<style>` or the front matter of a `.vue` or `.astro` file fails that file, with the line and column in the file. In plain `.html` rasp formats the rest and leaves a block that does not parse as it is, like Prettier, because pages often hold template code in their scripts. Blocks in a language of their own, such as `lang="stylus"`, `lang="postcss"`, Flow or a custom Vue block, stay as they are too, and so does an expression in a template that does not parse.',
        "Every file ends as formatted, failed or skipped, and rasp counts each. The skipped ones are files that are not UTF-8 text, files other than Rust that hold a NUL byte, files over 10 MiB, lockfiles and minified files, files your Prettier or Biome setup leaves out, files that belong to another formatter of the project (`.swiftformat`, ktfmt or Spotless in the build, `ignore` in `rustfmt.toml`), SQL that sqruff cannot parse in the dialect of the project, MDX that is not safe to format, pages with template code that a new layout could break, files set to a Prettier `parser` that rasp does not have, YAML that only ERB completes, GraphQL files that hold only comments, a file whose formatter never settles, files without the pragma that `requirePragma` asks for, Dockerfiles with the name of a script, such as `Dockerfile.sh`, a language whose formatter is in `off` under `[fmt]`, a named file that is listed in an ignore file, and Swift and Rust files that `.swift-format-ignore` or `ignore` in `rustfmt.toml` leaves out. A Svelte file with code that does not parse is formatted around that code and also counts as skipped. The total ends in `1 file skipped` behind a `⊘` rather than a `✓`, a warning says why unless the file is of a kind rasp never formats, such as a lockfile, and `--output-format json` lists each in `skipped`. Any other file that does not parse has failed: rasp names it, prints where the parser stopped and exits 2. sqruff does not know every statement of every database, so SQL it cannot parse is left as it is with a warning, and `rasp fmt` and `rasp lint` exit 2 for it, as `rasp fmt` does for MDX that MDX cannot read: set `dialect` under `[sql]` in `rasp.toml` or under `[sqruff]` in `.sqruff`, or list the file in `.sqruffignore`.",
        "In CI, make the run strict with `--strict`, `strict = true` under `[fmt]` in `rasp.toml`, or `RASP_STRICT=1`: a file that should have been formatted or checked and was not then makes the run exit 2, also when rasp writes files. `--check`, `--diff` and `-l` always do, except for a file that belongs to another formatter of the project, which only a strict run counts. Files left out on purpose, such as lockfiles, minified, generated and binary files and those your own config or ignore files exclude, are still counted and do not fail it. Under GitHub Actions, rasp adds one warning annotation for each reason a file was skipped.",
        'Minified JavaScript and CSS, source maps and files that end in a `sourceMappingURL` comment are skipped, whatever their name is. rasp names them in a warning, except those with `.min.` in the name, which it skips without one. They do not change the exit code. A file counts as minified when at least four fifths of it are lines of 200 characters or more that are dense code: calls or rules one after the other, with almost no blanks. A long string, such as an image in base64, does not count. To format these files too, set `include = ["minified"]` under [`[fix]`](/docs/configuration/#fix).',
      ],
    },
    {
      title: "Changelog",
      blocks: [
        "What changed after 0.1.6 in when a run fails and in which files it formats:",
        {
          table: {
            head: ["File", "Before", "Now"],
            rows: [
              [
                "`a.json`, named in `SHA256SUMS`",
                "Formatted, which broke the checksum.",
                "Left as it is and named. Every mode exits `1`.",
              ],
              [
                "Text from `--stdin-filepath` that is not UTF-8, with `--check`",
                "A warning, exit code `0`.",
                "Named as not checked, exit code `2`.",
              ],
              [
                "A file whose `parser` rasp does not support, such as `lwc`, with `--check`",
                "A warning, exit code `0`.",
                "Listed as `failed`, exit code `2`.",
              ],
              [
                "`app.js` with minified code",
                "Written out over thousands of lines.",
                "Skipped and named, like `app.min.js`. Exit code `0`.",
              ],
              [
                "`_abc.c` with a block from Argument Clinic, or `a.py` with one from cog, and the hash of that block",
                "Formatted, which made the hash wrong.",
                "Left as it is and named. Every mode exits `1`.",
              ],
              [
                "A database migration that is not formatted, such as `migrations/001_init.sql`",
                "Formatted, which broke its checksum.",
                "Left as it is and named. Every mode exits `1`.",
              ],
              [
                "A Python file that ruff would turn into code that does not parse",
                "Written, which broke the file.",
                "Left as it is and named. Every mode exits `2`.",
              ],
            ],
          },
        },
      ],
    },
    {
      title: "CI and git hooks",
      blocks: [
        "In CI, run `rasp fmt --check`. The built-in `fmt` step of [rasp run](/docs/commands/run/) does exactly that, and it is part of the default `ci` pipeline.",
        { code: "rasp fmt --check" },
        "In a pre-commit hook, format the staged files and let rasp stage the result again. With [rasp hooks](/docs/hooks/), fixed files are re-staged for you:",
        {
          code: '[[hooks.pre-commit.commands]]\nname = "fmt"\nrun = "rasp fmt {staged_files}"',
        },
      ],
    },
    {
      title: "Recipes",
      blocks: [
        {
          recipes: [
            {
              command: "rasp fmt",
              text: "Format everything in the current folder in place.",
            },
            {
              command: "rasp fmt --check",
              text: "Fail when any file is not formatted, without writing anything.",
            },
            {
              command: "rasp fmt --diff src",
              text: "Show what would change under `src`.",
            },
            {
              command: "rasp fmt -l",
              text: "Print only the paths of unformatted files.",
            },
            {
              command: "rasp fmt --changed main",
              text: "Format only the files changed since `main`, plus untracked files.",
            },
            {
              command: "rasp fmt --range 2-2 src/app.ts",
              text: "Format only line 2 of one file.",
            },
            {
              command: "cat src/app.ts | rasp fmt --stdin-filepath src/app.ts",
              text: "Format a buffer from stdin with the config that applies to `src/app.ts`.",
            },
            {
              command: "rasp fmt --check --log-level debug",
              text: "See which config file each file was formatted with.",
            },
            {
              command: "rasp fmt --config .prettierrc.json",
              text: "Use one Prettier config for every web file, ignoring the others.",
            },
            {
              command: 'rasp fmt --config "indent-width = 2" scripts',
              text: "Pass a one-off ruff setting for the Python files under `scripts`.",
            },
          ],
        },
      ],
    },
    {
      title: "What it replaces",
      blocks: [
        "`rasp fmt` replaces Prettier, Biome's formatter, ruff format and Black, shfmt, gofmt, terraform fmt, clang-format, google-java-format, buf format, mago, ktlint's formatter, rustfmt, swift-format, dart format and sqruff fix, all behind one command.",
        "Python and PHP match the official tools exactly, because they are the originals: ruff 0.17.7 and mago 1.66.3 are compiled in. Go, Dart, shell, Java, Kotlin and Ruby files are formatted by ports of gofmt, dart_style, shfmt 3.15.0, google-java-format 2.0.0, ktlint 2.0.0 and RuboCop, all compiled in. The Terraform and Protocol Buffers formatters are rasp's own and are compared with the official binaries. CI checks each of them against the real tool on Linux, macOS and Windows.",
        "C, C++, CUDA and Objective-C++ go through a Rust port of clang-format 23.1.8 compiled into rasp. It reads `.clang-format`, `_clang-format` and `.clang-format-ignore` and supports every predefined style and option. Its output is compared byte for byte with clang-format on files of well-known projects, listed in the [parity report](https://github.com/pulkitxm/rasp/blob/main/crates/rasp-cfamily/PARITY.md).",
        "Rust is a port of rustfmt 1.11.0. CI formats more than 2,400 files from published crates with rasp and with the official rustfmt under several `rustfmt.toml` files. With stable options every file has to be byte for byte the same, except where rustfmt changes the text of a string, a line break in a doc comment or the case of a hexadecimal number in a macro that sees it, such as `quote!`, or deletes an empty comment in a chain of calls. With nightly options, a few more files differ, because rasp keeps a comment, a blank `///` line or an attribute that rustfmt loses, keeps a comment behind its import, or formats code that rustfmt gives up on.",
        `The web engines are compiled reimplementations, so parity is measured. ${"`scripts/fmt-parity.mjs`"} formats ${parity.corpus} and counts a file as matching when rasp's output is byte for byte what Prettier ${parity.prettier} prints with default options.`,
        {
          table: {
            head: ["Language", "Files", "Matched", "Same as Prettier"],
            rows: percentRows(parity.againstPrettier),
          },
        },
        ...(biomeParity
          ? [
              `The same corpus against Biome ${parity.biome} with a default ${"`biome.json`"}:`,
              {
                table: {
                  head: ["Language", "Files", "Matched", "Same as Biome"],
                  rows: percentRows(biomeParity),
                },
              },
            ]
          : []),
      ],
    },
    {
      title: "Compared on projects rasp has not seen",
      blocks: [
        `${"`eval/battle.py`"} takes ${battle.projects} public projects that none of the other tests of rasp use: the most starred ones of each language, and ${battle.chosen} chosen because they are old, huge, generated, not in English or hold many languages. It formats up to 60 files of each language in each project with rasp and with the formatter the language expects. Files in folders such as ${"`vendor`"}, ${"`dist`"} and ${"`build`"}, minified files and lock files are not in the test. Both formatters get the settings of the project, apart from a Prettier config that is a script and ${"`.rubocop.yml`"}: projects with one of these are formatted with the defaults. The files of the projects that have a ${"`biome.json`"} are compared with Biome too. Each formatter runs twice. A parser that belongs to neither reads the code before and after. The numbers below are from ${battle.date}, rasp ${battle.rasp}.`,
        { h3: `The files as they are: ${battle.files}` },
        `Stopped is a crash or a hang. Left alone counts files that rasp leaves out on purpose and names, such as minified files and files of another formatter. Refused is a file that is valid and that the formatter could not or would not format. Meaning is code that reads differently afterwards, white space is a space in a page that comes or goes, and lost text is a comment or a word that is gone. Some of these are changes that both formatters make on purpose, such as a second import of the same module that goes away: in ${battle.alike} of the ${battle.content} files that rasp has in these three columns of the two tables, the other formatter prints exactly the same text. Second run counts files that change again when they are formatted once more.`,
        { table: plainFaults },
        { h3: `The same files with changes: ${battle.changed}` },
        "Here the files have other widths, tabs, Windows line ends, no newline at the end, wide letters, broken indentation or comments at random places, or are cut off in the middle. A formatter that refuses such a file keeps it whole.",
        { table: changedFaults },
        { h3: `Large files: ${battle.large}` },
        "Files between 400 kB and 3 MB, up to 24 of each language and 3 of each project.",
        { table: largeFaults },
        { table: largeCosts },
        { h3: "Three more formatters on the same files" },
        `Black, SwiftFormat and oxfmt have another style or other defaults than the formatter that rasp follows, so only their faults are counted here, not the files that they print differently. SwiftFormat also rewrites code on purpose: it takes away ${"`self.`"}, the names of arguments that are not used and a ${"`throws`"} that nothing needs. Most of what stands under Meaning in its row is that.`,
        { table: peerFaults },
        { table: peerCosts },
        { h3: "Same output, time and memory" },
        "Same output counts every file on which both formatters end with the same text, also when neither changes it. The next column leaves out the files that both leave as they are, because they are in that style already or cannot be read. The time is the processor time of the first run over all files of a language, and the memory is the most that one process used. SQL files name no dialect: rasp finds one for each file, and sqruff reads them all as `ansi`.",
        { table: costs },
        { h3: "Why files differ" },
        "Each file that the two formatters print differently counts once, under the first cause that fits. The differences on purpose are explained in [DIVERGENCES.md](https://github.com/pulkitxm/rasp/blob/main/DIVERGENCES.md).",
        { table: causes },
      ],
    },
    {
      title: "Limits and troubleshooting",
      blocks: [
        {
          list: [
            "A second `rasp fmt` changes nothing. When a file changes, rasp formats the result again until the text settles and writes the settled text, so `rasp fmt --check` passes right after `rasp fmt`. A file that is already formatted takes one pass. Python files and notebooks always take one pass, written by Ruff's own formatter. This matters where the reference formatter changes its own output when run again: rasp then gives what repeated runs of that formatter end at, not what its first run gives. Known cases: Prettier 3.10.3 puts some member chains and parameter lists it broke one item per line back together on its second pass, google-java-format 2.0.0 re-indents the continuation of a long string it split, and clang-format 23.1.8 moves comments inside multi-line macros.",
            "When a formatter alternates between several texts, rasp always writes the same one, the shortest. A file that still changes after 16 passes, or 128 for the C family, or whose formatted text its own formatter rejects, is left as it was and reported.",
            "A formatter that runs past [`[limits]`](/docs/configuration/#limits), 120 seconds of processor time or 4096 MiB per file by default, is stopped. Its file is left as it was and reported as `failed`, the other files are formatted, and the run exits `2`, with `--check` too. Every other file that should have been checked and was not makes `rasp fmt --check` fail with exit code 2 and is named: a formatter that never settles, a parser rasp does not have, a page with template code that rasp leaves as written, a Svelte component with code that does not parse, or a file that is not UTF-8 text, is over 10 MiB or cannot be read. Leave a file out with `[files] exclude` if it should not be checked. Vendored folders (`vendor`, `Vendor`, `external`, and every spelling of `third_party` and `3rdparty`) are not formatted unless you name them, `[files] vendored = true` is set or they are a Java or Kotlin package.",
            "C family files are formatted until the layout settles, so a second run changes nothing, also where clang-format needs several runs: about 1 file in 140 of the projects in the parity report. rasp runs up to 128 passes on them. A comment after the closing brace of a namespace is only corrected when it names a namespace, where clang-format also replaces a `TODO` or a link. Braces around the call of a macro and the text that a macro of the file quotes stay as they are. Before a file is written, rasp compares its code before and after. In the rare case that clang-format's layout would change the code, such as `a <<< b` becoming `a < < < b` or a `__LINE__` moving to another line, the file is reported with `formatting would change the code, the file is left as it is` and the run exits `2`.",
            "A file whose brackets, blocks or tags are nested more than 1,000 levels deep stays as written and is reported as failed. So does a JavaScript or TypeScript file whose syntax tree is more than 10,000 levels deep.",
            "Under a memory limit (`ulimit -v`, `ulimit -d` or strict overcommit on Linux), rasp starts fewer threads. When not even one 64 MiB stack fits, it uses a smaller stack and lowers the nesting limits to match. A file past a lowered limit is named as nested too deep `under this memory limit`, rasp exits 2, and no result of that run is cached. Shell scripts nested more than 48 levels deep are read on a stack of 1 GiB, or of 64 MiB at most under any memory limit, where 625 levels fit instead of 10,000. A script past that limit is named too, but does not keep the results of other files out of the cache. A file that nests in a way the limit does not count, such as a very long chain of conditional expressions, can still stop rasp there with a stack overflow and a non-zero exit code.",
            "rasp compares the result of some formatters with your file. When a comment would disappear from a shell, Swift, Dart, Rust, PHP or Ruby file, or a page without an opening tag of PHP would turn into code, the file stays as it was, rasp names it and `rasp fmt` fails.",
            "Handlebars templates (`.hbs`, `.handlebars`) are read with the grammar of Glimmer, as Prettier does. A template that this grammar cannot read, such as one with partials (`{{> nav}}`), decorators, raw blocks or a tag that opens in one block and closes in another, stays as written and is reported as failed. rasp reads each result again and compares the two templates. Where the layout of Prettier would change one, such as the text of a `<textarea>` or the code of a script with mustaches, the file stays as it was, is reported as failed and the run exits `2`.",
            "Django and Jinja tags and the expressions of TYPO3 Fluid templates in HTML files are written back exactly as they were, where Prettier splits or joins them. A page whose tags cannot be kept stays as written.",
            "`insertPragma` and `plugins` from a Prettier config are not supported. rasp prints a warning and ignores them. A `parser` that rasp has no formatter for (`lwc`, or `svelte` on a file that is not `.svelte`) leaves the file as written, with a warning, and `--check` exits `2` for it.",
            "An HTML page with `<% %>` tags of ERB, EJS or lodash, such as the `public/index.html` of Vue CLI, is formatted around them when each tag is on one line; the text inside the tags stays as written. When the new layout could change what such a page does, the page stays as written, and so does one with a tag over several lines, with the `% if` lines of Mako, or with FreeMarker or Velocity directives. The same goes for a page of October CMS or Winter CMS, whose settings above the `==` line are no HTML. A warning names the page. `--check` and a strict run fail on it as not checked; list it in `.prettierignore` to skip it.",
            'Prettier configs written in JavaScript are read without running them when they are built from object and array literals, local constants, `require()` and `import` of other config files or of a shared config package in `node_modules`, spreads, destructuring (`const { plugins, ...config } = require("../.prettierrc.js")`), `export default` of a constant, `export { default } from`, member access, `??` and `||`, `String.raw`, and TypeScript `satisfies` and `as`. Plugins given as objects are noted and ignored, like plugin names.',
            'In Markdown, MkDocs admonitions, collapsible blocks and content tabs (`!!! note`, `??? tip`, `=== "Tab"`) keep their indented text as written. Pages under the `docs_dir` of a `mkdocs.yml` or `zensical.toml` indent the content of list items by four spaces, which is what MkDocs and Zensical need to nest it, and so does any page with such a block inside a list item.',
            "Markdown code between the Liquid tags `{% highlight %}` and `{% endhighlight %}`, or between `{{< highlight >}}` and `{{< /highlight >}}` in Hugo, stays as written.",
            "The text between other Hugo tags such as `{{< tabs >}}` and `{{< /tabs >}}`, and the body of a MyST directive that is not Markdown, such as `:::{code-block}`, stay as written too, and so do the options of every MyST directive.",
            "A config that computes its options, such as one that calls a function, is code of the project, so `rasp fmt` on its own names it and exits 2. In a task or a hook of rasp.toml, and in `rasp ci`, it is evaluated with `node` the way Prettier loads it, once per config file per run. Without `node` on `PATH`, rasp reports that config once, with a hint, and exits 2.",
            "rasp points ruff's own cache at the `ruff` folder of its cache directory, so nothing is written to `.ruff_cache` in the project. `rasp cache stats` shows its size and `rasp cache clean` removes it.",
            "The first run that meets a managed language downloads its formatter, so it is slower. Downloads are retried, and files whose tool cannot be downloaded fail with exit `2` while the rest are formatted; [Downloads and offline use](/docs/languages/#how-tools-are-installed) explains both, and `RASP_OFFLINE=1`. Set `RASP_TOOLS_DIR` to cache tools somewhere you can save between CI runs.",
            'A Markdown code block with a line that includes a file, such as `--8<-- "app.py"` in MkDocs, stays as written.',
            "Code in a Markdown or MDX code block that rasp does not format itself keeps the spaces at the end of its lines.",
            "Flow files, JavaScript with an `@flow` or `@noflow` pragma in its leading comments, are refused with `Flow is not supported` and left unchanged, because rasp has no Flow parser. The run exits `2`, like any file that cannot be formatted.",
            "A YAML file that only ERB completes, such as a Rails `config/database.yml` with `<% if %>` lines, stays as written when it parses without its tags. So does a YAML file where formatting would change the Ruby inside a tag or move a line that holds only ERB tags or a tag that writes line breaks of its own, and one with `<% %>` control lines that formatting would change. The quotes around a `<%= %>` value stay as written. rasp names each such file, and `--check` fails on it as not checked; list it in `.prettierignore` to skip it.",
            "A file that does not parse is reported as an error and left unchanged. The other files are still formatted. In a Svelte component, a script, a style or an expression that does not parse stays as written while the rest of the component is formatted, and a warning names the file. Every run on it exits `2`, where Prettier fails only on an expression in the markup; a style in PostCSS that is not plain CSS fails only `--check` and a strict run; list the file in `.prettierignore` to skip it. TypeScript that breaks only a rule the type checker enforces, such as a method body inside `declare class` or `export =` inside a namespace, is formatted, as Prettier does; a body on a `declare function` or an initializer on `declare let` is still refused, also as Prettier does. One case goes the other way: rasp formats `declare async function f(): Promise<void>;`, which Prettier refuses.",
          ],
        },
      ],
    },
  ],
  related: [
    { href: "/docs/commands/lint/", label: "rasp lint" },
    { href: "/docs/languages/", label: "Languages" },
    { href: "/docs/configuration/", label: "Configuration" },
    { href: "/docs/hooks/", label: "Git hooks" },
    { href: "/docs/ci/", label: "CI" },
  ],
};

export default guide;
