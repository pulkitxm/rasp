import type { CommandGuide } from "../commands";

const guide: CommandGuide = {
  group: "Setup",
  lead: "`rasp config migrate` reads the settings of the tools that rasp replaces, such as Prettier, ESLint and knip, and writes them to `rasp.toml`. It lists every setting it read, names the ones it could not import and why, and can delete each old config once everything in it was imported.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "Run it in three steps. Each one is safe to repeat:",
        {
          steps: [
            "`rasp config migrate --dry-run` prints the changes as a diff and writes nothing.",
            "`rasp config migrate` writes them, and keeps the old configs.",
            "`rasp config migrate --remove-sources` also deletes each old config of which every setting was imported.",
          ],
        },
        "rasp works on the top folder of the git repository you run it in. Configs in folders below it are not imported, and the output names those of ESLint, Black, isort and Flake8.",
        { h3: "Where the settings go" },
        {
          table: {
            head: ["Tool", "Read from", "Written to"],
            rows: [
              [
                "Prettier",
                "`.prettierrc` in JSON, YAML, TOML or JavaScript, `prettier.config.*`, `prettier` in `package.json`, and `.prettierignore`",
                "`[fmt]`",
              ],
              [
                "Biome",
                "`biome.json` or `biome.jsonc`",
                "`[fmt]`, `[lint.javascript]` and `[rules]`",
              ],
              [
                "ESLint",
                "`.eslintrc.json`, `.eslintrc.yaml`, `.eslintrc.yml`, `.eslintrc`, `eslintConfig` in `package.json`, and `eslint.config.*` with Node",
                "`[lint.javascript]`",
              ],
              [
                "oxlint",
                "`.oxlintrc.json` or `.oxlintrc.jsonc`",
                "`[lint.javascript]`",
              ],
              [
                "typos",
                "`_typos.toml`, `typos.toml`, `.typos.toml`, or its table in `Cargo.toml` or `pyproject.toml`",
                "`[spell]`",
              ],
              [
                "knip, or depcheck when there is no knip config",
                "`knip.json` and the other knip configs, `.depcheckrc`, or `knip` or `depcheck` in `package.json`",
                "`[deadcode]`",
              ],
              [
                "actionlint",
                "`.github/actionlint.yaml` or `.github/actionlint.yml`",
                "`[lint.actions]`",
              ],
              [
                "swift-format",
                "`.swift-format`",
                "`[fmt.swift]`, and the rules that only report to `[rules]`",
              ],
              [
                "Black",
                "`[tool.black]` in `pyproject.toml`",
                "ruff's config, not `rasp.toml`",
              ],
              [
                "isort",
                "`.isort.cfg`, `[tool.isort]` in `pyproject.toml`, or `[isort]` in `setup.cfg` or `tox.ini`",
                "ruff's config, not `rasp.toml`",
              ],
              [
                "Flake8",
                "`.flake8`, `[flake8]` in `setup.cfg` or `tox.ini`, or `[tool.flake8]` in `pyproject.toml`",
                "ruff's config, not `rasp.toml`",
              ],
            ],
          },
        },
        "Git hooks have a command of their own: [rasp hooks migrate](/docs/commands/hooks/). The configs of other linters and formatters, such as `.rubocop.yml`, `rustfmt.toml` and `.clang-format`, have no table in `rasp.toml` yet. rasp goes on reading those files, so keep them.",
        { h3: "How rasp proves a move" },
        "For every table that it writes to `rasp.toml`, rasp runs the command that reads it before and after the move and compares the findings. When anything differs, it puts `rasp.toml` back, keeps the old config and prints the difference. The rules of an ESLint config are compared as rasp read them, because rasp does not start ESLint: run it once more yourself. A dry run cannot prove anything and says so. The settings that go to ruff's config are not proven this way, so compare `rasp lint` and `rasp fmt --check` yourself.",
        "A value that you set in `rasp.toml` or in ruff's config is never changed. When the table is there already with other settings, rasp leaves it as it is, moves nothing into it and reports the setting as not imported. Two tables can get something beside what is there: `[fmt]`, when it holds nothing but `off`, `strict` and the tables of languages, such as `[fmt.python]`, and `[rules]`, which takes rules of Biome that it does not name yet.",
        { h3: "What the output says" },
        "Each old config gets a line with the place its settings went to, then:",
        {
          defs: [
            ["imported", "Written, or already set to the same value."],
            [
              "left out",
              "Nothing changes without it, such as isort's `black` profile, which ruff follows anyway, or a Prettier option that rasp never read, such as `plugins`. These lines do not keep the old file, so read them before you use `--remove-sources`.",
            ],
            [
              "not imported",
              "Lost if you delete the old config. The reason follows, for example that rasp has no such rule.",
            ],
          ],
        },
      ],
    },
    {
      title: "When to use it",
      blocks: [
        {
          list: [
            "When you move a repository to rasp. [Switch an existing repo to rasp](/docs/switching/) shows the whole move.",
            "When you want to know which of your ESLint rules or Flake8 plugins rasp cannot run before you decide: `--dry-run` writes nothing.",
          ],
        },
      ],
    },
    {
      title: "Options",
      blocks: [
        {
          options: [
            {
              flag: "--dry-run",
              text: "Print the changes as a unified diff on stdout and the report on stderr, and write nothing.",
            },
            {
              flag: "--remove-sources",
              text: "Delete each old config, or its table or section in a shared file such as `pyproject.toml`, `setup.cfg` or `package.json`, once every setting in it was imported. A config with a setting that was not imported is kept, and so is an `.eslintrc` file that the config of a folder below still takes rules from. When git has no copy of what is deleted, because the file was never added or has changes of its own, rasp puts one into git and prints the `git show` command that brings it back. Comments do not go over: the output says how many a deleted config had. A config in JavaScript or TypeScript, such as `eslint.config.js` or `prettier.config.js`, is never deleted.",
            },
          ],
        },
      ],
    },
    {
      title: "Output and exit codes",
      blocks: [
        "The last line says how many configs moved, and of how many when one had to stay as it was. On an `.eslintrc.json` that extends a React preset:",
        {
          code: "$ rasp config migrate --remove-sources\n.eslintrc.json -> [lint.javascript] in rasp.toml\n  imported eslint:recommended as 55 rules, env browser, rules no-debugger, eqeqeq, react/exhaustive-deps, plugins react\n  left out root: oxlint does not need it\n  left out no-dupe-args, no-extra-semi, no-mixed-spaces-and-tabs, no-new-symbol, no-octal of eslint:recommended: oxlint does not have them\n  left out no-undef of eslint:recommended: oxlint's version is not finished and does not read `/* global */` comments; TypeScript finds the same mistakes\n  not imported extends plugin:react/recommended: the preset's rules are not expanded; the react plugin is on, so set the rules you rely on\n  not imported rule no-restricted-syntax: oxlint does not implement it\nkept .eslintrc.json: 2 settings not imported\n`rasp lint` finds the same with [lint.javascript] as with the rules read from the ESLint config: 0 findings; run ESLint once more to compare, because rasp does not start it\nMigrated 1 config in 19ms",
        },
        "On a repository with Flake8 and isort settings in `setup.cfg`:",
        {
          code: '$ rasp config migrate --remove-sources\n[flake8] in setup.cfg -> ruff.toml\n  imported line-length = 79, lint.mccabe.max-complexity = 12, lint.select = ["E", "F", "W", "C90", "B"], lint.per-file-ignores."__init__.py" = ["F401"], lint.pydocstyle.convention = "google"\n  left out select E: 41 of its 59 ruff rules are preview rules; set preview = true to run them\n  left out select F: ruff does not have F824\n  left out select W: 1 of its 7 ruff rules are preview rules; set preview = true to run them\n  left out select B: 4 of its 43 ruff rules are preview rules; set preview = true to run them\n  not imported select B950: ruff does not implement it\n[isort] in setup.cfg -> ruff.toml\n  imported lint.extend-select = ["I"], lint.isort.known-first-party = ["shop"]\n  left out multi-line-output = 0 (isort\'s default): ruff wraps imports only in Black\'s style\n  left out line-length = 79: ruff wraps imports at line-length\nremoved [isort] from setup.cfg\nkept [flake8] in setup.cfg: 1 setting not imported\nMigrated 2 configs in 29ms',
        },
        {
          table: {
            head: ["Exit code", "Meaning"],
            rows: [
              [
                "`0`",
                "It ran, also when some settings were not imported or there was nothing to migrate.",
              ],
              [
                "`2`",
                "A config cannot be parsed, and nothing is written. Or the ESLint config could not move, because `@oxlint/migrate` failed or the `.oxlintrc.json` beside it has comments: the output names it as not imported, and the configs of the other tools still move. A `.swift-format` or a Prettier config that cannot be read does not stop the others either: it is named and kept.",
              ],
            ],
          },
        },
      ],
    },
    {
      title: "Python settings",
      blocks: [
        "rasp lints and formats Python with ruff. In this version, `rasp config migrate` writes the settings of Black, isort and Flake8 to ruff's own config and not to `rasp.toml`: to `.ruff.toml` or `ruff.toml` when one exists, otherwise to `[tool.ruff]` in `pyproject.toml`, and to a new `ruff.toml` when there is no `pyproject.toml`. Comments and other tables in these files stay as they were.",
        "New settings can go in `rasp.toml`. `[lint.python]` takes the keys of a `ruff.toml` and wins over that file:",
        {
          title: "rasp.toml",
          lang: "toml",
          code: '[lint.python]\nline-length = 100\nselect = ["E", "F", "I"]\n\n[lint.python.isort]\nknown-first-party = ["shop"]',
        },
        "To have one settings file, move the keys of ruff's config there by hand and delete the old file. `rasp fmt` and `rasp lint` both read the table.",
        {
          table: {
            head: ["Tool", "What is imported"],
            rows: [
              [
                "Black",
                '`line-length`, the oldest `target-version`, `skip-string-normalization` as `quote-style = "preserve"`, `skip-magic-trailing-comma`, `preview`, and the excludes when the pattern is a list of plain paths',
              ],
              [
                "isort",
                "The `known-*` lists, `extra-standard-library`, `force-single-line`, `force-sort-within-sections`, `combine-as-imports`, `order-by-type`, `lines-after-imports`, `no-lines-before`, `sections`, `default-section`, `add-imports`, `src-paths` and the other options that ruff's import sorting supports",
              ],
              [
                "Flake8",
                "`max-line-length`, `max-doc-length`, `select`, `extend-select`, `ignore`, `extend-ignore`, `per-file-ignores`, `exclude`, `max-complexity`, `docstring-convention`, the flake8-quotes settings, `application-import-names` and `builtins`",
              ],
            ],
          },
        },
        {
          list: [
            "The excludes of Black are regular expressions and those of ruff are globs. A pattern that is a list of plain paths, such as `/(\\.venv|build)/`, becomes `extend-exclude`. Any other pattern is named as not imported.",
            "The `exclude` of Flake8 goes to `lint.exclude`, so these files are still formatted. When both tools have a config, a path that only Black leaves out goes to `format.exclude`, and one that both leave out to `extend-exclude`. ruff compares the first two with files and not with folders, so a folder is written as `**/build/**` there.",
            "Codes of the Flake8 plugins that ruff implements carry over, such as `B` for flake8-bugbear. Codes that ruff does not have are named as not imported.",
            "Without a `select`, the defaults of Flake8 are written: `E`, `F` and `W`, and `C90` when `max-complexity` is set. `I` is added when isort has a config, so the import order is still checked.",
            "Black's line length becomes `line-length`. A different `max-line-length` of Flake8 goes to `[lint.pycodestyle]`, so the formatter and the linter keep the widths they had.",
            "Several of ruff's whitespace rules are preview rules. The output counts them for each group. `preview = true` turns them on, but `rasp fmt` repairs most of what they find.",
          ],
        },
      ],
    },
    {
      title: "ESLint",
      blocks: [
        "`rasp lint` checks JavaScript and TypeScript with oxlint, which has most of ESLint's rules built in. What moves to `[lint.javascript]`:",
        {
          list: [
            "Rule levels and options. Names become the names of oxlint, so `@typescript-eslint/no-explicit-any` becomes `typescript/no-explicit-any` and `react-hooks/exhaustive-deps` becomes `react/exhaustive-deps`. When a rule of typescript-eslint replaces one of ESLint, its level counts for both.",
            "`plugins` that oxlint has built in, and those that the imported rules need.",
            "`env`, `globals`, `ignorePatterns`, and `overrides` with their files, rules, `env`, `globals` and `plugins`.",
            "`settings` for `react`, `jsx-a11y`, `next`, `jsdoc` and `vitest`.",
            "`eslint:recommended`, as the rules it turns on that oxlint has.",
          ],
        },
        "What does not, and is named in the output: rules and options that oxlint does not have, plugins it has no version of, and shared configs in `extends`, such as `airbnb` or `plugin:react/recommended`. These are JavaScript packages. Write the rules you rely on into `[lint.javascript.rules]` yourself.",
        "An `eslint.config.*` file is JavaScript. When `npx` is on your `PATH`, rasp runs `npx @oxlint/migrate` in the version that fits, and Node then loads the config, so install the packages it imports first. Without Node, rasp prints the command. A `.eslintrc.js` or `.eslintrc.cjs` is named with the command that turns it into a flat config first. An `oxlint.config.ts` is code too: write its settings by hand.",
        "An ESLint config and an `.oxlintrc.json` in the same project move together. When the `.oxlintrc.json` has comments, rasp leaves both as they are rather than lose them, and moves only the configs of other tools. Move that file aside, run `rasp config migrate --dry-run` and merge by hand. While an `eslint.config.*` cannot be read, the `.oxlintrc.json` beside it stays as well, because the rules of ESLint are merged into it.",
      ],
    },
    {
      title: "Biome",
      blocks: [
        'The formatter settings of a `biome.json` go to `[fmt]`, with `style = "biome"`. The lint rules go to two tables:',
        {
          list: [
            "Rules for JavaScript and TypeScript to `[lint.javascript]`, also the recommended ones that the file does not name. Rules that only Biome has are there as well, such as `biome/no-secrets`. The import order becomes `biome/organize-imports`.",
            "Rules for CSS, HTML and JSON to `[rules]`, as `css-unknown-unit` or `html-button-type`. [`rasp check`](/docs/rules/) runs them.",
          ],
        },
        "When Biome is in `node_modules`, rasp runs it and compares: for every imported rule, `rasp lint` must find something in every file where Biome does. Without Biome there is no proof, and the output names the rules that find something new. rasp keeps `biome.json` in these cases, and the output says why:",
        {
          list: [
            "There was no proof, or Biome found something that `rasp lint` does not.",
            "A rule has no version in rasp, and the project has files that it checks.",
            "A rule finds less than Biome's, as `vue/no-reserved-props` does. It is written, and named after the words `the rest of`.",
            "You ask by name for a rule that skips a kind of files in oxlint: `typescript/no-this-alias` reads no JavaScript, and `getter-return` no TypeScript. They are named with the reason.",
            "A rule reads types, such as `useArrayFind`, and the npm package `oxlint-tsgolint` is not installed. With it, these rules move too, with `type_aware = true`. rasp then reads the types of the whole project in every run, which takes longer.",
          ],
        },
        "A rule that finds more than Biome's is named as stricter than before, with its files. Repair them, or turn the rule off in `[lint.javascript]`.",
      ],
    },
  ],
  related: [
    { href: "/docs/switching/", label: "Switch an existing repo to rasp" },
    { href: "/docs/maintaining-config/", label: "Keeping rasp.toml healthy" },
    { href: "/docs/commands/lint/", label: "rasp lint" },
    { href: "/docs/commands/fmt/", label: "rasp fmt" },
    { href: "/docs/commands/hooks/", label: "rasp hooks" },
  ],
};

export default guide;
