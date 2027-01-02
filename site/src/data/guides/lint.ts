import type { CommandGuide } from "../commands";

const guide: CommandGuide = {
  group: "Check and fix",
  lead: "`rasp lint` checks every language in your project with one command and puts all findings in one report. The engines for Python (ruff) and for JavaScript and TypeScript (oxlint) are compiled into rasp with their full command lines. Shell, Dockerfiles, workflows, Go, Rust, SQL and a dozen other languages go through their official linters or through the rules of these linters built into rasp.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "One run has up to three parts, and the exit code is the highest of them.",
        {
          numbered: [
            "Files handled by an official tool are linted first and reported in rasp's format, with one rule name per finding, such as `shellcheck/SC2086` or `hadolint/DL3008`. Several of these tools run at once: a quarter of the CPU cores, at least one and at most four. Set `RASP_LINT_JOBS` to change that, for example `RASP_LINT_JOBS=1` to run them one at a time on a busy machine. Findings and failures are printed in the same order either way. A value that is not a whole number above 0 prints one warning and the default is used. If one tool crashes, rasp reports it as that tool's failure and still prints the other tools' findings. `RASP_TIMINGS=timings.jsonl` [writes how long](/docs/performance/) each engine and each start of a tool took.",
            "JavaScript, TypeScript, JSX, TSX, Vue, Svelte and Astro files go to oxlint 1.98, which runs inside rasp.",
            "Python files (`.py`, `.pyi` and `.ipynb`) go to ruff 0.17.7, which runs inside rasp. A file you name that is not Python, such as `action.yml` or `notes.txt`, is never sent to ruff. A file you name that no linter reads gets one line, `warning: notes.txt has no linter in rasp, so it was not linted`, and counts as skipped.",
          ],
        },
        "A script without an extension, such as `hooks/pre-commit` or `bin/console`, is linted by its first line, in a run on the whole project as well as by name: `sh`, `bash`, `dash`, `ash`, `ksh`, `mksh` and `bats` go to shellcheck, `python`, `pypy` and `uv` to ruff, `ruby`, `jruby` and `rake` to the RuboCop port, `node` and `deno` to oxlint, and `php` to mago. A Python script is left out where the `include` of your ruff settings would leave out a `.py` file of the same name. The wrappers `gradlew` and `mvnw` are left alone, because Gradle and Maven write them.",
        "Your arguments are parsed by both ruff's and oxlint's command line parsers. A flag only ruff knows, such as `--select` or `--force-exclude`, goes to ruff alone, and oxlint still runs as usual. A flag only oxlint knows, such as `-D`, `-A` or `--max-warnings`, goes to oxlint alone, and ruff still runs. Flags both know, such as `--fix` or a list of paths, go to both. When the linter that owns a flag rejects it and has files to lint, the run stops with that linter's error instead of skipping it. The official tools run in every case. `rasp lint --help` lists ruff's flags, which pass straight through, with rasp's own `--staged`, `--changed`, `--affected`, `--strict`, `--deny-warnings`, `--explain` and `--online`. It does not list the flags of oxlint, such as `-D` or `--tsconfig`: run it in a directory with only JavaScript or TypeScript files, and it prints oxlint's help instead.",
        "`rasp.toml` configures the linters: `[lint.javascript]` for JavaScript and TypeScript, `[lint.python]` for Python, `[lint.yaml]` for YAML and `[lint.actions]` for GitHub workflows. A project without a table keeps the config it has: `ruff.toml`, `.ruff.toml` and `pyproject.toml` for ruff, `.oxlintrc.json` (nested configs included) for oxlint, and each tool's file for the rest, such as `.shellcheckrc`, `.hadolint.yaml` or `.swiftlint.yml`. An `oxlint.config.ts` or `oxlint.config.mts` is run with the Node.js 22.18 or newer, Bun or Deno already on your PATH, which needs the packages it imports installed. With Node or Deno, rasp caches the result until the config, any file it imported (local or in `node_modules`) or a lockfile next to it or above it changes; files the config reads with `fs`, environment variables and packages relinked without a lockfile change do not refresh it, so run `rasp cache clean` after those. With Bun it runs the config every time. When no runtime can load the config, rasp fails the run and names the file. Directives in code keep working: `# noqa`, `eslint-disable` and `oxlint-disable`, `# shellcheck disable=` and the rest.",
        "Findings of shellcheck, hadolint, ktlint, clang-tidy, actionlint, lychee and sqruff, of the YAML rules, and of the official Checkstyle and PMD, are kept in rasp's result cache, so a repeat run only checks files that changed, or whose config, tool version or linked files changed. Online link checks are never cached. [rasp cache](/docs/commands/cache/#what-rasp-lint-caches) lists what each result depends on; `RASP_NO_CACHE=1` runs every linter from scratch.",
        "Linting can run code of the project, as ESLint, RuboCop and Cargo do on their own: a file that `.rubocop.yml` names under `require`, or a `build.rs` when clippy builds the crate. So lint only projects you trust.",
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
              ["YAML", "rules of rasp", "compiled in", "`yaml/duplicate-keys`"],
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
                "`cargo clippy --workspace --all-targets --keep-going`, with `--locked` when `Cargo.lock` is tracked, and with `--exclude` for a member whose files `[files] exclude` leaves out",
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
        { h3: "YAML" },
        "rasp reads each `.yml` and `.yaml` file as YAML 1.2, without another program. A file that is not valid YAML and a key that a mapping sets twice are errors from the start. The other rules are off until `[lint.yaml.rules]` or `[rules]` turns them on. A strict project turns these on:",
        {
          code: '[lint.yaml]\nexclude = ["fixtures/**"]\n\n[lint.yaml.rules]\nno-anchors = "error"\nno-aliases = "error"\none-document = "error"\nunknown-tags = { allow = ["!Ref"] }\nunknown-directives = "error"',
          lang: "toml",
        },
        {
          table: {
            head: ["Rule", "Default", "What it reports"],
            rows: [
              [
                "`yaml/syntax`",
                "error",
                "A file that is not valid YAML, an alias without an anchor before it and a tag handle that no `%TAG` directive declares",
              ],
              [
                "`yaml/duplicate-keys`",
                "error",
                'A key that its mapping already has. `a`, `"a"` and `!!str a` are the same key; `1` and `"1"` are not, but `1` and `0x1` are. Several merge keys (`<<`) are fine unless `merge_keys = true`',
              ],
              ["`yaml/no-anchors`", "off", "Every anchor, such as `&base`"],
              ["`yaml/no-aliases`", "off", "Every alias, such as `*base`"],
              [
                "`yaml/one-document`",
                "off",
                "A file with more than one document, or with none",
              ],
              [
                "`yaml/unknown-tags`",
                "off",
                "A tag that is not one of the types of YAML, or one whose value does not fit it, such as `!!int shop`. `allow` lists tags of your own",
              ],
              [
                "`yaml/unknown-directives`",
                "off",
                "A directive other than `%TAG`, `%YAML 1.1` and `%YAML 1.2`, or extra words after one",
              ],
            ],
          },
        },
        "The rules for the layout and for the values are all off at the start. Each takes a level, or a table with its level and options:",
        {
          code: '[lint.yaml.rules]\nindentation = { spaces = 2, indent_sequences = "consistent" }\nbraces = { max_spaces_inside = 1 }\ntrailing-spaces = "error"\ntruthy = { level = "warn", check_keys = false }',
          lang: "toml",
        },
        {
          table: {
            head: ["Rule", "What it reports", "Options and their defaults"],
            rows: [
              [
                "`yaml/braces`",
                "Spaces inside `{ }`, or the braces themselves",
                '`forbid = false` (`true` or `"non-empty"`), `min_spaces_inside = 0`, `max_spaces_inside = 0`, and `min_spaces_inside_empty` and `max_spaces_inside_empty` for `{}`',
              ],
              [
                "`yaml/brackets`",
                "The same for `[ ]`",
                "the options of `braces`",
              ],
              [
                "`yaml/colons`",
                "Too many spaces around `:` and after `?`",
                "`max_spaces_before = 0`, `max_spaces_after = 1`",
              ],
              [
                "`yaml/commas`",
                "Too many or too few spaces around `,`",
                "`max_spaces_before = 0`, `min_spaces_after = 1`, `max_spaces_after = 1`",
              ],
              [
                "`yaml/comments`",
                "A comment without a space after `#`, or too close to the value before it",
                "`require_starting_space = true`, `ignore_shebangs = true`, `min_spaces_from_content = 2`",
              ],
              [
                "`yaml/comments-indentation`",
                "A comment that is not indented like the line it belongs to",
                "none",
              ],
              [
                "`yaml/document-end`",
                "A document without `...`, or with `present = false` one that has it",
                "`present = true`",
              ],
              [
                "`yaml/document-start`",
                "A document without `---`, or with `present = false` one that has it",
                "`present = true`",
              ],
              [
                "`yaml/duplicate-anchors`",
                "An anchor that its document already has",
                "none",
              ],
              [
                "`yaml/empty-lines`",
                "Too many empty lines in a row",
                "`max = 2`, `max_start = 0`, `max_end = 0`",
              ],
              [
                "`yaml/empty-values`",
                "A key or a list item without a value",
                "`forbid_in_block_mappings = true`, `forbid_in_flow_mappings = true`, `forbid_in_block_sequences = true`",
              ],
              [
                "`yaml/float-values`",
                "Ways to write a number with a fraction, each only when its option is on",
                "`require_numeral_before_decimal`, `forbid_scientific_notation`, `forbid_nan`, `forbid_inf`, all `false`",
              ],
              [
                "`yaml/hyphens`",
                "Too many spaces after the `-` of a list item",
                "`max_spaces_after = 1`",
              ],
              [
                "`yaml/indentation`",
                "A line that is indented by another number of spaces than its place asks for",
                '`spaces = "consistent"` (or a number), `indent_sequences = true` (`false`, `"whatever"` or `"consistent"`)',
              ],
              [
                "`yaml/key-ordering`",
                "A key that belongs before the key above it, in the order of the characters",
                "none",
              ],
              [
                "`yaml/line-length`",
                "A line that is too long",
                "`max = 80`, `allow_non_breakable_words = true`, `allow_non_breakable_inline_mappings = false`",
              ],
              [
                "`yaml/new-line-at-end-of-file`",
                "A file that does not end with a line break",
                "none",
              ],
              [
                "`yaml/new-lines`",
                "Line ends of another kind",
                '`type = "unix"` (`"dos"` or `"platform"`)',
              ],
              [
                "`yaml/octal-values`",
                "A number that a program may read as octal, such as `010` or `0o10`",
                "`forbid_implicit_octal = true`, `forbid_explicit_octal = true`",
              ],
              [
                "`yaml/trailing-spaces`",
                "Spaces or tabs at the end of a line",
                "none",
              ],
              [
                "`yaml/truthy`",
                "A word that YAML 1.1 reads as true or false, such as `yes`, `off` or `True`",
                '`allowed_values = ["true", "false"]`, `check_keys = true`',
              ],
              ["`yaml/unused-anchors`", "An anchor that no alias uses", "none"],
            ],
          },
        },
        "`rasp config migrate` moves a `.yamllint` file into `[lint.yaml]` and names each setting that rasp does not have: the rule `quoted-strings`, the options `check-multi-line-strings` and `ignored-keys`, and an `ignore` of one rule. Comments such as `# yamllint disable-line rule:colons` keep working. `rasp fmt` repairs most layout findings; it writes `{ a: 1 }` with spaces, so set `max_spaces_inside = 1` for `braces` when you use both. To let warnings fail the run, set `deny_warnings = true` under `[lint]`.",
        'The places are those that yamllint names, with a few differences on purpose. For rasp `1` and `"1"` are two keys and `true` and `True` are one. A flow list or a quoted text whose later lines have less indentation than YAML asks for, and a comment without a space before it, are not valid YAML. `check_keys = false` also leaves keys with an anchor alone.',
        "A template is not plain YAML until a program fills it in, so rasp does not guess: a Helm template with `{{ }}`, and a file whose Jinja, Go or ERB marks stand outside of its texts, is counted as skipped with the reason `template, not plain YAML`. Lock files such as `pnpm-lock.yaml` are left alone. In a GitHub workflow rasp names a duplicate key once, as `actionlint/syntax-check`.",
        { h3: "Markdown" },
        "rasp has the 53 rules of markdownlint 0.42.2 for `.md` and `.markdown` files, with the same names and options, and without Node. Only the option `level` of `MD025` and `MD041` is called `heading_level` here, because `level` is `error`, `warn` or `off`. All of them are off until `[lint.markdown]` or `[rules]` turns them on. `default` is the level of the rules that are not named, except `MD004`, `MD009`, `MD013`, `MD030` and `MD049`: these five can report what `rasp fmt` writes, so each of them only runs when your settings or a comment in the file name it. This turns on every other rule but `MD041`, and `MD013` with lines of up to 120 characters:",
        {
          code: '[lint.markdown]\ndefault = "error"\nexclude = ["changelogs/**"]\n\n[lint.markdown.rules]\nMD013 = { line_length = 120 }\nMD041 = "off"\nMD024 = { siblings_only = true }\nMD033 = { level = "warn", allowed_elements = ["br", "kbd"] }',
          lang: "toml",
        },
        {
          table: {
            head: ["Rule", "What it reports", "Options and their defaults"],
            rows: [
              [
                "`markdown/MD001`",
                "A heading that skips a level, such as `###` below `#`",
                "`front_matter_title`",
              ],
              [
                "`markdown/MD003`",
                "Headings written in another style",
                '`style = "consistent"` (`"atx"`, `"atx_closed"`, `"setext"`, `"setext_with_atx"` or `"setext_with_atx_closed"`)',
              ],
              [
                "`markdown/MD004`",
                "Another marker for bullet lists",
                '`style = "consistent"` (`"asterisk"`, `"dash"`, `"plus"` or `"sublist"`)',
              ],
              [
                "`markdown/MD005`",
                "List items of one level with different indentation",
                "none",
              ],
              [
                "`markdown/MD007`",
                "Bullet lists with another indentation",
                "`indent = 2`, `start_indented = false`, `start_indent`",
              ],
              [
                "`markdown/MD009`",
                "Spaces at the end of a line",
                "`br_spaces = 2`, `code_blocks = false`, `list_item_empty_lines = false`, `strict = false`",
              ],
              [
                "`markdown/MD010`",
                "Tabs",
                "`code_blocks = true`, `ignore_code_languages = []`, `spaces_per_tab`",
              ],
              [
                "`markdown/MD011`",
                "A link written the wrong way round, as `(text)[url]`",
                "none",
              ],
              [
                "`markdown/MD012`",
                "Several blank lines in a row",
                "`maximum = 1`",
              ],
              [
                "`markdown/MD013`",
                "A line that is too long",
                "`line_length = 80`, `heading_line_length`, `code_block_line_length`, `code_blocks = true`, `tables = true`, `headings = true`, `strict = false`, `stern = false`",
              ],
              [
                "`markdown/MD014`",
                "Shell commands that all start with `$` although no output follows",
                "none",
              ],
              [
                "`markdown/MD018`",
                "No space after the `#` of a heading",
                "none",
              ],
              [
                "`markdown/MD019`",
                "Several spaces after the `#` of a heading",
                "none",
              ],
              [
                "`markdown/MD020`",
                "No space inside the `#` of a closed heading",
                "none",
              ],
              [
                "`markdown/MD021`",
                "Several spaces inside the `#` of a closed heading",
                "none",
              ],
              [
                "`markdown/MD022`",
                "A heading without blank lines around it",
                "`lines_above = 1`, `lines_below = 1` (or a list with a number for each level), `include_front_matter = false`",
              ],
              ["`markdown/MD023`", "An indented heading", "none"],
              [
                "`markdown/MD024`",
                "Two headings with the same text",
                "`siblings_only = false`",
              ],
              [
                "`markdown/MD025`",
                "A second title",
                "`heading_level = 1`, `front_matter_title`",
              ],
              [
                "`markdown/MD026`",
                "A heading that ends with punctuation",
                '`punctuation = ".,;:!"` and their full width forms',
              ],
              [
                "`markdown/MD027`",
                "Several spaces after the `>` of a quote",
                "`list_items = true`",
              ],
              ["`markdown/MD028`", "A blank line between two quotes", "none"],
              [
                "`markdown/MD029`",
                "The numbers of a numbered list",
                '`style = "one_or_ordered"` (`"one"`, `"ordered"` or `"zero"`)',
              ],
              [
                "`markdown/MD030`",
                "The spaces after a list marker",
                "`ul_single = 1`, `ol_single = 1`, `ul_multi = 1`, `ol_multi = 1`",
              ],
              [
                "`markdown/MD031`",
                "A code block without blank lines around it",
                "`list_items = true`",
              ],
              [
                "`markdown/MD032`",
                "A list without blank lines around it",
                "none",
              ],
              [
                "`markdown/MD033`",
                "HTML",
                "`allowed_elements = []`, `table_allowed_elements`",
              ],
              ["`markdown/MD034`", "A bare URL", "none"],
              [
                "`markdown/MD035`",
                "Horizontal rules in another style",
                '`style = "consistent"` (or the text itself, such as `"---"`)',
              ],
              [
                "`markdown/MD036`",
                "A line of emphasis in place of a heading",
                '`punctuation = ".,;:!?"` and their full width forms',
              ],
              [
                "`markdown/MD037`",
                "Spaces inside the markers of emphasis",
                "none",
              ],
              ["`markdown/MD038`", "Spaces inside a code span", "none"],
              ["`markdown/MD039`", "Spaces inside the text of a link", "none"],
              [
                "`markdown/MD040`",
                "A code block without a language",
                "`allowed_languages = []`, `language_only = false`",
              ],
              [
                "`markdown/MD041`",
                "A file that does not start with a title",
                "`heading_level = 1`, `allow_preamble = false`, `front_matter_title`",
              ],
              ["`markdown/MD042`", "A link without a target", "none"],
              [
                "`markdown/MD043`",
                "Headings other than the ones listed",
                "`headings`, `match_case = false`",
              ],
              [
                "`markdown/MD044`",
                "A name that is not written as listed",
                "`names = []`, `code_blocks = true`, `html_elements = true`",
              ],
              [
                "`markdown/MD045`",
                "An image without a text that describes it",
                "none",
              ],
              [
                "`markdown/MD046`",
                "Code blocks in another style",
                '`style = "consistent"` (`"fenced"` or `"indented"`)',
              ],
              [
                "`markdown/MD047`",
                "A file that does not end with exactly one line break",
                "none",
              ],
              [
                "`markdown/MD048`",
                "Another marker for code blocks",
                '`style = "consistent"` (`"backtick"` or `"tilde"`)',
              ],
              [
                "`markdown/MD049`",
                "Another marker for emphasis",
                '`style = "consistent"` (`"asterisk"` or `"underscore"`)',
              ],
              [
                "`markdown/MD050`",
                "Another marker for strong text",
                "the options of `MD049`",
              ],
              [
                "`markdown/MD051`",
                "A link to a heading that the file does not have",
                '`ignore_case = false`, `ignored_pattern = ""`',
              ],
              [
                "`markdown/MD052`",
                "A reference without a definition",
                '`ignored_labels = ["x"]`, `shortcut_syntax = false`',
              ],
              [
                "`markdown/MD053`",
                "A definition that nothing uses",
                '`ignored_definitions = ["//"]`',
              ],
              [
                "`markdown/MD054`",
                "Kinds of links that are not wanted",
                "`autolink`, `inline`, `full`, `collapsed`, `shortcut` and `url_inline`, all `true`",
              ],
              [
                "`markdown/MD055`",
                "Another style of the outer pipes of a table",
                '`style = "consistent"` (`"leading_and_trailing"`, `"leading_only"`, `"trailing_only"`, `"no_leading_or_trailing"` or `"per_table"`)',
              ],
              [
                "`markdown/MD056`",
                "A table row with too many or too few cells",
                "none",
              ],
              [
                "`markdown/MD058`",
                "A table without blank lines around it",
                "none",
              ],
              [
                "`markdown/MD059`",
                "A link whose text says nothing",
                '`prohibited_texts = ["click here", "here", "link", "more"]`',
              ],
              [
                "`markdown/MD060`",
                "Table columns in another style",
                '`style = "any"` (`"aligned"`, `"compact"` or `"tight"`), `aligned_delimiter = false`',
              ],
            ],
          },
        },
        "rasp reads Markdown as GitHub shows it, and markdownlint does so with a parser of its own, so a few places differ. For rasp a line that is a single HTML tag ends the list directly above it, a heading directly below a link definition starts in its own line, an empty quote has no line end of its own, and a list directly below indented code can start with any number. Directives such as `:::note[title]`, which some site generators add, are text on GitHub and for rasp, so `MD052` can name `[title]`.",
        "What `rasp fmt` writes passes the rules that `default` turns on, so the two can run together. The five others report these places. `MD004`: the second of two lists that follow each other gets another marker, and a list with a template tag such as `{% if %}` in it keeps its own. `MD009`: an empty line of an HTML block in a list item gets the spaces of the item. `MD013`: long lines stay long, and a line that starts with a mark such as `255.` is joined with the line above. `MD030`: the text of an aligned list stays aligned, as in `1.  First`. `MD049`: emphasis is `_text_`, but `*text*` inside other emphasis, and around a URL the mark of the author stays. `rasp config migrate` names the five when your markdownlint settings had them on.",
        "Comments such as `<!-- markdownlint-disable-next-line MD033 -->` and `<!-- markdownlint-configure-file {} -->` keep working. `rasp config migrate` moves `.markdownlint.json`, `.jsonc`, `.yaml` and `.yml`, `.markdownlintrc`, `.markdownlint-cli2.jsonc` and `.yaml` and `.markdownlintignore` into `[lint.markdown]` and names each setting that it leaves out. Configs written in JavaScript, custom rules and `extends` are not read, `.mdx` files are not checked, and `--fix` changes nothing for these rules: most layout findings are repaired by `rasp fmt`.",
        "Managed tools are the official release binaries. rasp downloads each one the first time it is needed, checks it against a SHA-256 built into rasp, and caches it under your user cache directory, in `~/.cache/rasp/tools` on macOS and Linux. Toolchain linters run from your own install. See [Languages](/docs/languages/) for what each tool reads and how to point rasp at your own binaries.",
      ],
    },
    {
      title: "When to use it",
      blocks: [
        {
          list: [
            "To lint a repository that mixes languages with one command and one exit code.",
            "To keep using ruff and oxlint flags and configs you already have, without installing either.",
            "In CI, where `--output-format github` turns findings into pull request annotations.",
          ],
        },
        "rasp's own policy rules, such as secrets, conflict markers and em-dashes, belong to [rasp check](/docs/commands/check/), not to `rasp lint`. Layout belongs to [rasp fmt](/docs/commands/fmt/).",
      ],
    },
    {
      title: "Options",
      blocks: [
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
              text: "Lint Python from stdin as if it lived at `PATH`. No other file is linted or changed. Only Python can be linted from stdin, so a path with another extension is an error, unless ruff's `extension` setting maps it to Python. A name without an extension is read as Python, unless it belongs to another language, like `Dockerfile` or a script on disk that starts with `#!/bin/sh`. `--output-file` does not work together with `--fix` or `--diff` here, because both print the fixed input. A file or a flag that chooses files cannot be given beside it.",
            },
          ],
        },
        { h3: "Fixing" },
        {
          options: [
            {
              flag: "--fix",
              text: "Apply safe fixes in every part: ruff's and oxlint's fixes, and the fixes of sqruff, SwiftLint, ktlint, `dart fix`, `cargo clippy --fix`, mago and RuboCop. It also removes unused local values of Terraform. Where fixes of oxlint overlap, rasp applies the rest in further passes, up to ten in all as ESLint does, so a second run finds nothing more to change. Some fixes of oxlint can change what a program does or break its types: `sort-keys`, `unicorn/prefer-type-error`, `unicorn/prefer-node-protocol`, `typescript/consistent-type-definitions`, `prefer-arrow-callback` for a function with a name, and `object-shorthand` for a function below a quoted key; in TypeScript also those that call something an older `lib` lacks or that lose a narrower type, such as `unicorn/prefer-at`, `unicorn/prefer-string-replace-all`, `prefer-object-has-own`, `preserve-caught-error`, `unicorn/prefer-bigint-literals`, `unicorn/prefer-string-raw`, `unicorn/no-useless-undefined` and `no-implicit-coercion`. So can most fixes of the rules from Biome, such as `biome/use-arrow-function`, `biome/use-export-type` and `biome/use-node-assert-strict`. rasp applies all of these only with `--fix-suggestions`; of the rules from Biome, `--fix` alone writes the fixes of `biome/organize-imports`, `biome/no-octal-escape`, `biome/no-unused-template-literal` and `biome/use-while`. With a `--format` of oxlint rasp fixes as oxlint does: one pass, and these fixes too. An unused Python import (`F401`) stays unless you add `--unsafe-fixes` where something that ruff does not see may need the name: in `conftest.py` and `__init__.pyi`, for a test class or a fixture in a test file, and in a quoted type or a type comment. The same holds in `__init__.py` for sorted imports (`I001`) that would load the modules of the package in another order, for equal branches (`SIM114`) with a comment between them, and for sorted `__slots__` (`RUF023`) in a file that reads them. With an `--output-format` of ruff rasp fixes as ruff does. Of ShellCheck's fixes it applies only two, SC2006 and SC2250, because the others can change what a script does. Without a Dart SDK rasp fixes the findings of 60 Dart rules itself. mago fixes that can change what a program does are only reported. A SQL file is left alone when the fixes would change more of it than their rules intend, or when sqruff cannot read or parse it, crashes on it or runs past `[limits]`; rasp names the file with the reason and ends with exit code 2. SQL fixes that can change the result of a query are only reported, such as those of `sqruff/ST06`, which moves columns, and `sqruff/RF06`, which removes quotes. A fix does not touch [the files it must leave alone](/docs/commands/check/#what-a-fix-leaves-alone).",
            },
            { flag: "--unsafe-fixes", text: "Also apply ruff's unsafe fixes." },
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
              text: "The output format for every linter. ruff gets it as `--output-format` and oxlint as `--format`, with `concise` and `unix`, and `full` and `default`, translated between them. `json`, `github`, `sarif`, `junit` and `gitlab` print rasp's report in the format of the same name, and `concise`, `unix` and `pylint` rasp's compact format, whichever linters have files, with findings sorted by file and position. `full`, `grouped` and `json-lines` print ruff's own output when ruff is the only linter with files; when other linters also have files, it is one rasp report with every finding. ruff's `rdjson` and `azure` and oxlint's `agent` and `checkstyle` work the same way: the linter's own output when it is the only one with files, and otherwise one rasp report in that format with every finding. A name that is none of these is a usage error with exit code `2`.",
              default:
                "rasp's pretty format for every linter, or `github` inside GitHub Actions",
            },
            {
              flag: "-f, --format <FORMAT>",
              text: "The same as `--output-format`, spelled the way oxlint spells it, such as `github`, `json` or `unix`. Both options take the formats of either linter. `default` and `stylish` print oxlint's own output when oxlint is the only linter with files; when other linters also have files, it is one rasp report.",
            },
            {
              flag: "-o, --output-file <FILE>",
              text: "Write one report with every linter's findings to this file, in the format `--output-format` or `-f` names, and print only the summary on stdout. ruff, oxlint and the official tools all run, and the file holds the same single document that format prints. Without a format flag, the file gets rasp's pretty format without colors.",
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
              text: "Exit `1` on any warning from any linter: oxlint, ruff and every other tool such as shellcheck, hadolint and actionlint. Also `deny_warnings = true` under `[lint]` in `rasp.toml`, which holds for the `lint` step of a pipeline and for hooks as well.",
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
              text: "A file with settings of rasp, under any name that ends in `.toml`: every linter gets its settings from that file instead of a `rasp.toml`, and its directory is the root. Any other `.toml` file, or a single setting such as `lint.select=['E']`, goes to ruff, and a JSON, JavaScript or TypeScript file goes to oxlint.",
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
              text: "oxlint's own modes: print the resolved config, write a starter `.oxlintrc.json`, run the language server, or lint with type information.",
            },
          ],
        },
        "Every other `ruff check` and oxlint flag works too. The ruff flags are in the reference at the bottom of this page. The oxlint flags are `-c`, `--tsconfig`, `--ignore-path`, `--ignore-pattern`, `--no-ignore`, `--disable-nested-config`, `--type-check`, `--threads`, `--silent`, `--debug`, `--no-error-on-unmatched-pattern`, `--report-unused-disable-directives`, `--report-unused-disable-directives-severity`, one flag for each plugin, such as `--import-plugin` or `--react-plugin`, and `--disable-unicorn-plugin`, `--disable-oxc-plugin` and `--disable-typescript-plugin`.",
      ],
    },
    {
      title: "Configuration",
      blocks: [
        "Each compiled linter reads its own config file, and `rasp.toml` can hold all of it instead:",
        {
          code: '[lint.python]\nline-length = 100\n\n[lint.python.lint]\nselect = ["E", "F", "I"]\nignore = ["E501"]\n\n[lint.javascript.rules]\nno-var = "error"\n\n[lint.cpp]\ncompile_commands = "build"\nchecks = "-*,bugprone-*,performance-*"\n\n[lint.java]\nengine = "pmd"\nconfig = "config/pmd/pmd.xml"\n\n[lint.terraform]\nconfig = "ci/tflint.hcl"\n\n[lint.links]\nonline = true\ntimeout = 20\n\n[rules]\n"shellcheck/SC2086" = "off"\n"hadolint/DL3008" = "warn"\nactionlint = "warn"',
        },
        {
          defs: [
            [
              "`[lint.python]`",
              "Written like a `ruff.toml`. Linter keys such as `select`, `ignore` and `per-file-ignores` work directly under `[lint.python]` or under `[lint.python.lint]`, and rasp moves them into ruff's `lint` section. rasp passes the table to ruff as an override, so it wins over `ruff.toml` and `pyproject.toml`. It is the one open table in rasp's schema: ruff checks its keys, so an editor does not flag a misspelled one.",
            ],
            [
              "`[lint.javascript]`",
              'The settings of the linter for JavaScript and TypeScript. `[lint.javascript.rules]` gives a rule a level, or a table with its level and options: `max-params = { level = "error", max = 4 }`, and `eqeqeq = { level = "error", options = ["always", { null = "ignore" }] }` for a rule whose options are a list. `categories` sets the level of whole groups such as `correctness` and `suspicious`. `plugins`, `js_plugins`, `env`, `globals` and `settings` work as in `.oxlintrc.json`. `exclude` leaves files out of this linter alone. `[[lint.javascript.overrides]]` changes rules, `env`, `globals` and plugins for the `files` it names, less `exclude_files`. To switch a rule off for one file, name its path: `files = ["shop/src/measure.ts"]` with `rules = { "unicorn/prefer-dom-node-text-content" = "off" }`. Where several entries name a file, the last one counts, and each counts more than `[lint.javascript.rules]`. `deny_warnings` fails on warnings of this linter alone. `html = true` in the `rasp.toml` of the project root also lints the scripts inside of `.html` files. It is off by default. Data such as JSON-LD and import maps is never read as a script, and a script with template tags such as `{{ }}` is named as not checked. `type_aware`, `type_check`, `deny_warnings`, `max_warnings`, `report_unused_disable_directives` and `respect_eslint_disable_directives` are the options of a run. With this table, the `.oxlintrc.json` or `oxlint.config.ts` in the same folder is not read, and `rasp config migrate` moves an `.oxlintrc.json` into it. A table in a folder further down stands alone for its files; `extends = ["../rasp.toml"]` builds on the one above, except for its `exclude`, which you repeat. The options of a run go in the `rasp.toml` of the project root alone; in a folder further down they stop the run with an error. To deny the warnings of one package, write `deny_warnings = true` under `[lint]` in its `rasp.toml`.',
            ],
            [
              "`[lint.actions]`",
              'For GitHub Actions workflows. `runner_labels` lists the labels of your own runners, as globs. `config_variables` lists the names `vars` may have; without it every name is accepted, and an empty list accepts none. `ignore` maps a glob of workflow files to regular expressions, such as `{ ".github/workflows/release.yml" = ["SC2086"] }`, and leaves out the findings whose message matches one. With this table, `.github/actionlint.yaml` is not read, and `rasp config migrate` moves that file into it.',
            ],
            [
              "`[lint.yaml]`",
              '`[lint.yaml.rules]` gives a [YAML rule](#yaml) a level, or a table with its level and options: `duplicate-keys = { level = "error", merge_keys = true }`. A table without a level means `"error"`. `exclude` leaves files out of the YAML rules alone.',
            ],
            [
              "`[lint.cpp]`",
              "`compile_commands` names the folder that holds `compile_commands.json`. `checks` sets clang-tidy's checks. For a file with no `.clang-tidy` in its folder or above, rasp enables `clang-diagnostic-*,bugprone-*` except `bugprone-easily-swappable-parameters`, which can spend minutes on one macro-heavy file; add `clang-analyzer-*` to `checks` for the static analyzer, which takes several times longer on large files.",
            ],
            [
              "`[lint.java]`",
              "`engine` is `checkstyle` (the default) or `pmd`. `config` names the rules file. Without it, rasp uses the Checkstyle file named in `pom.xml` or a Gradle file, then looks for `checkstyle.xml` or `config/checkstyle/checkstyle.xml`, or for PMD `pmd.xml`, `pmd-ruleset.xml` or `config/pmd/pmd.xml`, and falls back to Google style or PMD's quickstart rules. All of this is built into rasp. Only a rules file with something that rasp does not have runs the official tool on your Java.",
            ],
            [
              "`[lint.terraform]`",
              "`config` names a tflint config. Without it each folder uses its own `.tflint.hcl` or `.tflint.json`, or else the one in the project root. `skip_plugins = true` accepts that the rules of plugins such as `aws` do not run, and rasp then never starts tflint.",
            ],
            [
              "`[lint.protobuf]`",
              '`skip_plugins = true` accepts that the plugins and policies in `buf.yaml` do not run, and rasp then never starts buf. `against = "main"` names a commit, tag or branch of git, or a folder such as `./released`: `rasp lint` then also runs the rules of `buf breaking` and reports each change since then that [breaks others](/docs/languages/).',
            ],
            [
              "`[lint.links]`",
              '`online = true` checks web links on every run. `max_cache_age` (`"1d"`), `max_concurrency` (`16`), `host_concurrency` (`4`), `host_request_interval` (`"100ms"`), `max_retries` (`2`) and `timeout` (`20` seconds) tune the online check. A link such as `/guide/`, from the root of a site, is checked only when `root_dir` in `lychee.toml` names the folder it starts from.',
            ],
            [
              "`[sql]`",
              "`dialect` names the SQL dialect, such as `postgres` or `mysql`, for `rasp lint` and `rasp fmt`. A dialect in `.sqruff` or `.sqlfluff` wins over it. Without one, rasp [chooses a dialect](/docs/languages/) for each file that `ansi` cannot read, and prints which.",
            ],
            [
              "`[rules]`",
              'Sets the level of findings from the official tools and sqruff: `"error"`, `"warn"` (or `"warning"`) or `"off"`, per rule such as `"shellcheck/SC2086"`, or for a whole tool such as `shellcheck`. A tool that is `"off"` as a whole does not run, so its files cannot fail the run either. An error that stops a compiler or a parser, such as `rustc/E0308` or `govet/compile`, stays an error at every level, because the code behind it was not checked. `[[overrides]]` can set them per glob. These levels do not apply to ruff or oxlint, which have `[lint.python]` and `[lint.javascript]`.',
            ],
          ],
        },
        "For a React project, name the plugins and then the rules. Each rule has its own level, so one can fail the run, one can warn and one can be off:",
        {
          code: '[lint.javascript]\nplugins = ["jsx-a11y", "react", "typescript"]\n\n[lint.javascript.rules]\neqeqeq = "error"\nprefer-const = "error"\n"react/jsx-key" = "error"\n"react/exhaustive-deps" = "warn"\n"typescript/no-explicit-any" = "error"\n"jsx-a11y/alt-text" = "off"',
        },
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
                "`biome/organize-imports`. It sorts and merges imports and exports, sorts the names in `{ }`, and never crosses an import for its side effect. `rasp lint --fix` writes the order, and the modules then load in that order. It takes the options of Biome's `organizeImports`: `groups`, `identifierOrder` and `sortBareImports`.",
              ],
              [
                "A secret in the code",
                "`biome/no-secrets`. It finds keys by their form and by how random a string is, with `entropyThreshold` as its option.",
              ],
              [
                "An assignment inside of a condition or an argument",
                "`biome/no-assign-in-expressions`",
              ],
              [
                "A `for` loop that is a `while` loop",
                "`biome/use-while`. It is one of the rules that rasp took over from Biome. Each of them is off until you name it, and naming it is enough: `plugins` needs no entry. `rasp explain biome/use-while` says where to read about one.",
              ],
              [
                "`filter(…)[0]` instead of `find(…)`",
                "`typescript/prefer-find`, the equal of Biome's `useArrayFind`. It reads types: it needs the npm package `oxlint-tsgolint` in the devDependencies of the project, and `type_aware = true` in `[lint.javascript]`.",
              ],
              [
                "`sort()` without a function that compares",
                "`typescript/require-array-sort-compare`, the equal of Biome's `useArraySortCompare`. It needs the npm package `oxlint-tsgolint` and `type_aware = true` as well.",
              ],
              [
                "The other rules from Biome",
                "`biome/no-accumulating-spread`, `biome/no-array-index-key`, `biome/no-autofocus`, `biome/no-banned-types`, `biome/no-barrel-file`, `biome/no-blank-target`, `biome/no-component-hook-factories`, `biome/no-confusing-void-type`, `biome/no-delete`, `biome/no-deprecated-imports`, `biome/no-double-comparison`, `biome/no-duplicate-parameters`, `biome/no-duplicate-test-hooks`, `biome/no-dynamic-namespace-import-access`, `biome/no-empty-interface`, `biome/no-evolving-types`, `biome/no-excessive-nested-callbacks`, `biome/no-flat-map-identity`, `biome/no-focused-tests`, `biome/no-for-in`, `biome/no-global-dirname-filename`, `biome/no-global-is-finite`, `biome/no-global-is-nan`, `biome/no-implicit-any-let`, `biome/no-implied-eval`, `biome/no-inner-declarations`, `biome/no-invalid-builtin-instantiation`, `biome/no-invalid-use-before-declaration`, `biome/no-next-async-client-component`, `biome/no-noninteractive-element-interactions`, `biome/no-octal-escape`, `biome/no-parameters-only-used-in-recursion`, `biome/no-path-concat`, `biome/no-private-imports`, `biome/no-process-env`, `biome/no-process-global`, `biome/no-re-export-all`, `biome/no-redeclare`, `biome/no-redundant-default-export`, `biome/no-redundant-roles`, `biome/no-redundant-use-strict`, `biome/no-render-return-value`, `biome/no-restricted-globals`, `biome/no-script-url`, `biome/no-skipped-tests`, `biome/no-string-case-mismatch`, `biome/no-suspicious-semicolon-in-jsx`, `biome/no-svg-without-title`, `biome/no-this-in-static`, `biome/no-undeclared-dependencies`, `biome/no-undeclared-env-vars`, `biome/no-unnecessary-template-expression`, `biome/no-unsafe-optional-chaining`, `biome/no-unused-template-literal`, `biome/no-useless-continue`, `biome/no-useless-else`, `biome/no-useless-fragments`, `biome/no-useless-string-raw`, `biome/no-useless-undefined-initialization`, `biome/no-void-type-return`, `biome/use-anchor-content`, `biome/use-array-literals`, `biome/use-array-some`, `biome/use-arrow-function`, `biome/use-bigint-literals`, `biome/use-error-cause`, `biome/use-exhaustive-dependencies`, `biome/use-export-type`, `biome/use-filenaming-convention`, `biome/use-focusable-interactive`, `biome/use-heading-content`, `biome/use-import-extensions`, `biome/use-iterable-callback-return`, `biome/use-json-import-attributes`, `biome/use-jsx-key-in-iterable`, `biome/use-literal-keys`, `biome/use-lowercase-test-title`, `biome/use-math-min-max`, `biome/use-node-assert-strict`, `biome/use-number-namespace`, `biome/use-optional-chain`, `biome/use-react-async-server-function`, `biome/use-semantic-elements`, `biome/use-simple-number-keys`, `biome/use-single-js-doc-asterisk`, `biome/use-static-response-methods`, `biome/use-strict-mode`, `biome/use-template` and `biome/use-valid-test-title`",
              ],
            ],
          },
        },
      ],
    },
    {
      title: "The strict preset",
      blocks: [
        '`preset = "strict"` in `rasp.toml` also counts for `rasp lint`. In JavaScript and TypeScript, the rules that Biome has on by default are then on as errors, as far as rasp has them, and so are the rules that rasp reports as warnings without it:',
        {
          code: 'preset = "strict"\n\n[lint.javascript.rules]\n"biome/no-array-index-key" = "off"',
          lang: "toml",
        },
        {
          list: [
            "A rule that the project names keeps the level it has there, and a category in `[lint.javascript.categories]` gives its rules their level. For a rule of Biome its group counts too, so `style` also reaches `biome/use-template`. What a file in `extends` says about rules and categories counts as well. Biome itself only warns for some of these rules: set the rule or its category to `warn` for the same.",
            "Rules for React, Next.js and other libraries count only for files whose nearest `package.json` names the library. Rules for tests count only in test files.",
            "Where two rules report the same mistake, only one is on. Name the other one in `[lint.javascript.rules]` to get it instead.",
            "Without `[lint.javascript]`, strict does not count where an oxlint config such as `.oxlintrc.json` applies, in the same folder or in one above: that file then decides alone.",
            "A package with its own `preset` in its `rasp.toml` keeps the `[lint.javascript]` of the folders above, and strict is on or off only there.",
            "An `eslint-disable` or `oxlint-disable` comment also silences the rule of Biome that strict has instead of the named one, such as `biome/use-exhaustive-dependencies` for `react-hooks/exhaustive-deps`.",
            "The rules for CSS and HTML that Biome reports by default are part of [`rasp check`](/docs/rules/), and strict turns them into errors there. The CSS rules read `.css` files and the styles in HTML pages, not `.scss` files. The HTML rules read `.html` and `.htm` files, not `.svg` files or the templates of Vue, Svelte and Astro. A page with template tags such as `{{ }}` or `{% %}` that is no valid HTML is named in a warning and not checked. To check the scripts of a page as well, set `html = true` in `[lint.javascript]`.",
          ],
        },
        "Biome has these rules on by default and rasp does not have them, so strict does not report what they find:",
        {
          list: [
            "For GraphQL: `noDuplicateArgumentNames`, `noDuplicateEnumValueNames`, `noDuplicateFieldDefinitionNames`, `noDuplicateFields`, `noDuplicateInputFieldNames`, `noDuplicateVariableNames`, `useDeprecatedReason`, `useGraphqlNamedOperations` and `useLoneAnonymousOperation`.",
            "For Vue: `noVueDataObjectDeclaration`, `noVueRefAsOperand`, `noVueVIfWithVFor`, `noVueVOnNumberValues`, `useScopedStyles`, `useVueConsistentVBindStyle`, `useVueConsistentVOnStyle`, `useVueHyphenatedAttributes`, `useVueMultiWordComponentNames`, `useVueNextTickPromise`, `useVueVForKey`, `useVueValidTemplateRoot`, `useVueValidVBind`, `useVueValidVCloak`, `useVueValidVElse`, `useVueValidVElseIf`, `useVueValidVFor`, `useVueValidVHtml`, `useVueValidVIf`, `useVueValidVOn`, `useVueValidVOnce`, `useVueValidVPre` and `useVueValidVText`.",
            "For Qwik: `noQwikUseVisibleTask`, `useImageSize`, `useQwikClasslist`, `useQwikLoaderLocation`, `useQwikMethodUsage` and `useQwikValidLexicalScope`.",
            "For React Native: `noReactNativeDeepImports`, `noReactNativeRawText` and `useReactNativePlatformComponents`.",
            "For Drizzle: `noDrizzleDeleteWithoutWhere` and `noDrizzleUpdateWithoutWhere`.",
            "For Playwright: `noPlaywrightMissingAwait` and `usePlaywrightValidDescribeCallback`.",
            "For Qwik and Solid: `noReactSpecificProps`.",
          ],
        },
        "[`rasp config migrate`](/docs/commands/config/#how-it-works) names every rule of a `biome.json` that rasp does not have. Three groups of findings differ as well: rasp follows `eslint-disable` comments, which Biome does not read, seven rules [report less in rasp](/docs/commands/config/#how-it-works), and rasp adds the rules that oxlint has on by default.",
        "Strict runs many more rules, so it takes longer: without a cache, `rasp lint` took 0.5 s instead of 0.2 s on hono and 5 s instead of 1.6 s on cal.diy, one of the largest projects we measured.",
      ],
    },
    {
      title: "Comments from Biome",
      blocks: [
        "`biome-ignore`, `biome-ignore-all`, `biome-ignore-start` and `biome-ignore-end` keep working in JavaScript and TypeScript. Each one silences the rule of rasp that stands for the named rule of Biome, in the lines that Biome reads it for:",
        {
          code: "// biome-ignore lint/suspicious/noDoubleEquals: null and undefined are the same here\nif (owner == null) return;",
          lang: "ts",
        },
        "As in Biome, a comment without a reason after the colon silences nothing. A comment that names a group, such as `lint/suspicious`, silences the rules of that group.",
      ],
    },
    {
      title: "Output and exit codes",
      blocks: [
        "Findings from the official tools print in rasp's format, grouped by file, with the source line underlined:",
        {
          code: "scripts/deploy.sh\n       2:9  error  -n doesn't work with unquoted arguments. Quote or use [[ ]].  shellcheck/SC2070\n         │  if [ -n $1 ]; then\n         │          ^^\n       2:9  warn   Double quote to prevent globbing and word splitting.  shellcheck/SC2086\n         │  if [ -n $1 ]; then\n         │          ^^\n\n✗ 1 error and 1 warning in 1 file\nChecked 2 files in 393ms",
        },
        "`--output-format concise` prints one line per finding. These lines come from a project with a Dockerfile and a README with two broken links:",
        {
          code: "Dockerfile:1:1: error [hadolint/DL3006] the base image has no tag\nREADME.md:3:5: error [links/missing-file] File not found. Check if file exists and path is correct: setup.md\nREADME.md:3:27: error [links/missing-fragment] Cannot find fragment: README.md#intro",
        },
        "With `--fix`, the summary says how many problems were fixed in how many files, and `--output-format json` has the number of problems as `fixesApplied` and the number of files as `filesFixed` in `summary`. A problem counts once, however many places of the file its fix changes. ruff's and oxlint's findings join the same report, with one summary and one timing line for every linter, even when one of them has all the files. To get ruff's or oxlint's own output, exactly as the standalone tool prints it, pass one of its display formats, such as `--output-format full` for ruff or `--format default` for oxlint, in a project where it is the only linter with files. The machine-readable formats, `json`, `sarif`, `junit`, `gitlab`, `github`, `concise`, `unix` and `pylint`, always print rasp's report.",
        "Each finding keeps its tool's severity: the tool's errors are rasp errors and its lower levels are rasp warnings. For Checkstyle, `violationSeverity` of the Maven plugin and `maxWarnings = 0` of the Gradle plugin turn warnings into errors. ShellCheck, hadolint, mago and RuboCop also count their `warning` level as an error, but in a script inside of another file, such as a makefile, ShellCheck's warnings stay warnings, PMD counts priorities 1 and 2 as errors, and actionlint, go vet, ktlint, buf and lychee findings are always errors.",
        {
          table: {
            head: ["Exit code", "Meaning"],
            rows: [
              [
                "`0`",
                "No errors. Warnings from the official tools do not fail the run.",
              ],
              [
                "`1`",
                "At least one linter found an error, or oxlint found more warnings than `--max-warnings` allows. The code is also `1` when `--fix`, `--fix-only`, `--diff` or `--add-noqa` would change a file that [rasp must leave alone](/docs/commands/check/#what-a-fix-leaves-alone); the run names it. `--exit-zero` turns all of these into `0`. In a project with JavaScript or TypeScript but no Python, a wrong option also ends with `1`, as in oxlint.",
              ],
              [
                "`2`",
                "A usage error, a file or folder rasp could not read, a SQL file that sqruff cannot parse, a managed tool that could not be installed, a config that could not be loaded, a Ruby file that could not be checked with all of its [RuboCop setup](/docs/configuration/#ruby), a `--diff` of a file that `--fix` would change and that is not Python, a file left unchecked, or checked without a part of the rules, because a tool or a built-in linter passed a [limit](/docs/configuration/#limits) or could not read the file, or a tool that ran and failed, for example `cargo clippy` when a build script fails, a RuboCop plugin that is not installed, a workflow or Dockerfile with a script that shellcheck could not check, or sqruff when it cannot parse a SQL file or crashes on it. rasp names the tool or the file and the reason, and still prints the findings of the other tools. With `--fix` the other tools still fix their files. A Python, JavaScript, TypeScript, SQL, Swift, Dart or Markdown file that is not UTF-8 text, or a PHP file in UTF-16, was not checked, so rasp names it and exits `2`, also with `--exit-zero`. So does a Python file that does not parse with `--fix-only`, `--diff`, `--add-noqa` or `--exit-zero`, which report nothing else about it. rasp also exits `2` when Java, the Dart SDK, `go` or `cargo` is missing, when the toolchain has no clippy, and when the project needs a Go or Rust version that you do not have. It names the program and how to install it, and counts the files as not checked. A linter that is turned off as a whole under `[rules]` is not run and may be missing. Go modules or crates that are not downloaded yet only skip those files: rasp warns, counts them and leaves the exit code to the other files.",
              ],
            ],
          },
        },
        "The exit code is the same when a program stops reading the output early, as in `| head` or `2>&1 | head`.",
        "A crash does not stop a run. When a tool inside rasp panics on a file, rasp starts again without that one file for that one tool, checks everything else, names the tool and the file, and exits `2`. For the rules of tflint, buf and go vet, which read a folder or a module at once, that is the whole folder or module. Findings in other files that depend on the file, such as those of import rules, can be missing until the crash is gone. A tool that crashes on ten files, or on one more file after twenty crashes in the same run, is stopped for the rest of the run, and the run is reported as incomplete. With `--statistics` and `--add-noqa`, and when rasp reads its input from a pipe, there is no second try: rasp names the file and ends with `2`. Set `RASP_CRASH_DETAILS=1` to see where it crashed.",
      ],
    },
    {
      title: "CI and git hooks",
      blocks: [
        "Inside GitHub Actions the official tools' findings become annotations without any flag. The built-in `lint` step of [rasp run](/docs/commands/run/) runs `rasp lint` and collects ruff's and oxlint's findings into the run's reports as `ruff/<code>` and `oxlint/<rule>`.",
        { code: "rasp lint --output-format github" },
        "The rasp action keeps the managed tools between runs; on another CI, cache the directory in `RASP_TOOLS_DIR`. A download that sends no data for 30 seconds is tried three times, then rasp names the tool and URL and exits 2 instead of holding the job. In a pre-commit hook, lint only what you commit:",
        {
          code: '[[hooks.pre-commit.commands]]\nname = "lint"\nrun = "rasp lint --fix {staged_files}"',
        },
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
              text: "Turn oxlint's correctness rules into errors and allow one rule.",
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
              text: "Also check that web links in Markdown resolve, and let go vet and clippy download modules, crates and Go toolchains. Without it, Go runs with `GOPROXY=off`, `GONOPROXY=none`, `GONOSUMDB=*` and `GOTOOLCHAIN=local`, cargo with `--offline` and rustup with `RUSTUP_AUTO_INSTALL=0`, so lint never reaches the network for them and uses the modules and crates that are already there. When a `go.mod` needs a newer Go and Go has downloaded that one before, rasp lets Go use it, as `go vet` does.",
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
        "Parity is exact by construction. ruff 0.17.7 and oxlint 1.98.0 are compiled in with their own command line parsers, and CI compares `rasp lint` with the real ruff and oxlint binaries flag by flag: byte for byte in the formats that keep the tool's own output, and finding by finding, by rule, file, line and column, in rasp's formats. The managed tools are the release binaries themselves, and CI checks that rasp reports the same findings at the same positions as each tool run on its own, on Linux, macOS and Windows.",
      ],
    },
    {
      title: "Limits and troubleshooting",
      blocks: [
        {
          list: [
            "`[rules]` levels apply to the official tools, sqruff and RuboCop's cops only. Configure ruff in `[lint.python]` and oxlint in `[lint.javascript]`.",
            "`--fix` applies every fix a tool offers and rasp's own fixes of Dart files, including fixes for rules you set to `off` in `[rules]`. Only the removal of unused local values of Terraform stops when its rule is off. A Dart rule that is off in `analysis_options.yaml` changes nothing. A tool that is turned off as a whole does not run at all.",
            'If a tool cannot run, rasp still lints with the others and prints their findings, then prints `rasp: shellcheck failed: ...` or the like for the broken tool and exits `2`. Java linting with a rules file that needs the official Checkstyle or PMD needs a working `java`, the full set of Dart rules the Dart SDK, Go linting `go` and Rust linting `cargo`. When one is missing, or is a stub such as the macOS `/usr/bin/java` without a JDK, the run is incomplete and exits `2`: `✗ incomplete: Java is not installed`, with `Java is not installed, so checkstyle did not lint 3 files; install a JDK or set JAVA_HOME or RASP_JAVA` on stderr. To go without a linter, turn it off, for everything or per folder, for example `ktlint = "off"` under `[rules]` or in `[[overrides]]`: `checkstyle` or `pmd`, `ktlint`, `dart`, `rubocop`, `govet`, `clippy`, `links` for lychee, or the name of any other tool. Alone, `clippy` also stands for `rustc` and `cargo`, and `govet` for `gomod`; once a level asks for one of them or for one of their rules, the tool runs and only what is set to `off` by name is left out. A script that ShellCheck is off for is still read when another script sources it, and no finding in it is reported. A tool that is off for some files keeps its own levels for the others. `shellcheck`, or `"actionlint/shellcheck"` alone, also keeps rasp from calling ShellCheck on the scripts of a workflow. rasp then counts its files as left out on purpose. A level other than `off` for one rule of the tool, such as `"ktlint/standard/indent" = "warn"`, asks for the tool again. rasp says nothing about a tool that no file needs.',
            "A JavaScript or TypeScript file whose brackets, functions, calls, tags or groups in regular expressions are nested more than 20,000 levels deep is not linted. It gets the error `nested more than 20000 levels deep, too deep to lint`, and the other files are linted as usual. The exit code is `2`, because the file was not checked. The same goes for a file with a `switch` of more than 10,000 cases, or with many `switch` statements that are as large together, counted by the squares of their cases. In a `.vue`, `.svelte` or `.astro` file only the script itself is left out. Python files have the same limit at 10,000 levels, which is deeper than Python itself can compile, and exit code `1`.",
            "`rasp lint` uses the number of threads given with `--threads`, else `RAYON_NUM_THREADS`, else one for each core, and never more than 64.",
            "Under a memory limit (`ulimit -v`, `ulimit -d` or strict overcommit on Linux), rasp starts fewer threads. When not even one 64 MiB stack fits, it uses a smaller stack and lowers the nesting limits to match. A file past a lowered limit is named as nested too deep `under this memory limit`, rasp exits 2, and no result of that run is cached. A file that nests in a way the limit does not count, such as a very long chain of conditional expressions, can still stop rasp there with a stack overflow and a non-zero exit code.",
            "`go vet` runs per module and a package that does not compile is a `govet/compile` finding at its position, next to the findings of the other packages. So is an import that no download can bring. A package that go cannot load, for example because files for `go:embed` are not built yet, does not stop the others: its files are counted as skipped with the reason. A `go.mod` without packages has nothing to vet. Go files outside a module, files that go leaves out of the build, for example by their build constraints, and the files of a package that go cannot load get the checks of go vet that need no types. They are counted as skipped as well, because the other checks did not run. When only the tests of a package do not parse or cannot be loaded, the rest of the package still gets all of `go vet`. An error in a package outside the folder that rasp lints counts only when a linted file needs that package. When `go mod tidy`, which ignores `go.work`, cannot find another module of the workspace, rasp does not judge whether that module is tidy. A Terraform file that does not parse is a `tflint/error` finding at its position, and the other modules are still linted.",
            "When Checkstyle or PMD crashes or does not finish on one Java file, rasp names that file, reports what they find in all others and exits `2`. A batch that runs out of time is linted again one file at a time. When a run over several files fails and a plain class fails too, rasp reports that once instead of trying every file.",
            "When a project needs an installed RuboCop and a plugin of it does not load, RuboCop runs without it, and rasp prints the findings of the other cops, names the plugin and what was not checked, and exits `2`: `rubocop could not lint .rubocop.yml: rubocop-rails did not load, so 214 files were not checked by its cops or by ...`, with the `gem install` command that adds it, or under `bundle exec` the gems to add to the Gemfile. `--fix` then applies the corrections of the cops that ran. When the missing gem holds the project's shared style, or is one rasp does not know, only the syntax of these files is checked and `--fix` leaves them, because every other finding could be wrong. A syntax error is then a warning, because the gem may exclude that file, and when the project names no Ruby version, only code that no Ruby version accepts is reported. It also leaves them when the config sets cops of a plugin that it does not list, because RuboCop itself refuses that config. A Ruby file that RuboCop excludes, by its config or by its own defaults such as `tmp/`, is counted as skipped.",
            "`dart analyze` runs per package, so Dart files outside a folder with `pubspec.yaml` are analyzed on their own. Hidden files and folders of a package are left out, as `dart analyze` does, unless you name them. Problems in `pubspec.yaml` and `analysis_options.yaml` are reported too. An `analysis_options.yaml` that Dart cannot read is an error, because its rules do not apply. A Dart file that is not UTF-8 is named as unchecked, because Dart reports nothing for it. When one run goes past the time or memory of `[limits]`, rasp splits it into smaller runs, down to a single file, and names a file that still does not fit. After 8 runs in a row that do not fit it stops and names the packages and files that are left. A folder whose `analysis_options.yaml` turns on analyzer plugins is not split and has a run of its own, because Dart reports the findings of a plugin for only one folder per run; raise `timeout` or `memory` in `[limits]` when such a folder does not fit. `cargo clippy` needs a package, so Rust files outside one, files that no target of the package compiles, and packages that their workspace does not list are counted as skipped. When a denied lint or an error stops a crate, the files that clippy did not reach are counted too. A file that is only read with `include_str!` is counted as well. Firmware for a target without `std`, such as `thumbv7em-none-eabi`, cannot build test code, so rasp lints everything else, counts the files that only tests use and says when test code was left out. A workspace that cargo cannot load, for example because one member has no target, is a failure that names the member. Firmware whose tests cannot be built for its target is linted without them. With `--fix` rasp tries the fixes of clippy in place and keeps them only when the crate still compiles. When a run is killed before that check has ended, the next `rasp lint --fix` takes the unconfirmed fixes out again and names the files; `rasp lint` alone names them and exits `2`.",
            "Without a Dart SDK, rasp checks Dart files itself with 130 rules that need only the files of the project, such as `unnecessary_new` or `curly_braces_in_flow_control_structures`, and counts the run as incomplete with exit code `2`, because the rules that need types did not run. It runs the rules that `analysis_options.yaml` turns on, and knows the lists of `package:lints`, `package:flutter_lints`, `package:very_good_analysis` and ten other lint packages without `pub get`, for the version that `pubspec.lock` or `pubspec.yaml` asks for. It names the rules that it could not check everywhere. That happens when a package is not installed, where `dart pub get` helps, and when a rule depends on a class, a `typedef` or a value in another file of the same project, where only the Dart SDK helps. A `typedef` of `bool`, `void` or `Null` in another file is the exception: `avoid_positional_boolean_parameters` and `prefer_void_to_null` do not see it and are not named. Type errors and rules that need types are not reported then. `--fix` then fixes the findings of 60 of these rules itself, with the edits of `dart fix`, and leaves a finding alone when the right fix depends on a type or a file that rasp does not know. The other rules are only reported. [The list of the rules with a fix](https://github.com/pulkitxm/rasp/blob/main/crates/rasp-dart/PARITY.md#fixes) names them.",
            "Files that lint selects but no tool read are counted: `Skipped 2 files: 1 not UTF-8 text, 1 left out of the Go build here` in the text output, and one entry with `path` and `reason` for each in the `skipped` list of `--output-format json`. When ruff leaves out a folder that the other linters read, the summary says so, as in `dist (only its Python files)`. Installed Python packages, the folders named `site-packages`, are left out for every linter unless you name one. The summary `Checked N files` leaves them out. When nothing was left to check, rasp says `no file was checked` instead of `no problems`. A `.sql` file that sqruff cannot parse in the dialect of its config is no such file: rasp names it, lists it in `failed` and ends with exit code 2. Set `dialect` under `[sql]` in `rasp.toml` when rasp chose the wrong one. A file that is not UTF-8 text and that its linter cannot read is counted, named and ends the run with exit code 2 as well.",
            "A shell script whose data flow is too large for ShellCheck within `[limits]` is linted again without the data flow analysis. Its other findings are reported, and rasp names the script and the rules that were left out. Raise `limits.memory` or split the script to check those too. `# shellcheck extended-analysis=false` at the top of the script avoids the second run as well, but SC2086 and SC2223 then also report variables that need no quotes. A script inside a workflow or a Dockerfile gets the same second run. When ShellCheck takes too much for it there too, rasp still checks the rest of that file, names the script by its line and exits `2`.",
            "Java tools run on the serial garbage collector, which needs less than half the memory. When `JAVA_TOOL_OPTIONS`, `JDK_JAVA_OPTIONS` or `_JAVA_OPTIONS` picks another collector, rasp leaves it in place.",
            "A C or C++ file that does not compile alone, such as a header that relies on its includer or an `.h++` or `.cuh` file, is read through a file of the project that includes it. The `.clang-tidy` file of the included file applies either way. An `.h++` or `.cuh` file that no file includes and that does not compile alone, or that needs a header that is not found, is counted as skipped with the first compile error; one that does not compile in the file that includes it either is named as unchecked. Any other file keeps its compile errors as findings. When CUDA is not installed, `.cu` and `.cuh` files that do not compile are counted as skipped, without their compile errors. `.inl` and `.ipp` files are linted only as part of the files that include them. C and C++ sources in UTF-16 are read as UTF-8 copies. When clang-tidy crashes inside one check, rasp runs the other checks and names the one it left out.",
            "A file that `compile_commands.json` does not list takes the flags of the listed file most like it, as in clang-tidy itself, and flags that only another compiler knows are left out. When it does not compile with those flags but does without a command, and no other file includes it, rasp reads it without one. When the database cannot be read, has no command that fits, or names a build folder that is not there, rasp reads the files without a command and names the database. A file that does not compile that way is named as unchecked, and the run exits `2`.",
            "`__TIME__` and `__DATE__` in a C or C++ file are those of 1 January 1970, so a message that shows them is the same in every run. Set `SOURCE_DATE_EPOCH` for another moment.",
            "A Protobuf file outside a `buf.yaml` may import a file from another source root of the project, for example another Maven module. rasp finds that file and lints with both. An import that is nowhere in the project is an error, or, next to a Maven, Gradle or sbt build that may add it, makes rasp count the file as skipped; what is certainly wrong in it is still reported. A file whose import could be any of several files is named as unchecked too, with the line; a `buf.yaml` settles which one is meant. Files of different folders that declare the same name are linted apart, because projects often keep copies of a file, so rules that compare files see one group at a time and the repeated name is not reported; a file that imports two of them is named as unchecked. The same name declared twice in one folder and package is an error. A file that needs a file with an error is checked once that error is fixed, and is counted as skipped until then. When rasp cannot read a whole module, for example because its `buf.yaml` is broken, it names the folder of the module.",
            "Type-aware rules, such as `typescript/prefer-find`, are not built in: they need the npm package `oxlint-tsgolint` or `tsrs` in the project. When `type_aware` is on and neither is installed, every other rule still runs. rasp says how many rules were left out, names them with the package to add, and exits `2`.",
            "The first run that meets a managed language downloads its tool. [Downloads and offline use](/docs/languages/#how-tools-are-installed) explains retries, `RASP_OFFLINE=1` and what fails without a network.",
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
