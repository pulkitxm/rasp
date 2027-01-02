import type { CommandGuide } from "../commands";

const guide: CommandGuide = {
  group: "Search and count",
  lead: "`rasp loc` counts the lines of your project: how many files there are in each language, and how many lines are code, comments or blank. It replaces tokei and takes the same options.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "rasp reads the folders you name, or the current one. It knows the language of a file by its name or its first line. A line with any code on it counts as code, a line with only a comment as a comment, and an empty line as blank. A binary file, such as a compiled `.mo` catalog, is not counted.",
        "Code inside another language, such as a script in HTML or TypeScript in Markdown, is listed below the language around it. `--compact` hides these lines.",
        "Files named in `.gitignore`, `.ignore`, `.tokeignore` or [`.raspignore`](/docs/raspignore/) are not counted, also when that file is in a folder above. Hidden files are counted only with `--hidden`.",
      ],
    },
    {
      title: "When to use it",
      blocks: [
        {
          list: [
            "To see how big a project is and which languages it is made of.",
            "To track code size over time in CI, using `--output json` and comparing runs.",
            "To feed per-file counts to another tool with `--streaming json`.",
          ],
        },
        "It does not measure complexity or find duplicated code. Use it for size, not quality.",
      ],
    },
    {
      title: "Options",
      blocks: [
        { h3: "Choosing files" },
        {
          options: [
            {
              flag: "[input]...",
              text: "Files or directories to count.",
              default: "the current directory",
            },
            {
              flag: "-e, --exclude <EXCLUDE>",
              text: "Skip files and directories that match a gitignore-style pattern. Repeat it for more patterns.",
            },
            {
              flag: "-t, --types <TYPES>",
              text: "Only count these languages, separated by commas, such as `-t TypeScript,Python`. Names are the ones `--languages` prints, in any case. Another name gets a warning and counts nothing.",
            },
            {
              flag: "--hidden",
              text: "Count hidden files and directories too.",
            },
            {
              flag: "--no-ignore",
              text: "Ignore no files at all. Implies the three flags below.",
            },
            {
              flag: "--no-ignore-parent",
              text: "Do not read ignore files from parent directories.",
            },
            {
              flag: "--no-ignore-dot",
              text: "Do not read `.ignore`, `.raspignore` and `.tokeignore` files.",
            },
            {
              flag: "--no-ignore-vcs",
              text: "Do not read `.gitignore` and other version control ignore files.",
            },
          ],
        },
        { h3: "Shaping the output" },
        {
          options: [
            {
              flag: "-f, --files",
              text: "List every file under its language with its own counts.",
            },
            {
              flag: "-s, --sort <SORT>",
              text: "Sort languages by `files`, `lines`, `blanks`, `code` or `comments`, largest first.",
            },
            {
              flag: "-r, --rsort <RSORT>",
              text: "Sort by the same columns, smallest first.",
            },
            {
              flag: "-C, --compact",
              text: "Do not print the embedded languages under each language.",
            },
            {
              flag: "-n, --num-format <NUM_FORMAT>",
              text: "Print numbers as `plain` (1234), `commas` (1,234), `dots` (1.234) or `underscores` (1_234). Not allowed with `--output`.",
              default: "`plain`",
            },
            {
              flag: "-c, --columns <COLUMNS>",
              text: "Set the width of the terminal table. Widths below the smallest one that fits are raised to it, as in tokei, and widths above 10,000 are lowered to that.",
            },
            {
              flag: "-v, --verbose",
              text: "Repeat to log more. Once prints every unknown file extension.",
            },
          ],
        },
        { h3: "Machine output" },
        {
          options: [
            {
              flag: "-o, --output <OUTPUT>",
              text: "Print the whole result as `json` or `yaml` instead of a table.",
            },
            {
              flag: "--streaming <STREAMING>",
              text: "Print one record per file as it is counted, as `simple` columns or `json` lines. Use it for very large trees or to pipe into other tools.",
            },
            {
              flag: "-i, --input <file_input>",
              text: "Load a result saved with `--output`, from a path or from `stdin`, and add it to this run.",
            },
            {
              flag: "-l, --languages",
              text: "Print every supported language with its extensions, then exit.",
            },
          ],
        },
      ],
    },
    {
      title: "Configuration",
      blocks: [
        "Settings go in a `[loc]` table in `rasp.toml`. Options on the command line win over it:",
        {
          code: '[loc]\nexclude = ["vendor", "*.generated.ts"]\ntypes = ["TypeScript", "Python", "Rust"]\nsort = "code"\nhidden = false\ntreat_doc_strings_as_comments = true',
        },
        {
          defs: [
            [
              "`exclude`",
              "Patterns to skip, like `--exclude`. Added to the ones you pass on the command line.",
            ],
            ["`types`", "Languages to count, like `--types`."],
            [
              "`sort`",
              "Default sort column: `files`, `lines`, `blanks`, `code` or `comments`.",
            ],
            ["`hidden`", "Count hidden files, like `--hidden`."],
            ["`columns`", "Table width, like `--columns`."],
            [
              "`no_ignore`, `no_ignore_parent`, `no_ignore_dot`, `no_ignore_vcs`",
              "The same as the matching flags.",
            ],
            [
              "`treat_doc_strings_as_comments`",
              "Count documentation strings as comments instead of code, as tokei does with the same key.",
            ],
          ],
        },
      ],
    },
    {
      title: "Output and exit codes",
      blocks: [
        "The default output is a table with one row per language and a total. In a small project with one TypeScript file, one Python file and a README it looks like this:",
        {
          code: "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━\n Language              Files        Lines         Code     Comments       Blanks\n━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━\n Markdown                  1            7            0            5            2\n Python                    1            4            3            1            0\n TypeScript                1            6            4            1            1\n━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━\n Total                     3           17            7            7            3\n━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━\nCounted 3 files in 4ms",
        },
        "The last line is for people: it goes to stderr, and only when that is a terminal. `--output` and `--streaming` never print it.",
        "`--output json` prints an object keyed by language. Each value has `code`, `comments`, `blanks`, a `reports` array with one entry per file, and `children` for embedded languages. A `Total` key sums them all.",
        "The exit code is `0` on success. A path that does not exist prints `Error: 'nope' not found.` and exits `1`. An unknown flag, a bad value or a mistake in `[loc]` exits `2`.",
      ],
    },
    {
      title: "Recipes",
      blocks: [
        {
          recipes: [
            { command: "rasp loc", text: "Count the whole project." },
            {
              command: "rasp loc src -f -s code",
              text: "List every file under `src`, biggest languages first.",
            },
            {
              command: "rasp loc -t TypeScript,Python -C",
              text: "Count only TypeScript and Python, without embedded code.",
            },
            {
              command: "rasp loc -e tests -e '*.snap'",
              text: "Leave tests and snapshots out of the count.",
            },
            {
              command: "rasp loc -o json > loc.json",
              text: "Save the counts as JSON for a CI artifact or a later comparison.",
            },
            {
              command:
                "rasp loc --streaming json | jq -s 'sort_by(.stats.stats.code) | reverse | .[0:10] | map(.stats.name)'",
              text: "Stream one JSON line per file and print the ten files with the most code.",
            },
            {
              command: "rasp loc -n commas",
              text: "Print large numbers with thousands separators.",
            },
          ],
        },
      ],
    },
    {
      title: "What it replaces",
      blocks: [
        "`rasp loc` replaces tokei 15. It has every option and every language of tokei and prints the same table, so scripts that call tokei work with `rasp loc`. Tests compare both on the same files.",
        "Three things are different: `.raspignore` and `[loc]` in `rasp.toml` count too, a language in `--types` that does not exist gets a warning, and on Windows file names have `/`.",
        "Settings in a `tokei.toml` or `.tokeirc` still work, and `[loc]` wins over them. Move them into `[loc]` to have all settings in one place: the keys have the same names.",
      ],
    },
  ],
  related: [
    { href: "/docs/commands/grep/", label: "rasp grep" },
    { href: "/docs/commands/files/", label: "rasp files" },
    { href: "/docs/raspignore/", label: ".raspignore" },
    { href: "/docs/configuration/", label: "Configuration" },
  ],
};

export default guide;
