import type { CommandGuide } from "../commands";
import { biomeOptions, parity, prettierOptions } from "../fmt";
import { battle, causes, changedFaults, costs, plainFaults } from "../battle";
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

const on = "`true`, `false`";
const off = "`false`, `true`";
const unset = "not set, `true`, `false`";

const values: Record<string, string> = {
  printWidth: "`80`, any number",
  tabWidth: "`2`, any number",
  useTabs: off,
  endOfLine: '`"lf"`, `"crlf"`, `"cr"`, `"auto"`',
  semi: on,
  singleQuote: off,
  jsxSingleQuote: off,
  quoteProps: '`"as-needed"`, `"consistent"`, `"preserve"`',
  trailingComma: '`"all"`, `"es5"`, `"none"`',
  bracketSpacing: on,
  objectWrap: '`"preserve"`, `"collapse"`',
  bracketSameLine: off,
  arrowParens: '`"always"`, `"avoid"`',
  proseWrap: '`"preserve"`, `"always"`, `"never"`',
  htmlWhitespaceSensitivity: '`"css"`, `"strict"`, `"ignore"`',
  astroCompressHTML: 'by the project, `"jsx"`, `"html"`, `"none"`',
  astroAllowShorthand: unset,
  astroSkipFrontmatter: off,
  vueIndentScriptAndStyle: off,
  svelteIndentScriptAndStyle: on,
  svelteSortOrder: '`"options-scripts-markup-styles"`, another order, `"none"`',
  svelteAllowShorthand: on,
  embeddedLanguageFormatting: '`"auto"`, `"off"`',
  singleAttributePerLine: off,
  experimentalOperatorPosition: '`"end"`, `"start"`',
  experimentalTernaries: off,
  requirePragma: off,
  parser: 'by the name of the file, such as `"scss"`',
};

const key = (option: string) =>
  option
    .replace("HTML", "Html")
    .replace(/[A-Z]/g, (letter) => `_${letter.toLowerCase()}`);

