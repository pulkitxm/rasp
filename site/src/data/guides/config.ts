import type { CommandGuide } from "../commands";

const guide: CommandGuide = {
  group: "Setup",
  lead: "`rasp config migrate` moves the settings of other tools into the configs rasp reads: knip, depcheck, typos, actionlint, yamllint, markdownlint, oxlint, ESLint, Biome, Prettier and swift-format into `rasp.toml`, and Black, isort and Flake8 into ruff's config. It lists every setting it read, says which ones it could not import and why, and can delete each old config once everything in it was imported.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "rasp works on the root of the git repository you run it in. It reads every old config it finds, works out the new files, and only then writes.",
        { h3: "Settings that move into rasp.toml" },
        "Each of these configs becomes a table in `rasp.toml`:",
        {
          table: {
            head: ["Read from", "Written to", "Proven with"],
            rows: [
              [
                "A knip config, or the `depcheck` settings when there is none",
                "`[deadcode]`",
                "`rasp deadcode`",
              ],
              [
                "`_typos.toml`, `typos.toml`, `.typos.toml`, or the typos table in `Cargo.toml` or `pyproject.toml`",
                "`[spell]`",
                "`rasp spell`",
              ],
              [
                "`.github/actionlint.yaml` or `.github/actionlint.yml`",
                "`[lint.actions]`",
                "`rasp lint .github/workflows`",
              ],
              [
                "`.yamllint`, `.yamllint.yaml` or `.yamllint.yml`",
                "`[lint.yaml]`",
                "nothing: rasp only makes sure that it can read the new table",
              ],
              [
                "`.markdownlint.json`, `.jsonc`, `.yaml` or `.yml`, `.markdownlintrc`, `.markdownlint-cli2.jsonc` or `.yaml`, and `.markdownlintignore`",
                "`[lint.markdown]`",
                "nothing: rasp only makes sure that it can read the new table",
              ],
              [
                "The formatter settings of `biome.json`, or a Prettier config with `.prettierignore`",
                "`[fmt]`",
                "`rasp fmt --diff`",
              ],
              [
                "`.swift-format`",
                "`[fmt.swift]`, and the rules that only report to `[rules]`",
                "`rasp fmt --diff` and `rasp lint`",
              ],
              [
                "`.oxlintrc.json` or `.oxlintrc.jsonc`",
                "`[lint.javascript]`",
                "`rasp lint` on JavaScript and TypeScript",
              ],
            ],
          },
        },
        "rasp proves each of these moves. It runs the command before and after, and when the findings differ in anything, it puts `rasp.toml` back, keeps the old config and prints what differs. A setting that is already in `rasp.toml` is never changed, and when its table says something else than the old config, nothing is moved into it. A dry run cannot prove anything and says so. An `oxlint.config.ts` is code, so write its settings by hand. The same goes for a Prettier config in JavaScript or TypeScript.",
        { h3: "ESLint" },
        "rasp reads `.eslintrc.yaml`, `.eslintrc.yml`, `.eslintrc.json`, `.eslintrc` or the `eslintConfig` key in `package.json`, in the order ESLint itself prefers them, and writes `[lint.javascript]` in `rasp.toml`. When the project has an `.oxlintrc.json`, the settings of ESLint are added to that file first, and both move together:",
        {
          list: [
            "Rule levels (`0`, `1`, `2`, `off`, `warn`, `error`) and options. Rule names are resolved the way oxlint resolves them, so `@typescript-eslint/no-explicit-any` becomes `typescript/no-explicit-any` and `react-hooks/exhaustive-deps` becomes `react/exhaustive-deps`. When a typescript-eslint rule replaces a rule that ESLint has too, oxlint has one rule for both, and the level of the typescript-eslint rule counts.",
            "`plugins`, mapped to oxlint's built-in plugins, and the plugins that imported rules need. When any are needed, oxlint's default plugins are listed too, because a `plugins` list replaces them.",
            "`env`, `globals`, `ignorePatterns`, and `overrides` with their `files`, `excludedFiles`, `rules`, `env`, `globals` and `plugins`.",
            "`settings` for `react`, `jsx-a11y`, `next`, `jsdoc` and `vitest`, the plugins oxlint reads settings for.",
          ],
        },
        "`eslint:recommended` is written out as the rules it turns on that oxlint has, without `no-undef`, whose version in oxlint is not finished, and `prettier` is left out because `rasp fmt` takes its place. Rules oxlint does not implement, options it cannot read, plugins it has no version of, and other shared configs in `extends` are named as not imported.",
        "An `eslint.config.*` file is JavaScript, which only Node can evaluate. When `npx` is on your `PATH`, rasp runs `npx @oxlint/migrate`, pinned to the oxlint version rasp bundles, with `--js-plugins=false --details`, and writes what it produces. Without Node it prints that exact command. A `.eslintrc.js` or `.eslintrc.cjs` file is named with the command that turns it into a flat config first.",
        "rasp formats what it writes with the options of your Prettier config. When that config is JavaScript or TypeScript that computes its options, Node evaluates it too, so it runs code of the project just as an `eslint.config.*` file does.",
        { h3: "Biome" },
        "rasp reads the lint rules of `biome.json` with its `extends`, `overrides`, `includes`, domains and presets, and works out which rules are on, also the recommended ones that the file does not name. Each rule that rasp has as well is written to `[lint.javascript]`. A rule that only Biome had is there as well, such as `biome/no-secrets`, with its options. Where oxlint's rule finds more than Biome's, it is written with the options that bring both closest. Where it finds less, as `vue/no-reserved-props` does, which does not read `defineComponent`, it is written too, and `rasp config migrate` names it after the words `the rest of`, because Biome finds more, and `biome.json` stays. Two linters can also differ on rare spellings of the same code, such as extra parentheses. The import order of Biome's `organizeImports` becomes `biome/organize-imports`. The rules for CSS, HTML and JSON go to `[rules]`, as `css-unknown-unit` or `html-button-type`, and [`rasp check`](/docs/rules/) runs them. On the examples of Biome, these rules report the same as Biome 2.6.4 on everything Biome can read. When Biome lints HTML and the project has pages with a `<script>`, `html = true` in `[lint.javascript]` keeps those scripts checked. A rule that Biome runs on JSX and on HTML is written to both tables when the project has HTML files. Every other rule is named, and so is one that Biome also runs on HTML and rasp only on JavaScript and TypeScript. Such a rule keeps `biome.json` only when the project has files of that language and Biome lints them. A rule whose options cannot carry over runs with its defaults and is named too. `useArrayFind`, `useArraySortCompare` and the other rules that read types need the npm package `oxlint-tsgolint`. When it is installed, they move as well, with `type_aware = true`, and the output says what it costs: the types of the whole project are read in every run, which took 0.6 s more on a website with 590 TypeScript files. Without it, the output names each of them with the package to add, and `biome.json` stays.",
        "When Biome is in `node_modules`, rasp runs it and compares: `rasp lint` must find something in every file where Biome does, for every imported rule. When it does not, the difference is printed and `biome.json` stays. A rule that finds more than Biome's is named as stricter than before, with its files: repair them, or turn the rule off in `[lint.javascript]`. Without Biome there is no proof, the output says so, and `biome.json` stays as well.",
        "On large public projects, seven rules report less in rasp than in Biome:",
        {
          list: [
            "`noUnusedVariables`, with `noUnusedFunctionParameters`: a parameter counts as unused only when no parameter after it is used, and an unused import of React in a JSX file is not reported.",
            "`useImportType`: an import of React, `import { type Name }` and the imports of a file with decorators are not reported.",
            "`noShadowRestrictedNames`: only `undefined`, `NaN`, `Infinity`, `eval` and `arguments` are reported, not other global names such as `Symbol`.",
            "`noStaticOnlyClass`: a class is not reported when it has a static block or a member with `private`, `readonly` or a `#` in front of its name.",
            "`noExtraBooleanCast`: a `!!` inside of `&&` and `||`, as in `if (a && !!b)`, is not reported.",
            "`noTsIgnore`: a `@ts-ignore` in a JavaScript file is not reported.",
            "`noUselessEmptyExport`: an `export {}` in a `.d.ts` file is not reported.",
          ],
        },
        "rasp also follows `eslint-disable` comments in the rules for JavaScript and TypeScript, and Biome does not read them.",
        "The rules for CSS read `.css` files and the styles in HTML pages. Biome's also read `.scss` files. In a file whose CSS or HTML cannot be parsed, rasp reports that error and runs no further rule on it.",
        { h3: "Black, isort and Flake8" },
        "rasp writes Python settings to `.ruff.toml` or `ruff.toml` when one exists, otherwise to `[tool.ruff]` in `pyproject.toml`, and creates `ruff.toml` when there is no `pyproject.toml`. It edits the file in place, so other tables, comments and formatting stay as they were.",
        {
          table: {
            head: ["Read from", "Imported"],
            rows: [
              [
                "`[tool.black]` in `pyproject.toml`",
                '`line-length`, the oldest `target-version` (`py37` when it is older than ruff supports), `skip-string-normalization` as `quote-style = "preserve"`, `skip-magic-trailing-comma`, `preview`, and `exclude`, `extend-exclude` and `force-exclude` when the pattern is a list of plain paths',
              ],
              [
                "`.isort.cfg`, `[tool.isort]`, or `[isort]` in `setup.cfg` or `tox.ini`",
                "The `known-*` lists, `extra-standard-library`, `force-single-line`, `force-sort-within-sections`, `combine-as-imports`, `order-by-type`, `lines-after-imports`, `no-lines-before`, `sections` as `section-order`, `default-section`, `add-imports` as `required-imports`, `src-paths` as `src` and the other options ruff's import sorting supports",
              ],
              [
                "`[flake8]` in `setup.cfg`, `tox.ini` or `.flake8`, or `[tool.flake8]` in `pyproject.toml`",
                "`max-line-length`, `max-doc-length`, `select`, `extend-select`, `ignore` and `extend-ignore`, `per-file-ignores`, `exclude`, `max-complexity`, `docstring-convention`, the flake8-quotes settings, `application-import-names` and `builtins`",
              ],
            ],
          },
        },
        "Flake8 codes are checked against ruff's own rule list, including the codes of the Flake8 plugins ruff implements, such as `B` for flake8-bugbear and `SIM` for flake8-simplify. Codes ruff does not have are named as not imported. Without a `select`, Flake8's defaults `E`, `F` and `W` are written, and `C90` when `max-complexity` is set. When Flake8 chose the rules and isort has a config, `I` is added, so the import order is still checked.",
        "Black's line length sets ruff's `line-length`. Flake8's `max-line-length` goes to `[lint.pycodestyle]` only when it differs from that, so the formatter and the linter keep the widths they had. When neither Black nor ruff's config sets a width, Flake8's becomes `line-length`. Without a `max-line-length`, that is Flake8's default of 79.",
        "Only the configs in the top folder of the repository are imported. The ones in folders below it are named in the output.",
        { h3: "What the output says" },
        "Each old config gets a line naming the file the settings went to, then:",
        {
          defs: [
            ["imported", "Written, or already set to the same value."],
            [
              "left out",
              "Nothing needs to carry over, such as Black's `required-version` or isort's `black` profile, which ruff already follows.",
            ],
            [
              "not imported",
              "Lost if you delete the old config: ruff or oxlint has no equivalent, or the new config already sets a different value. rasp never overwrites a value that is already there.",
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
            "When you move a repository from knip, depcheck, typos, actionlint, yamllint, markdownlint, oxlint, ESLint, Biome, Prettier, swift-format, Black, isort or Flake8 to rasp. See [Switch an existing repo to rasp](/docs/switching/) for the whole move.",
            "When you want to see which of your ESLint rules or Flake8 plugins rasp cannot run before you commit to the switch: `--dry-run` writes nothing.",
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
              text: "Delete each old config, or its table or section in a shared file such as `pyproject.toml`, `setup.cfg` or the `eslintConfig` key in `package.json`, once every setting in it was imported. A config with a setting that was not imported is kept, and so is an `.eslintrc` file that the config of a folder below still takes rules from. An `eslint.config.*` file is never deleted.",
            },
          ],
        },
      ],
    },
    {
      title: "Output and exit codes",
      blocks: [
        "On a repository with Flake8 and isort settings in `setup.cfg`:",
        {
          code: '$ rasp config migrate --remove-sources\n[flake8] in setup.cfg -> ruff.toml\n  imported line-length = 79, lint.mccabe.max-complexity = 12, lint.select = ["E", "F", "W", "C90", "B"], lint.per-file-ignores."__init__.py" = ["F401"], lint.pydocstyle.convention = "google"\n  left out select E: 41 of its 59 ruff rules are preview rules; set preview = true to run them\n  left out select F: ruff does not have F824\n  left out select W: 1 of its 7 ruff rules are preview rules; set preview = true to run them\n  left out select B: 4 of its 43 ruff rules are preview rules; set preview = true to run them\n  not imported select B950: ruff does not implement it\n[isort] in setup.cfg -> ruff.toml\n  imported lint.extend-select = ["I"], lint.isort.known-first-party = ["shop"]\n  left out multi-line-output = 0 (isort\'s default): ruff wraps imports only in Black\'s style\n  left out line-length = 79: ruff wraps imports at line-length\nremoved [isort] from setup.cfg\nkept [flake8] in setup.cfg: 1 setting not imported\nMigrated 2 configs in 29ms',
        },
        {
          code: 'line-length = 79\n\n[lint]\nselect = ["E", "F", "W", "C90", "B"]\nextend-select = ["I"]\n\n[lint.mccabe]\nmax-complexity = 12\n\n[lint.per-file-ignores]\n"__init__.py" = ["F401"]\n\n[lint.pydocstyle]\nconvention = "google"\n\n[lint.isort]\nknown-first-party = ["shop"]',
          lang: "toml",
          title: "ruff.toml",
        },
        "On an `.eslintrc.json` that extends a React preset:",
        {
          code: "$ rasp config migrate --remove-sources\n.eslintrc.json -> [lint.javascript] in rasp.toml\n  imported eslint:recommended as 55 rules, env browser, rules no-debugger, eqeqeq, react/exhaustive-deps, plugins react\n  left out root: oxlint does not need it\n  left out no-dupe-args, no-extra-semi, no-mixed-spaces-and-tabs, no-new-symbol, no-octal of eslint:recommended: oxlint does not have them\n  left out no-undef of eslint:recommended: oxlint's version is not finished and does not read `/* global */` comments; TypeScript finds the same mistakes\n  not imported extends plugin:react/recommended: the preset's rules are not expanded; the react plugin is on, so set the rules you rely on\n  not imported rule no-restricted-syntax: oxlint does not implement it\nkept .eslintrc.json: 2 settings not imported\n`rasp lint` finds the same before and after [lint.javascript]: 0 findings\nMigrated 1 config in 19ms",
        },
        "Every run ends with how many configs it migrated and how long it took; with `--dry-run` that line goes to stderr, and only when stderr is a terminal. With no old config, it prints `Found no knip, depcheck, typos, actionlint, yamllint, markdownlint, oxlint, ESLint, Biome, Prettier, swift-format, Black, isort or Flake8 config to migrate` and the time. It exits `0` when it ran, including when some settings were not imported, and `2` with a `rasp:` message when a config cannot be parsed, `.oxlintrc.json` has comments that rewriting it would lose, or `@oxlint/migrate` fails. In those cases nothing is written. A `.swift-format` that cannot be read is named and kept, and the other configs still move.",
      ],
    },
    {
      title: "Limits and troubleshooting",
      blocks: [
        {
          list: [
            "Shared configs in ESLint's `extends`, such as `airbnb` or `plugin:react/recommended`, are not expanded, because they are JavaScript packages. Copy the rules you rely on into `rules`, or convert to a flat config and let `@oxlint/migrate` expand them.",
            "Black's exclude patterns are regular expressions and ruff's are globs. A pattern that is a list of plain paths, such as `/(\\.venv|build)/`, becomes entries of `exclude` under `[tool.ruff.format]`, so `rasp lint` still reads those files; any other pattern is named as not imported.",
            "Several of ruff's pycodestyle rules, mostly whitespace rules that `rasp fmt` fixes anyway, are preview rules. The output counts them for each selected group; set `preview = true` under `[tool.ruff.lint]` if you want them.",
            "If a project has an ESLint config next to an `.oxlintrc.json` with comments, rasp stops rather than lose them. Move it aside, run `rasp config migrate --dry-run`, and merge by hand.",
          ],
        },
      ],
    },
  ],
  related: [
    { href: "/docs/switching/", label: "Switch an existing repo to rasp" },
    { href: "/docs/maintaining-config/", label: "Keeping config healthy" },
    { href: "/docs/commands/lint/", label: "rasp lint" },
    { href: "/docs/commands/fmt/", label: "rasp fmt" },
    { href: "/docs/commands/hooks/", label: "rasp hooks" },
  ],
};

export default guide;
