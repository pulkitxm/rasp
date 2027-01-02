import type { CommandGuide } from "../commands";
import { version } from "../site";

const guide: CommandGuide = {
  group: "Setup",
  lead: "`rasp init` prepares a project for rasp. It downloads the tools the project needs and says what rasp finds in it. With an option it does more: connect your coding agents, write a workflow for GitHub Actions, or run your CI on your own machine. You can run it again at any time.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "You do not need `rasp init` to use rasp: `rasp` checks a project with no setup at all. Choose what you want to set up:",
        {
          table: {
            head: ["Command", "What it does", "What it writes"],
            rows: [
              [
                "`rasp init`",
                "Downloads the tools for the languages it finds, and checks the project once.",
                "Nothing in your project, also no `rasp.toml`.",
              ],
              [
                "`rasp init --agents`",
                "Lets [coding agents](/docs/agents/) such as Claude Code, Codex and Cursor use rasp by themselves.",
                "The settings files of the agents.",
              ],
              [
                "`rasp init --ci github`",
                "Runs rasp on GitHub for every pull request.",
                "`.github/workflows/rasp.yml` and a line in `.gitignore`.",
              ],
              [
                "`rasp init --local-ci`",
                "Runs your [CI on your machine](/docs/local-ci/), before you commit and push.",
                "`rasp.toml` and git hooks.",
              ],
            ],
          },
        },
        "rasp always works on the top folder of the git repository, also when you start it in a subfolder. Outside of git it uses the current folder. `--agents` goes together with `--ci` or with `--local-ci`.",
        { h3: "Tools for your languages" },
        "Most checks are part of rasp. Some files need a program from outside, such as ShellCheck for shell scripts. `rasp init` looks for shell scripts, Dockerfiles, GitHub Actions workflows, Go, Kotlin, Dart, Rust, Terraform, C and C++, Java, Protocol Buffers, PHP, Ruby, Swift, Markdown and SQL, and prints one line for each:",
        {
          list: [
            "the tool is part of rasp, or",
            "it uses a program of yours, such as Go, and says so when that is missing, or",
            "it downloads the official tool, compares it with a checksum built into rasp, and prints where it is.",
          ],
        },
        "rasp would download the same tools later, when it first needs them. Now they are there before you go offline. At the end rasp prints how many errors and warnings it finds, and how many of them `rasp --fix` can fix. They do not change the exit code.",
        { h3: "Coding agents" },
        "`--agents` makes an agent run rasp after it edits a file and before it stops. It also gives the agent [the tools of rasp](/docs/commands/mcp/) and, for every agent but Windsurf, four [skills](/docs/agents/#skills) that explain rasp. A short section in `CLAUDE.md` or `AGENTS.md` says to run [`rasp ci`](/docs/commands/ci/) before every commit, push and release, and to deploy only with `rasp deploy` and only when asked. rasp keeps everything else in those files. The [coding agents guide](/docs/agents/) lists every file.",
        "Without a list, rasp sets up Claude Code and every other agent that already has a file in the project: `.codex`, `.cursor`, `.gemini`, `.windsurf`, `.clinerules`, `.zed`, `.qwen`, `.opencode`, `opencode.json`, `opencode.jsonc` or `.github/copilot-instructions.md`. Name the agents to choose yourself, or write `all`.",
        { h3: "A workflow for GitHub Actions" },
        "The workflow runs on pull requests and on pushes to the default branch. It uses the [rasp action](/docs/ci/#the-rasp-action) in the same version as the rasp that wrote it, and runs the pipeline `ci`. rasp also adds `.rasp/cache/` to `.gitignore`.",
      ],
    },
    {
      title: "When to use it",
      blocks: [
        {
          list: [
            "When you add rasp to a project.",
            "When you start to use another coding agent. Run `rasp init --agents` again, and only the new one is added.",
            "On a new machine or in the image of a CI, to download every tool before the network is closed.",
          ],
        },
      ],
    },
    {
      title: "Options",
      blocks: [
        { h3: "Agents" },
        {
          options: [
            {
              flag: "--agents [<AGENT>...]",
              text: "Connect coding agents to rasp. Takes `claude`, `codex`, `cursor`, `gemini`, `windsurf`, `cline`, `zed`, `copilot`, `opencode`, `qwen` or `all`, separated by commas or spaces. Without a value: Claude Code and every agent that has a file in the project.",
            },
            {
              flag: "--undo",
              text: "Take out what `--agents` added and keep the rest, for the agents you name, or for every agent without a list. Needs `--agents`. Not together with `--ci` or `--local-ci`.",
            },
          ],
        },
        { h3: "CI" },
        {
          options: [
            {
              flag: "--local-ci",
              text: "Run the CI of the project on this machine: import the CI it has, as [`rasp ci import`](/docs/commands/ci/) does, and install the git hooks of [`rasp hooks install --local-ci`](/docs/commands/hooks/). Works together with `--agents`, not with `--ci`.",
            },
            {
              flag: "--ci <PROVIDER>",
              text: "Write a CI workflow that runs a rasp pipeline. `github` is the only provider.",
            },
            {
              flag: "--pipeline <PIPELINE>",
              text: "The pipeline the workflow runs. Needs `--ci`.",
              default: "`ci`",
            },
            {
              flag: "--reusable",
              text: "Call the reusable workflow `pulkitxm/rasp/.github/workflows/rasp.yml` instead of using the action in your own job. Needs `--ci`.",
            },
            {
              flag: "--force",
              text: "Replace `.github/workflows/rasp.yml` if it already exists. Without it, rasp refuses to overwrite a file that says something else than it would write.",
            },
          ],
        },
      ],
    },
    {
      title: "Environment variables",
      blocks: [
        "These variables change where the tools come from and where they go:",
        {
          defs: [
            [
              "`RASP_TOOLS_DIR`",
              "Keep the tools here instead of in `rasp/tools` in the cache folder of your user.",
            ],
            [
              "`RASP_TOOLS_MIRROR`",
              "Download the tools from this address instead. rasp adds the host and path of the official download. For a network that cannot reach GitHub or PyPI.",
            ],
            [
              "`RASP_OFFLINE`",
              "Never download. A tool that is not installed yet fails with an error that names it.",
            ],
            [
              "`RASP_SHELLCHECK`, `RASP_MAGO` and the other `RASP_<TOOL>` variables",
              "Use your own copy of a tool. rasp names the variable when a tool has no official build for your system.",
            ],
          ],
        },
      ],
    },
    {
      title: "Output and exit codes",
      blocks: [
        "In a project with a shell script, a SQL file and a README:",
        {
          lang: "output",
          code: "sql: uses sqruff, compiled into rasp\nshell: shellcheck 0.12.0 at /home/you/.cache/rasp/tools/shellcheck-0.12.0/shellcheck\nmarkdown: lychee 0.24.2 at /home/you/.cache/rasp/tools/lychee-0.24.2-musl/lychee\n`rasp` finds no problems here\n`rasp lint` also runs the linters of the ecosystems above\nSet up 3 ecosystems in 21ms",
        },
        "In a project that needs no tool:",
        {
          code: "no ecosystem here needs an external tool; run `rasp init --agents` to wire coding agents or `rasp init --ci github` to add a CI workflow\n`rasp` finds no problems here\nLooked for ecosystems in 14ms",
        },
        "rasp also prints settings that fit your project, and you decide whether to add them. For a website it suggests a [web audit](/docs/audit/), for a project with a wrangler file or a deploy job a [deployment](/docs/deployments/). It knows sites made with Astro, Next.js, Nuxt, SvelteKit, Hugo, Eleventy, Docusaurus, VitePress and Jekyll, and folders that are already built. Where Vite, Vue CLI or Create React App only copies a `public` folder, it names the folder they build into:",
        {
          code: 'Astro site in site: to audit every page with Lighthouse, add this to rasp.toml, build the site and run `rasp audit web`\n\n[audit.web]\ndir = "site/dist"',
        },
        "`--agents` prints one line for each change. In a new repository with a `.cursor` folder:",
        {
          code: ".claude/settings.json: added PostToolUse hook `rasp hook claude post-tool`\n.claude/settings.json: added Stop hook `rasp hook claude stop`\n.claude/settings.json: added SessionStart hook `rasp hook claude session-start`\n.mcp.json: added mcpServers.rasp\n.claude/skills/rasp/SKILL.md: created\n.claude/skills/rasp-config/SKILL.md: created\n.claude/skills/rasp-config/references/settings.md: created\n.claude/skills/rasp-migrate/SKILL.md: created\n.claude/skills/rasp-migrate/references/tools.md: created\n.claude/skills/rasp-setup/SKILL.md: created\nCLAUDE.md: added a section about `rasp ci`\n.cursor/hooks.json: added afterFileEdit hook `rasp hook cursor post-tool`\n.cursor/hooks.json: added stop hook `rasp hook cursor stop`\n.cursor/hooks.json: added sessionStart hook `rasp hook cursor session-start`\n.cursor/mcp.json: added mcpServers.rasp\n.agents/skills/rasp/SKILL.md: created\n.agents/skills/rasp-config/SKILL.md: created\n.agents/skills/rasp-config/references/settings.md: created\n.agents/skills/rasp-migrate/SKILL.md: created\n.agents/skills/rasp-migrate/references/tools.md: created\n.agents/skills/rasp-setup/SKILL.md: created\nAGENTS.md: added a section about `rasp ci`\nWrote 22 agent settings in 16ms",
        },
        "Run it again and nothing changes:",
        {
          code: "rasp agent integration already configured, nothing changed\nWrote 0 agent settings in 5ms",
        },
        "`--ci github` prints what it wrote. The workflow runs on pushes to the branch that `origin` has as its default, or `main` when git does not know one:",
        {
          code: ".gitignore: added .rasp/cache/\n.github/workflows/rasp.yml: runs `rasp run ci` on pull requests and pushes to main\nWrote .github/workflows/rasp.yml in 3ms",
        },
        "The workflow it writes, for rasp " + version + ":",
        {
          title: ".github/workflows/rasp.yml",
          code:
            "name: rasp\n\non:\n  pull_request:\n  push:\n    branches: [main]\n\npermissions:\n  contents: read\n\njobs:\n  rasp:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v5\n        with:\n          fetch-depth: 0\n      - uses: pulkitxm/rasp@v" +
            version +
            "\n        with:\n          version: v" +
            version +
            "\n          pipeline: ci",
        },
        "With `--pipeline release --reusable` the job calls the reusable workflow instead:",
        {
          title: ".github/workflows/rasp.yml",
          code:
            "jobs:\n  rasp:\n    uses: pulkitxm/rasp/.github/workflows/rasp.yml@v" +
            version +
            "\n    with:\n      pipeline: release\n      version: v" +
            version,
        },
        "The exit code is `0` on success and `2` on an error: a config file that is not valid JSON or TOML, another workflow of that name without `--force`, a tool that could not be installed (the others still are), or `--pipeline`, `--reusable` or `--force` without `--ci`. It is `1` when `--agents` could not change an instruction file, or when `--local-ci` finds CI files of which it can import nothing, or finds git hooks it would have to overwrite.",
      ],
    },
    {
      title: "Recipes",
      blocks: [
        {
          recipes: [
            {
              command: "rasp init",
              text: "Download the tools this project needs and check it once.",
            },
            {
              command: "rasp init --agents",
              text: "Connect Claude Code and every agent that already has a file in the project.",
            },
            {
              command: "rasp init --agents codex,zed",
              text: "Connect only Codex and Zed.",
            },
            {
              command: "rasp init --agents=all",
              text: "Connect all ten agents.",
            },
            {
              command: "rasp init --ci github",
              text: "Add a workflow that runs the `ci` pipeline on pull requests and pushes to the default branch.",
            },
            {
              command:
                "rasp init --ci github --pipeline release --reusable --force",
              text: "Replace the workflow with one that runs the `release` pipeline through the reusable workflow.",
            },
            {
              command: "rasp init --agents claude --ci github",
              text: "Set up Claude Code and CI in one step.",
            },
            {
              command: "RASP_TOOLS_DIR=/opt/rasp-tools rasp init",
              text: "Put the tools into a shared folder, for example in the image of a CI.",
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
            "`--agents` accepts JSON with comments and trailing commas in existing config files, and keeps them.",
            "A config file that cannot be parsed stops the run with `<path> is not valid JSON; fix it and rerun`, and nothing is written for any agent.",
            "Windsurf and Cline keep MCP servers in user level settings, so `--agents` cannot add `rasp mcp` for them. Add it in the agent's own MCP settings.",
            "The workflow pins the action to the rasp version that wrote it. After you upgrade rasp, rerun with `--force` or edit the two `v` tags by hand.",
            "Plain init needs network access the first time each tool is installed. A tool with no official build for your platform fails with a message that names the `RASP_<TOOL>` variable to point at a local binary.",
          ],
        },
      ],
    },
  ],
  related: [
    { href: "/docs/agents/", label: "Coding agents" },
    { href: "/docs/ci/", label: "CI" },
    { href: "/docs/languages/", label: "Languages" },
    { href: "/docs/pipelines/", label: "Pipelines" },
    { href: "/docs/commands/hook/", label: "rasp hook" },
    { href: "/docs/commands/mcp/", label: "rasp mcp" },
  ],
};

export default guide;
