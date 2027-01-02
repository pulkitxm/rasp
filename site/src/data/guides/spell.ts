import type { CommandGuide } from "../commands";
import spellPretty from "../../../../tests/fixtures/docs/spell-pretty/output.txt?raw";
import spellCompact from "../../../../tests/fixtures/docs/spell-compact/output.txt?raw";

const verb = ["recie", "ve"].join("");

const guide: CommandGuide = {
  group: "Check and fix",
  lead: "`rasp spell` finds misspelled words in code, comments, strings and docs. It is fast enough to run on every commit and quiet enough to trust: it only flags known misspellings, not every word it does not recognize. It replaces typos and codespell, with the dictionary and rules of typos compiled into rasp.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "rasp starts from the same walk as [rasp check](/docs/commands/check/): everything git would track, minus `.gitignore`, `.raspignore` and `files.exclude` in `rasp.toml`, minus binary and encrypted files. It then applies typos' file policy, so hidden files such as `.github/` are skipped unless a `!` pattern in `.gitignore` brings them back, and the keys for ignored files under `[spell]` decide which ignore files count. Each file is split into words, and identifiers are split too, so `" +
          verb +
          "Order` is read as two words. Every word is looked up in typos' list of known misspellings for English.",
        "A word in that list is reported with its correction. When there are several, rasp lists them and leaves the choice to you. When there is exactly one, `--fix` can write it, but only where a wrong guess cannot break anything: a plain word in a paragraph of Markdown, or in a comment that has its line for itself, in a language whose comments rasp reads.",
        "`--fix` never renames anything. A misspelling in a name, string, key, heading, table, link, code block or commented-out code is still reported, with the reason in brackets, such as `(not fixed: part of code)`. The same goes for a word that the file also uses in its code, and for the text of a Markdown file with template tags or formulas outside its code blocks. Plain text files, reStructuredText, AsciiDoc and MDX are only reported. A name is used in other places too, so rename it with your editor. A line that does not read as an English sentence stays as it is, because many correct words of other languages look like English mistakes. So does a word that the file spells the same way three times or more and never in the right way, and a correction that changes more than a few letters.",
        "Because typos only knows common misspellings, it does not flag names, jargon or words in other languages. You do not need to maintain an allow list of project words.",
        "It checks every file typos would, whatever its size, up to 64 MiB. A larger file is skipped with one warning that names its size and the limit. A source file with a NUL byte cannot be read as text, so it is counted as skipped, unless you name the file. The [max-file-size](/docs/rules/max-file-size/) budget of `rasp check` does not apply.",
      ],
    },
    {
      title: "When to use it",
      blocks: [
        {
          list: [
            "In CI or a pre-commit hook, to stop typos in identifiers, user-facing strings and docs before they spread.",
            "Once over an old codebase with `--fix`, to clean up its comments and docs in one pass.",
          ],
        },
        "It is not a grammar or prose checker, and it does not learn your vocabulary. For words typos does not know, it says nothing.",
      ],
    },
    {
      title: "Options",
      blocks: [
        "`rasp spell` takes the same options as [rasp check](/docs/commands/check/).",
        { h3: "Choosing files" },
        {
          options: [
            {
              flag: "[PATHS]...",
              text: "Files or directories to check.",
              default: "the project root",
            },
            {
              flag: "--staged",
              text: "Only check files staged in git. One that is missing from the disk is named in a warning. Git LFS pointers are left out and named in a warning.",
            },
            {
              flag: "--changed [<REF>]",
              text: "Only check files changed since `REF`, plus untracked files.",
              default: "`HEAD`",
            },
            {
              flag: "--affected [<REF>]",
              text: "Only check the workspace packages changed since `REF` and the packages that depend on them.",
              default: "`HEAD`",
            },
            {
              flag: "--config <CONFIG>",
              text: "Use this `rasp.toml` instead of the one found from the current directory.",
            },
          ],
        },
        { h3: "Fixing and output" },
        {
          options: [
            {
              flag: "--fix",
              text: "Replace the misspellings in comments and prose that have exactly one correction. Names, strings and code are reported only. It does not touch [the files a fix leaves alone](/docs/commands/check/#what-a-fix-leaves-alone).",
            },
            {
              flag: "--format <FORMAT>",
              text: "`pretty`, `compact`, `json`, `sarif`, `github`, `junit` or `gitlab`.",
              default: "`pretty`, or `github` inside GitHub Actions",
            },
            {
              flag: "--deny-warnings",
              text: 'Exit `1` on warnings too, for when you set `typos` to `"warn"`.',
            },
            {
              flag: "--strict",
              text: "Exit `2` when a file that should have been checked was not. Also `strict = true` under `[spell]`, or `RASP_STRICT=1`.",
            },
            {
              flag: "-q, --quiet",
              text: "Print only the problem count, without findings or the timing line. `json`, `sarif`, `junit` and `gitlab` print in full, and `github` keeps its annotations.",
            },
            {
              flag: "--rule <ID>",
              text: "Accepted for symmetry with `rasp check`. The only rule here is `typos`; an id rasp does not know exits `2` with `unknown rule`, as in `rasp check`.",
            },
          ],
        },
      ],
    },
    {
      title: "Configuration",
      blocks: [
        { h3: "The [spell] table" },
        {
          title: "rasp.toml",
          lang: "toml",
          code: '[spell]\nlocale = "en-us"\nwords = ["mosaique"]\nidentifiers = ["ORD3R"]\nexclude = ["vendor/", "*.csv"]\nignore_patterns = ["sku-[a-z0-9]+"]\n\n[spell.corrections]\nwhitelist = "allowlist"\n\n[spell.types.po]\nfiles = ["*.po"]\ncheck_text = false',
        },
        {
          defs: [
            [
              "`locale`",
              '`"en"` accepts every English spelling (the default). `"en-us"`, `"en-gb"`, `"en-ca"` and `"en-au"` accept one of them.',
            ],
            ["`words`", "Words that are right in this project."],
            [
              "`identifiers`",
              "Whole names that are right, such as `ORD3R`, without accepting their parts elsewhere.",
            ],
            [
              "`corrections`, `identifier_corrections`",
              "A word or name and what it should be. An empty text forbids it without a suggestion.",
            ],
            ["`exclude`", "Globs that only `rasp spell` skips."],
            [
              "`ignore_patterns`, `ignore_word_patterns`, `ignore_identifier_patterns`",
              "Regular expressions for text, words and names to leave out.",
            ],
            [
              "`check_text`, `check_file_names`, `check_binary`",
              "What is checked: the text of files, their names, and binary files. The first two are on.",
            ],
            [
              "`unicode`",
              "`false` ends a word at the first letter outside ASCII.",
            ],
            [
              "`hidden`, `no_ignore`, `no_ignore_vcs`, `no_ignore_dot`, `no_ignore_parent`",
              "Check hidden files, and files that ignore files leave out. They mean the same as under `[loc]`.",
            ],
            [
              "`[spell.types.<name>]`",
              "Settings for one type of file, such as `py` or `md`. `files` adds globs to a type or defines a new one. It takes every key above except `exclude` and those for hidden and ignored files.",
            ],
          ],
        },
        "The table of a nested `rasp.toml` adds its lists to the ones above it, for the files in its folder.",
        { h3: "Level and exceptions" },
        "Findings use the rule id `typos` and are errors by default. Change the level in `[rules]`, and turn it off for some files with `[[overrides]]`:",
        {
          code: '[rules]\ntypos = "warn"\n\n[[overrides]]\nfiles = ["docs/**", "fixtures/**"]\nrules = { typos = "off" }',
        },
        {
          defs: [
            [
              "`[rules] typos`",
              '`"error"` (the default), `"warn"` or `"off"`.',
            ],
            [
              "`[[overrides]]`",
              "`files` is a list of globs and `rules` sets `typos` for the matching files. Later overrides win.",
            ],
            [
              "`[files] exclude`",
              "Globs that `rasp check`, `rasp fmt` and `rasp spell` skip. See [Configuration](/docs/configuration/).",
            ],
          ],
        },
        "To keep one line as it is, add a `rasp-ignore typos` comment on it, or `rasp-ignore-next-line typos` on the line above.",
        { h3: "Moving from typos" },
        "`rasp config migrate --remove-sources` moves a typos config into `[spell]` and checks that the findings stay the same. Until the table is there, rasp follows `_typos.toml`, `typos.toml`, `.typos.toml`, `[tool.typos]` in `pyproject.toml` or the `typos` metadata in `Cargo.toml`. `strict` alone does not count as a spelling setting. Once there is one, the typos config is no longer read and a warning says so.",
        "rasp follows typos' file policy too, so hidden files and lock or certificate files are skipped and misspelled file names are reported.",
      ],
    },
    {
      title: "Output and exit codes",
      blocks: [
        "The default output groups findings by file and points at the word:",
        {
          code: spellPretty,
        },
        "`--format compact` prints one line per finding, for scripts and editors:",
        {
          code: spellCompact,
        },
        "`--format json` prints a summary and a `diagnostics` array with `rule`, `severity`, `path`, `line`, `column`, `end_line`, `end_column`, `message`, `source` and `fixable` for each finding. `sarif`, `junit` and `gitlab` write the reports CI systems read.",
        "A translation is not held against English: a locale file that `rasp i18n` knows, such as `locales/de.json`, `locale/fr/LC_MESSAGES/django.po` or one that `paths` under `[i18n]` names, is left out when its language is not English. `Cargo.toml` and `pyproject.toml` are left out as in typos, because they can hold its settings.",
        "Files that were left out are counted by reason, for example `Skipped 3 files: 2 binary, 1 lock file`, and `--format json` lists each in `skipped` with its `path` and `reason`, and with `byDesign: true` when it was left out on purpose. They do not change the exit code unless the run is strict: with `--strict`, `strict = true` under `[spell]` in `rasp.toml` or `RASP_STRICT=1`, a file that should have been checked and was not makes the run exit 2.",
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
                "At least one error, or a warning with `--deny-warnings`. With `--fix`, also a misspelling in a file that a fix [must leave alone](/docs/commands/check/#what-a-fix-leaves-alone).",
              ],
              [
                "`2`",
                "rasp could not run, for example because `rasp.toml` is invalid or the system refuses the threads rasp needs, or could not read a file or folder. It names each one and still checks the rest. The same goes for a file on which a tool crashed.",
              ],
            ],
          },
        },
        "The exit code is the same when a program stops reading the output early, as in `| head` or `2>&1 | head`.",
      ],
    },
    {
      title: "Changelog",
      blocks: [
        "`rasp spell` finds the same words as before. What changed after 0.1.6 is which of them `--fix` corrects. The others are reported with the reason.",
        {
          table: {
            head: ["Text", "Before", "Now"],
            rows: [
              [
                "`They " + verb + " the text here.` in a paragraph of Markdown",
                "Corrected.",
                "Corrected.",
              ],
              [
                "`let " + verb + " = 1;` in TypeScript",
                "The variable was renamed in this file only.",
                "Reported with `(not fixed: part of code)`.",
              ],
              [
                "`// they " + verb + " the text here` in the same file",
                "Corrected.",
                "Reported with `(not fixed: it may be a name)`, because the code uses the word. Corrected in a file whose code does not.",
              ],
              [
                '`print("' +
                  verb +
                  '")` in Python, `key: ' +
                  verb +
                  "` in YAML",
                "The string was changed.",
                "Reported with `(not fixed: part of a value)`.",
              ],
              [
                "`# " + verb + "` as a Markdown heading",
                "Corrected, which broke links to the heading.",
                "Reported with `(not fixed: not in a plain paragraph)`.",
              ],
              [
                "`They " + verb + " the text here.` in a `.txt` file",
                "Corrected.",
                "Reported with `(not fixed: rasp does not know this format)`.",
              ],
              [
                "`mmaped`",
                "Corrected to `mapped`, though `mmapped` was meant.",
                "Reported with `(not fixed: it may be a name)`.",
              ],
            ],
          },
        },
      ],
    },
    {
      title: "CI and git hooks",
      blocks: [
        "Inside GitHub Actions the format switches to `github` on its own, so findings show up as annotations on the pull request. `spell` is also a built-in step for [pipelines](/docs/pipelines/).",
        { code: '[pipelines.ci]\ntasks = ["check", "fmt", "lint", "spell"]' },
        "In a pre-commit hook, check only what you commit:",
        {
          code: '[[hooks.pre-commit.commands]]\nname = "spell"\nrun = "rasp spell --staged"',
        },
      ],
    },
    {
      title: "Recipes",
      blocks: [
        {
          recipes: [
            { command: "rasp spell", text: "Check the whole project." },
            {
              command: "rasp spell --fix",
              text: "Fix the misspellings in comments and prose that have a single correction.",
            },
            {
              command: "rasp spell docs README.md",
              text: "Check only the docs.",
            },
            {
              command: "rasp spell --changed main --format github",
              text: "Check the files changed since `main` and print GitHub annotations.",
            },
            {
              command: "rasp spell --format json > spelling.json",
              text: "Save the findings as JSON.",
            },
          ],
        },
      ],
    },
    {
      title: "What it replaces",
      blocks: [
        "`rasp spell` replaces typos and codespell. It uses the dictionary of typos-cli 1.53 and splits text into words by the same rules, so its findings are the ones `typos` reports, at the same lines and columns. Tests in CI compare both. `rasp hooks migrate` turns typos and codespell hooks into `rasp spell`.",
      ],
    },
    {
      title: "Limits and troubleshooting",
      blocks: [
        {
          list: [
            "codespell config files are not read. Move their words into `[spell]`, or use `[rules]`, `[[overrides]]`, `files.exclude` and `rasp-ignore` comments.",
            "Only English is checked.",
            "A misspelling with several corrections is reported but never fixed. Pick the right word by hand.",
            "Generated files and vendored code are often full of misspellings you do not own. Exclude them in `.raspignore` or `files.exclude`.",
          ],
        },
      ],
    },
  ],
  related: [
    { href: "/docs/commands/check/", label: "rasp check" },
    { href: "/docs/commands/lint/", label: "rasp lint" },
    { href: "/docs/configuration/", label: "Configuration" },
    { href: "/docs/hooks/", label: "Git hooks" },
  ],
};

export default guide;