const guide: CommandGuide = {
  group: "Check and fix",
  lead: "`rasp fmt` formats the files of your project in place, in every language it knows, with one command. The formatters are part of rasp, so there is nothing else to install. It covers web languages, Python, Rust, Swift, Dart, Go, Ruby, PHP, Terraform, shell, SQL, C, C++, Java and Kotlin. The style is set in the `[fmt]` table of `rasp.toml`.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "Run `rasp fmt` in your project. rasp walks the folder you are in, or the paths you name, picks a formatter for each file and rewrites the files that are not formatted. It works without any settings: web files then look as Prettier formats them, and Python files as ruff does. `rasp fmt --check` writes nothing and fails when a file needs formatting.",
        "The formatter depends on the name of the file. A script without an extension, such as `hooks/pre-commit`, is formatted by its first line: shell, Python, Ruby, PHP, and JavaScript for `node` and `deno`. Files that no formatter handles are left alone.",
        { h3: "Languages and their settings" },
        {
          table: {
            head: ["Files", "Output of", "Settings"],
            rows: [
              [
                "JavaScript, TypeScript, JSX, TSX",
                "Prettier",
                "`[fmt.javascript]`",
              ],
              ["CSS, SCSS, Less", "Prettier", "`[fmt.css]`"],
              ["JSON, JSONC, JSON5", "Prettier", "`[fmt.json]`"],
              ["Markdown, MDX", "Prettier", "`[fmt.markdown]`"],
              ["YAML", "Prettier", "`[fmt.yaml]`"],
              ["TOML", "rasp's own, in the style of Prettier", "`[fmt.toml]`"],
              ["GraphQL", "Prettier", "`[fmt.graphql]`"],
              [
                "HTML, Vue, Astro, Svelte, Handlebars",
                "Prettier and its plugins for Astro and Svelte",
                "`[fmt.html]`",
              ],
              [
                "Python, notebooks",
                "ruff 0.17.7",
                "`[fmt.python]`, and `[lint.python]` for what only ruff has",
              ],
              ["Shell", "shfmt 3.15.0", "`[fmt.shell]`"],
              ["Go", "gofmt from Go 1.27.5", "`[fmt.go]`"],
              ["Java", "google-java-format 2.0.0", "`[fmt.java]`"],
              ["Swift", "swift-format 6.4.4", "`[fmt.swift]`"],
              [
                "SQL",
                "the layout and keyword rules of sqruff 0.44.0",
                "`dialect` in `[sql]`. The rules have no table yet: `.sqruff`",
              ],
              [
                "C, C++, CUDA, Objective-C++",
                "clang-format 23.1.8",
                "No table yet: `.clang-format`",
              ],
              ["Rust", "rustfmt 1.11.0", "No table yet: `rustfmt.toml`"],
              ["Kotlin", "ktlint 2.0.0", "No table yet: `.editorconfig`"],
              [
                "Dart",
                "`dart format` from Dart 3.14",
                "No table yet: `analysis_options.yaml`",
              ],
              ["PHP", "mago 1.66.3", "No table yet: `mago.toml`"],
              [
                "Ruby",
                "the layout cops of RuboCop 1.93.0",
                "No table yet: `.rubocop.yml` or `.standard.yml`",
              ],
              ["Terraform", "`terraform fmt` 1.17.3", "Has no settings"],
              ["Protocol Buffers", "`buf format` 1.76.0", "Has no settings"],
            ],
          },
        },
        "None of these tools has to be installed, and `rasp fmt` downloads nothing. The one program it may start is an installed RuboCop, for a Ruby setup that needs more than rasp has built in. [Languages](/docs/languages/) has the details of each language.",
        { h3: "Files that are left alone" },
        {
          list: [
            "What `.gitignore`, `.raspignore`, `[files] exclude` or `exclude` under `[fmt]` leaves out. The last one does not cover Python.",
            "Vendored folders, such as `vendor` and `third_party`, unless you name them or set `[files] vendored = true`.",
            "Lockfiles, minified files, source maps, files over 10 MiB and files that are not text.",
            'Encrypted and signed files, recorded test data, files listed in a checksum file, and database migrations that a tool compares by checksum, such as `V1__init.sql`. When one of these is not formatted, rasp names it and the run exits `1`. To format migrations too, set `include = ["migrations"]` under [`[fix]`](/docs/configuration/#fix). [What a fix leaves alone](/docs/commands/check/#what-a-fix-leaves-alone) has the whole list.',
          ],
        },
        { h3: "What rasp checks before it writes" },
        "For languages where a new layout can change what the code does, rasp reads the old and the new text and compares them. When the result would mean something else, or a comment would be lost, rasp leaves the file as it was, names it and exits `2`. It does this for C and C++, Dart, Handlebars, PHP, Python, Ruby, Rust, shell, SQL and Swift.",
        "The result for each file is kept in the [result cache](/docs/commands/cache/), so a repeat run skips files that have not changed since. `RASP_NO_CACHE=1` formats every file again.",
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
        "Formatting changes only the layout. It reports no bugs: use [rasp lint](/docs/commands/lint/) for that, and [rasp check](/docs/commands/check/) for rasp's own rules.",
      ],
    },
    {
      title: "Configuration",
      blocks: [
        "All settings are in the `[fmt]` table of `rasp.toml`, and each of them is optional. Keys at the top of `[fmt]` count for the web languages and Python. A table such as `[fmt.python]` counts for one language and wins over the top. Shell, Go, Java and Swift read only their own table. `[[fmt.overrides]]` counts for the files that match its globs and wins over both.",
        {
          title: "rasp.toml",
          code: '[fmt]\nprint_width = 100\nsingle_quote = true\n\n[fmt.python]\nprint_width = 88\n\n[fmt.javascript]\nsemi = false\n\n[[fmt.overrides]]\nfiles = ["legacy/**"]\noptions = { tab_width = 4 }\n\n[fmt.shell]\nindent = 4\nswitch_case_indent = true\n\n[fmt.go]\nsimplify = true\n\n[fmt.java]\nstyle = "aosp"',
        },
        "In a monorepo, a `rasp.toml` inside a package inherits the `[fmt]` settings of the ones above it. [Nested configs](/docs/maintaining-config/#package-configs) explains how they merge.",
        { h3: "Style" },
        "These keys go at the top of `[fmt]`, in a language table such as `[fmt.css]`, or in the `options` of an override. They are the options of Prettier in snake case. The first value is the default. Python has the defaults of ruff: 88 columns and four spaces.",
        {
          table: {
            head: ["Key", "Values", "Works on"],
            rows: prettierOptions
              .filter((row) => row.option in values)
              .map((row) => [
                `\`${key(row.option)}\``,
                values[row.option],
                row.support.replace(
                  /^all engines(?! except)/,
                  "the web languages and Python",
                ),
              ]),
          },
        },
        "`insert_pragma` is accepted and ignored with a warning. Plugins of Prettier have no key, because rasp cannot run them.",
        "`parser` formats a file as another kind of file. Here `lerna.json` is written the way `json-stringify` does it, and the style sheets are read as SCSS. rasp has no formatter for `lwc`, so those templates stay as they are:",
        {
          title: "rasp.toml",
          code: '[[fmt.overrides]]\nfiles = ["lerna.json"]\noptions = { parser = "json-stringify" }\n\n[[fmt.overrides]]\nfiles = ["*.css"]\noptions = { parser = "scss" }\n\n[[fmt.overrides]]\nfiles = ["lwc/*.html"]\noptions = { parser = "lwc" }',
        },
        {
          code: fmtParser,
        },
        { h3: "Tables for one language" },
        {
          defs: [
            [
              "`[fmt.javascript]`, `[fmt.json]`, `[fmt.css]`, `[fmt.markdown]`, `[fmt.html]`, `[fmt.yaml]`, `[fmt.toml]`, `[fmt.graphql]`",
              "The style keys above, for one group of files.",
            ],
            [
              "`[fmt.python]`",
              "`print_width`, `tab_width`, `use_tabs`, `single_quote` and `end_of_line`. They become ruff's `line-length`, `indent-width`, `indent-style`, `quote-style` and `line-ending`, and win over a `ruff.toml` or `pyproject.toml`. Other settings of ruff's formatter go in [`[lint.python]`](/docs/languages/) as in a `ruff.toml`, for example `format = { docstring-code-format = true }`.",
            ],
            [
              "`[fmt.shell]`",
              "The options of shfmt: `indent` (`-i`), `binary_next_line` (`-bn`), `switch_case_indent` (`-ci`), `space_redirects` (`-sr`), `keep_padding` (`-kp`), `func_next_line` (`-fn`), `simplify` (`-s`), `minify` (`-mn`) and `language_dialect` (`-ln`: `auto`, `bash`, `posix`, `mksh`, `bats` or `zsh`). With none set, rasp reads `.editorconfig` as shfmt does.",
            ],
            ["`[fmt.go]`", "`simplify = true` formats as `gofmt -s` does."],
            [
              "`[fmt.java]`",
              "`style` is `google` or `aosp`. `sort_imports`, `remove_unused_imports`, `reflow_long_strings` and `format_javadoc` are on, and `false` skips that step. Without a key, rasp follows the google-java-format or Spotless setup of your Maven or Gradle build.",
            ],
            [
              "`[fmt.swift]`",
              "The settings of `.swift-format` in snake case, such as `print_width`, `tab_width`, `maximum_blank_lines` and `respects_existing_line_breaks`, and `rules`, which turns its rules on or off.",
            ],
          ],
        },
        { h3: "Leave files out" },
        {
          defs: [
            [
              "`exclude`",
              "Files that `rasp fmt` does not format, written like a `.gitignore`. It covers every language except Python. `[files] exclude` covers Python too, and every other command.",
            ],
            [
              "`enabled`",
              "`false` leaves files as they are. It goes in a table with the style keys, such as `[fmt.css]` or `[fmt.python]`, or in the `options` of an override. rasp names the files and the table that left them out. Python code inside Markdown belongs to `[fmt.markdown]`.",
            ],
            [
              "`off`",
              'The formatters that rasp must not run, for languages without a table, such as `off = ["rubocop", "ktlint"]`. The names are `buf`, `clang-format`, `dart`, `gofmt`, `google-java-format`, `ktlint`, `mago`, `rubocop`, `rustfmt`, `shfmt`, `sqruff`, `swift-format` and `terraform`.',
            ],
            [
              "`max_size`",
              "Leaves out files and piped text with more bytes than this.",
            ],
          ],
        },
        { h3: "The style of Biome" },
        '`style = "biome"` under `[fmt]` formats JavaScript, TypeScript, JSON, CSS and GraphQL as Biome does. The keys are the same, and these come from Biome alone: `expand`, `delimiter_spacing`, `trailing_newline`, `json_comments`, `json_trailing_commas`, `parameter_decorators`, `css_modules`, `css_tailwind` and `css_line_comments`.',
        {
          title: "rasp.toml",
          code: '[fmt]\nstyle = "biome"\nuse_tabs = false\n\n[fmt.markdown]\nenabled = true',
        },
        "As in Biome, Markdown, YAML, TOML and HTML files are left alone. `enabled = true` in the table of a language formats them in the style of Prettier, as above for Markdown. Of a Vue, Svelte or Astro file, rasp formats the script alone. With `whole_components = true` beside `[fmt.html] enabled = true` it formats the whole file, except the script of a Vue file. Without `[fmt.html]`, `whole_components = true` leaves these files as they are.",
        { h3: "Configs of other tools" },
        "`rasp config migrate` moves a Prettier config, a `.prettierignore`, the formatter settings of a `biome.json` and a `.swift-format` into `[fmt]`, and proves that every file is formatted as before. See [rasp config](/docs/commands/config/).",
        "Until you do that, rasp reads these files too, so the style of your project does not change when you switch. A key in `[fmt]` wins over the same setting in any of them.",
        {
          table: {
            head: ["File", "What rasp does with it"],
            rows: [
              [
                "`.prettierrc` in every format, `prettier.config.*`, `prettier` in `package.json`",
                "The nearest one counts, with its `overrides`. A config in JavaScript or TypeScript is read without running it. One that computes its options is [code of the project](#limits-and-troubleshooting).",
              ],
              [
                "`.oxfmtrc.json`, `.oxfmtrc.jsonc`, `oxfmt.config.ts`",
                "Wins over a Prettier config in the same folder.",
              ],
              [
                "`biome.json`, `biome.jsonc`",
                "JavaScript, TypeScript, JSON, CSS and GraphQL are then formatted as Biome does. Files that Biome does not format follow the nearest Prettier config. Without one, SCSS and Less get Biome's settings, and Markdown, YAML and TOML are left alone. A Prettier config in the same folder wins. With `style` in `[fmt]`, rasp does not read the formatter settings of this file and says so.",
              ],
              [
                "`.editorconfig`",
                "`indent_style`, `indent_size`, `tab_width`, `max_line_length`, `end_of_line` and `quote_type`, below all of the above. In a project with a `biome.json` it counts only with `useEditorconfig`.",
              ],
              [
                "`.prettierignore`",
                "Left out, as with `exclude` under `[fmt]`. Both count when both are there.",
              ],
              [
                "`ruff.toml`, `[tool.ruff]` in `pyproject.toml`",
                "The settings for Python. They go on counting next to `[fmt.python]` and `[lint.python]`.",
              ],
            ],
          },
        },
        "What rasp does with the formatter settings of a `biome.json`:",
        {
          table: {
            head: ["Setting", "Handling"],
            rows: biomeOptions.map((row) => [`\`${row.option}\``, row.support]),
          },
        },
        "A setting that rasp cannot follow is named in a warning, and the rest still applies:",
        {
          code: fmtUnsupported,
        },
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
              text: "Read patterns of files to leave out from this file, instead of from `.prettierignore`. Repeat it for more files. It does not cover Python. A file that does not exist is an error.",
            },
          ],
        },
        { h3: "Configuration" },
        {
          options: [
            {
              flag: "--config <FILE>",
              text: 'Read this file, in the format of `rasp.toml` and with a name that ends in `.toml`, instead of every `rasp.toml`. It also takes a Prettier, oxfmt or Biome config, which then counts for every web file. Anything else goes to ruff: a `ruff.toml`, a `pyproject.toml`, or a single setting such as `--config "indent-width = 2"`.',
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
        "Every other `ruff format` flag applies to Python files, including `--line-length`, `--target-version`, `--preview`, `--exclude`, `--extend-exclude`, `--exit-non-zero-on-format`, `--no-cache` and `--isolated`. The [reference](#reference) lists them.",
      ],
    },
    {
      title: "Output and exit codes",
      blocks: [
        "`rasp fmt --check` in a project with two Python files and five web files prints the report of ruff for the Python file that needs formatting, then one line for each other file with the lines added and removed, then a total for all seven files:",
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
                "Every file is formatted now. Files that were left out on purpose are counted as `skipped`.",
              ],
              [
                "`1`",
                "With `--check`, `--diff` or `-l`, at least one file is not formatted. In every mode, a file would change that [rasp must leave alone](/docs/commands/check/#what-a-fix-leaves-alone), such as a database migration. rasp names it.",
              ],
              [
                "`2`",
                "A file could not be formatted, for example because it does not parse or cannot be read, a config could not be loaded, or the command line is wrong. With `--check`, `--diff`, `-l` or `--strict`, also a file that should have been checked and was not.",
              ],
            ],
          },
        },
        "One file that fails does not stop the run: the others are still formatted. The exit code is the same when a program stops reading the output early, as in `| head`.",
        { h3: "Files that could not be checked" },
        "rasp leaves some files as they are and only warns, because a new layout could break them. Writing them then still ends with `0`. `--check`, `--diff`, `-l` and a strict run exit `2` for them, since nobody knows whether they are formatted:",
        {
          list: [
            "a file that is not UTF-8 text, is larger than 10 MiB or passes a limit under [`[limits]`](/docs/configuration/#limits)",
            "an `.mdx` file whose meaning would change, or that holds something MDX reads in another way afterwards",
            "a GraphQL file that holds only comments",
            "a page with template code, such as ERB or FreeMarker, that a new layout could break, and a YAML file that only ERB completes",
            "a file with a `parser` that rasp does not have",
            "a file whose formatter never settles on one text",
          ],
        },
        "Make every run strict in CI with `--strict`, `strict = true` under `[fmt]` or `RASP_STRICT=1`. Files that you leave out on purpose never fail a run.",
        { h3: "Reports for other programs" },
        "`--output-format` takes the formats of ruff. `json`, `json-lines`, `github`, `gitlab`, `junit`, `rdjson` and `sarif` cover all files and need `--check` or `--diff`. Without one of these, rasp formats the files and prints its usual report. In `json`, `diagnostics` lists the files that are not formatted, as `unformatted` or `failed-to-format`, and `skipped` lists each file that was left out with its `path` and `reason`, and `byDesign: true` when that was on purpose.",
      ],
    },
    {
      title: "CI and git hooks",
      blocks: [
        "In CI, run `rasp fmt --check`. The built-in `fmt` step of [rasp run](/docs/commands/run/) does exactly that, and it is part of the default `ci` pipeline.",
        { code: "rasp fmt --check" },
        "In a pre-commit hook, format the staged files. [rasp hooks](/docs/hooks/) stages the result again for you:",
        {
          title: "rasp.toml",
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
        "`rasp fmt` replaces Prettier, Biome's formatter, `ruff format`, Black, shfmt, gofmt, `terraform fmt`, clang-format, google-java-format, `buf format`, mago, ktlint's formatter, rustfmt, swift-format, `dart format` and `sqruff fix`, all behind one command.",
        "How close the output is to theirs:",
        {
          list: [
            "Python and PHP match the official tools, because they are the originals: ruff 0.17.7 and mago 1.66.3 are compiled in. The same goes for SQL with sqruff and for the style of Biome.",
            "Go, Dart, shell, Java, Kotlin, Ruby, Swift, Terraform and Protocol Buffers are formatted by rasp's own code. CI compares it with the real tools.",
            "C and C++ go through a port of clang-format 23.1.8 with every predefined style and option. The [parity report](https://github.com/pulkitxm/rasp/blob/main/crates/rasp-cfamily/PARITY.md) lists the projects it was compared on.",
            "Rust is a port of rustfmt 1.11.0. CI formats more than 2,400 files from published crates with both, and with stable options every file has to be the same, except where rustfmt would change a string or lose a comment.",
          ],
        },
        `The web formatters are written anew, so their output is measured. ${"`scripts/fmt-parity.mjs`"} formats ${parity.corpus} and counts a file as matching when rasp's output is byte for byte what Prettier ${parity.prettier} prints with default options.`,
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
        `${"`eval/battle.py`"} picks the most starred public projects of each language that none of the other tests of rasp use, ${battle.projects} in all, and formats up to 60 files of each language in each project with rasp and with the formatter the language expects, both with the settings of the project. The files of the projects that have a ${"`biome.json`"} are compared with Biome too. Each formatter runs twice. A parser that belongs to neither reads the code before and after. The numbers below are from ${battle.date}, rasp ${battle.rasp}.`,
        { h3: `The files as they are: ${battle.files}` },
        `Stopped is a crash or a hang. Left alone counts files that rasp leaves out on purpose and names, such as minified files and files of another formatter. Refused is a file that is valid and that the formatter could not or would not format. Meaning is code that reads differently afterwards, white space is a space in a page that comes or goes, and lost text is a comment or a word that is gone. Some of these are changes that both formatters make on purpose, such as a second import of the same module that goes away: in ${battle.alike} of the ${battle.content} files that rasp has in these three columns of the two tables, the other formatter prints exactly the same text. Second run counts files that change again when they are formatted once more.`,
        { table: plainFaults },
        { h3: `The same files with changes: ${battle.changed}` },
        "Here the files have other widths, tabs, Windows line ends, no newline at the end, wide letters, broken indentation or comments at random places, or are cut off in the middle. A formatter that refuses such a file keeps it whole.",
        { table: changedFaults },
        { h3: "Same output, time and memory" },
        "The time is the processor time of the first run over all files of a language, and the memory is the most that one process used. SQL files name no dialect: rasp finds one for each file, and sqruff reads them all as `ansi`.",
        { table: costs },
        { h3: "Why files differ" },
        "Each file that the two formatters print differently counts once, under the first cause that fits. The differences on purpose are explained in [DIVERGENCES.md](https://github.com/pulkitxm/rasp/blob/main/DIVERGENCES.md).",
        { table: causes },
      ],
    },
    {
      title: "Limits and troubleshooting",
      blocks: [
        { h3: "rasp says that a file failed" },
        {
          defs: [
            [
              "It does not parse",
              "rasp names the file and the line, leaves it unchanged, formats the others and exits `2`. Repair the file, or leave it out. TypeScript that breaks only a rule of the type checker, such as a method body inside `declare class`, is formatted, as Prettier does.",
            ],
            [
              "`.html`, `.vue`, `.astro` and `.svelte`",
              'In plain HTML, a script or a style that does not parse stays as it is and the rest is formatted. In a Vue or Astro file it fails the file. In a Svelte file the rest is formatted and the run exits `2`. Blocks in a language of their own, such as `lang="stylus"`, stay as written.',
            ],
            [
              "SQL that sqruff cannot parse",
              "The file stays as it was and the run exits `2`. Set the `dialect` under [`[sql]`](/docs/languages/), or add the file to `exclude` under `[fmt]`.",
            ],
            [
              "`formatting would change the code, the file is left as it is`",
              "The new layout would change what the file does, for example where clang-format moves a `__LINE__` to another line.",
            ],
            [
              "`Flow is only partly supported`",
              "In a file with an `@flow` or `@noflow` comment at the top, common type annotations such as `?number` are formatted. Syntax that only Flow has, such as `opaque type`, fails the file.",
            ],
            [
              "A Prettier config that computes its options",
              "A config that calls a function, for example, is code of the project. `rasp fmt` names it and exits `2`. Write the settings in `[fmt]`. In a task or a hook of `rasp.toml` and in `rasp ci`, `node` evaluates the config, as Prettier does.",
            ],
            [
              "A RuboCop setup that needs more",
              "When `.rubocop.yml` asks for a plugin or for code of the project that rasp does not have, and no RuboCop is installed, the Ruby files stay as they are and the run exits `2`. [`[ruby]`](/docs/configuration/#ruby) can accept the gap. `RASP_RUBOCOP` names the RuboCop to use.",
            ],
            [
              "It took too long",
              "A formatter that runs past [`[limits]`](/docs/configuration/#limits), 120 seconds or 4096 MiB for one file by default, is stopped and the file is reported as `failed`.",
            ],
            [
              "It is nested too deep",
              "More than 1,000 levels of brackets, blocks or tags are refused. Under a memory limit such as `ulimit -v` rasp uses less stack and refuses files earlier, and says so.",
            ],
            [
              "rasp crashed on it",
              "rasp starts again without that file, formats everything else, names the tool and the file, and exits `2`. `RASP_CRASH_DETAILS=1` shows where it crashed.",
            ],
          ],
        },
        { h3: "Text that stays as written" },
        {
          list: [
            "Template tags in HTML: Django, Jinja, TYPO3 Fluid, and `<% %>` tags that are on one line. Pages of Mako, FreeMarker, Velocity, October CMS and Winter CMS stay as written as a whole, and a warning names them.",
            "A Handlebars template that the grammar of Glimmer cannot read, such as one with partials (`{{> nav}}`). It is reported as failed.",
            "In Markdown: MkDocs admonitions and tabs, code between the Liquid and Hugo `highlight` tags, the text between other Hugo tags, and MyST directives that are not Markdown.",
            'A code block in Markdown with a line that includes a file, such as `--8<-- "app.py"`, one right under a `<div>`, and Python code that would not parse on its own or would change its meaning, such as `timeout=30,`.',
            "Client commands such as `\\connect` and template tags such as `{{ ref('a') }}` in SQL.",
            'Files with minified code, whatever their name is. To format them too, set `include = ["minified"]` under [`[fix]`](/docs/configuration/#fix).',
          ],
        },
        { h3: "Good to know" },
        {
          list: [
            "A second `rasp fmt` changes nothing. rasp formats the result again until the text settles, so `rasp fmt --check` passes right after `rasp fmt`, also where Prettier, clang-format or google-java-format need several runs. A file that never settles is left as it was and reported.",
            "With `--range`, rasp may format more lines than you name when those lines alone would not stay as they are, such as one item of a list.",
            "Pages under the `docs_dir` of a `mkdocs.yml` or `zensical.toml` indent list content by four spaces, which MkDocs needs.",
            "A large SQL file with template tags is not formatted, and never one above 1 MiB. `large_file_skip_byte_limit` in `.sqruff` sets a limit for other SQL files.",
            "ruff keeps its cache in the cache folder of rasp, so no `.ruff_cache` appears in the project.",
          ],
        },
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
