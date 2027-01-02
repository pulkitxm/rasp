import type { CommandGuide } from "../commands";

const guide: CommandGuide = {
  group: "Agents",
  lead: "`rasp mcp` runs a Model Context Protocol server over stdio. Any MCP client, such as a coding agent or an editor, can then call rasp as tools: check, lint and format files, apply safe fixes, explain rules, summarize the project and work on translations. Use it when an agent has no hooks, or when you want the agent to decide when to check.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "The client starts `rasp mcp` as a child process and sends JSON-RPC messages, one per line, on stdin. rasp answers on stdout. The server speaks the MCP protocol versions `2025-11-25`, `2025-06-18`, `2025-03-26` and `2024-11-05`, and `2026-07-28`, which has no handshake. It supports `initialize`, `server/discover`, `ping`, `tools/list`, `tools/call`, `resources/list`, `resources/templates/list`, `resources/read`, `prompts/list` and `prompts/get`. Notifications get no reply.",
        "Every call works on the project in the server's current directory. rasp finds the project root and `rasp.toml` the same way `rasp check` does, so the client should start the server in the repository. Paths in tool arguments are relative to the project root.",
        "Tool results come back twice: as a JSON string in `content` for clients that only read text, and as `structuredContent` for clients that read structured output. A tool refuses an argument that it does not know by its name, and does nothing then. Errors are returned as tool results with `isError: true` and a message that says how to fix the call, so the agent can retry.",
        "When it starts, the server tells the client: call `context` first for a repo summary, `format`, `check` and `lint` after editing files, `fix` to apply safe autofixes, `ci` before every commit, push and release, `spell`, `deadcode` and `audit` when they are needed, and `explain` for any rule id.",
        "Linting can run code of the project, as ESLint, RuboCop and Cargo do on their own: a file that `.rubocop.yml` names under `require`, or a `build.rs` when clippy builds the crate. So give an agent the server only in projects you trust.",
      ],
    },
    {
      title: "Tools",
      blocks: [
        {
          table: {
            head: ["Tool", "What it does", "Arguments"],
            rows: [
              [
                "`check`",
                "Runs rasp's checks and returns the diagnostics with counts of errors, warnings and files checked. Never changes files.",
                "`paths` (array of strings), `changed` (boolean: only files changed since `HEAD` plus untracked files)",
              ],
              [
                "`lint`",
                "Runs the linters of every language, as [`rasp lint`](/docs/commands/lint/) does, and returns the diagnostics. With `fix` it writes the safe fixes first and returns what is left, `fixed` is the number of problems that are gone, or `0` when a linter did not say how many, and `files_fixed` the number of files that changed. With `dry_run` it writes nothing and returns the diff of those fixes.",
                "`paths` (array of strings), `changed` (boolean), `fix` (boolean, default `false`), `dry_run` (boolean, default `false`: return the diff of the fixes without writing, also when `fix` is set)",
              ],
              [
                "`format`",
                "Formats files in place, as [`rasp fmt`](/docs/commands/fmt/) does, and lists the files that changed.",
                "`paths` (array of strings), `changed` (boolean), `dry_run` (boolean, default `false`: return the diff without writing)",
              ],
              [
                "`spell`",
                "Finds misspelled words, as [`rasp spell`](/docs/commands/spell/) does. With `fix` it writes the corrections that are certain, and with `dry_run` it returns their diff instead.",
                "`paths` (array of strings), `changed` (boolean), `fix` (boolean, default `false`), `dry_run` (boolean, default `false`)",
              ],
              [
                "`deadcode`",
                "Lists unused files, exports, functions and dependencies, as [`rasp deadcode`](/docs/commands/deadcode/) does. Never removes anything.",
                "`paths` (array of strings)",
              ],
              [
                "`fix`",
                "Applies rasp's safe autofixes and returns a unified diff per changed file.",
                "`paths` (array of strings), `dry_run` (boolean, default `false`: preview the diffs without writing)",
              ],
              [
                "`audit`",
                "Runs Lighthouse on every page of a built site or of live URLs, as [`rasp audit web`](/docs/commands/audit/) does. Returns the problems grouped by cause with their pages, points, element, source file when known and what to change, and the pages with the lowest scores. A page that misses a limit on timing is measured once more before it fails. A second call continues where a cancelled one stopped.",
                "`target` (a folder in the project or a URL, default `[audit.web]`), `pages`, `include`, `exclude` (arrays), `sitemap`, `static_only` (booleans), `sample`, `runs` (integers), `form_factor` (`mobile` or `desktop`)",
              ],
              [
                "`audit_fix`",
                "Fixes what `audit` finds in the source files of the site, as [`rasp audit web --fix`](/docs/audit/#fix) does: it builds, applies the fixes, builds and audits again, and undoes a fix that does not help. The build command comes from `build` under `[audit.web]`. Returns the fixes, the findings left with the reason, the scores that changed and, with `dry_run`, the diff.",
                "`target` (a folder in the project), `pages` (array), `static_only`, `dry_run`, `unsafe` (booleans)",
              ],
              [
                "`ci`",
                "Runs the project's CI on this machine, as [`rasp ci`](/docs/commands/ci/) does. Returns every task with its status and time, and for those that failed the findings of the built-in checks, what could not be checked, and the end of the output. A long list is cut short: `omitted` counts the findings that a task leaves out and `failed_omitted` the files that could not be checked. Cached tasks that passed on the same files do not run again.",
                "`jobs` (array of strings: only these tasks, by task name or by the name of the hosted CI job)",
              ],
              [
                "`tasks`",
                "Lists the project's tasks, pipelines and [deployments](/docs/deployments/) with their descriptions, or the plan of one task or pipeline. Starts nothing and shows no values.",
                "`name` (string: a task or pipeline whose plan to return)",
              ],
              [
                "`run`",
                "Runs one task or pipeline from `rasp.toml`, as [`rasp run`](/docs/commands/run/) does, with a short result.",
                "`name` (required, a task or pipeline)",
              ],
              [
                "`deploy`",
                "Deploys as [`rasp deploy`](/docs/commands/deploy/) does, when the table says `agents = true`. The plan is always allowed.",
                "`name` (string, needed when there are several), `dry_run`, `rollback` (booleans)",
              ],
              [
                "`explain`",
                "Explains the rule id of any finding: of `check`, with its levels in each preset and whether it autofixes, of `lint`, such as `ruff/F401`, and of the project's own rules.",
                "`rule` (required, the id as a finding names it)",
              ],
              [
                "`rules`",
                "Lists every built-in rule with its preset levels and autofix support.",
                "none",
              ],
              [
                "`context`",
                "Returns a short repo summary: languages by file count, package managers, monorepo markers, rasp.toml settings and top-level directories.",
                "none",
              ],
              [
                "`i18n_check`",
                "Checks every locale against the source locale, as [`rasp i18n check`](/docs/commands/i18n/) does, and returns diagnostics, how many were left out, and completion per locale.",
                "`locales` (array), `usage` (boolean, default `true`: scan code for used and unused keys)",
              ],
              [
                "`i18n_missing`",
                "Lists messages that still need a translation, per locale, with the source text and the plural categories each locale needs.",
                "`locales` (array), `include_untranslated` (boolean: also list values identical to the source), `limit` (integer from 1, default 200; fewer items come back when their texts are long)",
              ],
              [
                "`i18n_apply`",
                "Validates translations against their source messages (placeholders, ICU plural and select branches, tags) and writes the valid ones into the locale files. Those it did not take are in `rejected`, with the reason.",
                "`translations` (required, locale to item id to text; plural messages take an object of category to text), `dry_run` (boolean)",
              ],
            ],
          },
        },
        "`fix` always writes when `dry_run` is not set. The `[agents] autofix` setting only affects hooks, not this tool. A file it cannot fix, such as one that still changes after 16 passes, is left as it was and listed in `failed` with the reason. For Rust, the diff of `lint` with `dry_run` shows the first round of clippy's fixes. A real run goes on until clippy offers nothing more, and takes back a fix that breaks the crate.",
      ],
    },
    {
      title: "Resources",
      blocks: [
        {
          table: {
            head: ["URI", "Type", "Content"],
            rows: [
              [
                "`rasp://rules`",
                "JSON",
                "Every rule with its summary, preset levels and whether it autofixes.",
              ],
              [
                "`rasp://rules/{id}`",
                "Markdown",
                "One rule: what it checks, its levels and how to configure or suppress it. This is a resource template.",
              ],
              [
                "`rasp://config`",
                "TOML",
                "The `rasp.toml` that applies to this project, or a note that defaults apply.",
              ],
              [
                "`rasp://context`",
                "Text",
                "Languages, package managers, monorepo layout and rasp settings for this project.",
              ],
              [
                "`rasp://skill`",
                "Markdown",
                "The rasp skill document: how to use rasp while editing code.",
              ],
            ],
          },
        },
      ],
    },
    {
      title: "Prompts",
      blocks: [
        {
          table: {
            head: ["Prompt", "Arguments", "What it does"],
            rows: [
              [
                "`fix-findings`",
                "`paths` (optional, space separated, defaults to files changed since `HEAD`)",
                "Runs the checks and asks the agent to fix every error rasp reports.",
              ],
              [
                "`explain-rule`",
                "`rule` (required)",
                "Gives the agent the rule's documentation and asks it to explain the rule with an example that breaks it and how to fix it.",
              ],
              [
                "`setup-rasp`",
                "none",
                "Walks the agent through the first look, the repairs, agent hooks and CI for the project.",
              ],
            ],
          },
        },
      ],
    },
    {
      title: "When to use it",
      blocks: [
        {
          list: [
            "With Zed and opencode, for which rasp writes no hooks, or with any other MCP client.",
            "Next to hooks, so the agent can also run `check` on a whole directory, preview fixes with `fix` and look rules up with `explain`.",
            "To let an agent translate missing strings with `i18n_missing` and `i18n_apply`, with rasp validating every message before it is written.",
          ],
        },
        "If you only want findings fed back after every edit, hooks are enough. See [`rasp hook`](/docs/commands/hook/).",
      ],
    },
    {
      title: "Options",
      blocks: [
        "`rasp mcp` takes no options. Everything is chosen per call by the client.",
      ],
    },
    {
      title: "Configuration",
      blocks: [
        "`rasp init --agents` registers the server for every agent it sets up except Windsurf and Cline. The entry it writes to `.mcp.json` for Claude Code and GitHub Copilot, and to `.cursor/mcp.json`, `.gemini/settings.json` and `.qwen/settings.json`, is:",
        {
          title: ".mcp.json",
          code: '{\n  "mcpServers": {\n    "rasp": {\n      "command": "rasp",\n      "args": ["mcp"]\n    }\n  }\n}',
        },
        "Codex gets a table in `.codex/config.toml`:",
        {
          title: ".codex/config.toml",
          code: '[mcp_servers.rasp]\ncommand = "rasp"\nargs = ["mcp"]',
        },
        "Zed gets `context_servers.rasp` in `.zed/settings.json`, and opencode gets `mcp.rasp` in `opencode.json`. For any other client, register the command `rasp` with the argument `mcp`.",
        "The tools read the project's `rasp.toml` on every call, so changes apply without restarting the server.",
      ],
    },
    {
      title: "Output",
      blocks: [
        "A `check` call with `changed: true` in a project with one broken JSON file and one line of trailing whitespace returns this `structuredContent`:",
        {
          code: '{\n  "diagnostics": [\n    {\n      "rule": "json-syntax",\n      "severity": "error",\n      "path": "config.json",\n      "line": 1,\n      "column": 18,\n      "end_line": 1,\n      "end_column": 18,\n      "message": "invalid JSON: key must be a string at line 1 column 18",\n      "source": "{ \\"name\\": \\"shop\\",, }",\n      "fixable": false\n    },\n    {\n      "rule": "trailing-whitespace",\n      "severity": "warn",\n      "path": "src/b.ts",\n      "line": 1,\n      "column": 20,\n      "end_line": 1,\n      "end_column": 22,\n      "message": "trailing whitespace",\n      "source": "export const b = 2;  ",\n      "fixable": true\n    }\n  ],\n  "omitted": 0,\n  "errors": 1,\n  "warnings": 1,\n  "files_checked": 2,\n  "failed": [],\n  "skipped": [],\n  "left_out": []\n}',
        },
        "A `fix` call with `dry_run: true` on the same project returns the diff it would apply:",
        {
          code: '{\n  "dry_run": true,\n  "files": [\n    {\n      "path": "src/b.ts",\n      "diff": "--- a/src/b.ts\\n+++ b/src/b.ts\\n@@ -1 +1 @@\\n-export const b = 2;  \\n+export const b = 2;\\n"\n    }\n  ],\n  "omitted": 0,\n  "left_alone": [],\n  "failed": [],\n  "skipped": [],\n  "left_out": []\n}',
        },
        "`failed` names every file that could not be read, parsed or written, so an empty list of findings means that the files are clean only when `failed` is empty too. `left_alone` names the files that [rasp must not change](/docs/commands/check/#what-a-fix-leaves-alone), `skipped` names files that were not looked at, with the reason: with `byDesign` they were left out on purpose, without it they should have been checked. `left_out` names folders that rasp leaves out by itself: name one in `paths` to include it. A list stops at 50 entries, and `skipped_omitted`, for example, counts the rest. `notes` holds the warnings that the command prints, such as a linter of the project that rasp did not run. `note` is there only when there was nothing to look at, so the empty lists say nothing about the project.",
        "Calls are answered side by side, but `format`, `fix`, `i18n_apply`, and `lint` and `spell` with `fix` have the files for themselves: a `lint` that is sent after a `format` sees the formatted files. This does not hold for `run`, `ci`, `deploy`, `audit` and `audit_fix`: wait for their answer before you send a call that reads what they write, and send an `audit` only when the calls whose changes it has to see have answered. A cancelled call writes nothing from then on. An empty list of `paths` or an empty path is an error, since it would stand for the whole project.",
        "The server runs until stdin closes, then exits `0`.",
      ],
    },
    {
      title: "Recipes",
      blocks: [
        {
          recipes: [
            {
              command: "rasp init --agents",
              text: "Register the server, along with the hooks, for Claude Code and every agent the project already uses.",
            },
            {
              command: "rasp init --agents zed",
              text: "Register the server for Zed only.",
            },
            {
              command:
                'printf \'%s\\n\' \'{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}\' \'{"jsonrpc":"2.0","id":2,"method":"tools/list"}\' | rasp mcp',
              text: "Talk to the server by hand and list its tools.",
            },
            {
              command:
                'printf \'%s\\n\' \'{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"fix","arguments":{"paths":["src"],"dry_run":true}}}\' | rasp mcp',
              text: "Preview the fixes rasp would make under `src`.",
            },
          ],
        },
      ],
    },
    {
      title: "Limits and troubleshooting",
      blocks: [
        {
          list: [
            "If a tool says `no such path`, the path does not exist under the project root. Pass paths relative to the root, and make sure the client starts the server in the repository.",
            "`changed: true` needs a git repository. Call `check` without it to check everything.",
            "A broken `rasp.toml` makes every tool except `explain` and `rules` return an error that names the problem. Fix it, see `rasp schema`, and call again.",
            "Every tool that checks or changes your files runs in a process of its own, and so does the `fix-findings` prompt. A crash there comes back as the error of that one call, and the server goes on.",
            "Windsurf and Cline keep MCP servers in user level settings. Add `rasp` with the argument `mcp` there yourself.",
          ],
        },
      ],
    },
  ],
  related: [
    { href: "/docs/agents/", label: "Coding agents" },
    { href: "/docs/commands/hook/", label: "rasp hook" },
    { href: "/docs/commands/init/", label: "rasp init" },
    { href: "/docs/commands/i18n/", label: "rasp i18n" },
    { href: "/docs/rules/", label: "All rules" },
  ],
};

export default guide;
