import type { CommandGuide } from "../commands";

const guide: CommandGuide = {
  group: "Pipelines",
  lead: "`rasp deploy` publishes your project with one command. It runs the checks that have to pass, then your deploy command, then looks whether the site answers. When it does not, `rasp deploy --rollback` goes back. The [deployments guide](/docs/deployments/) explains it step by step and has examples for many hosts.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "You describe the deployment once in `rasp.toml`:",
        {
          title: "rasp.toml",
          code: '[deploy.site]\nbefore = "ci"\nrun = "sh scripts/publish.sh"\ncheck = { url = "https://shop.example/", text = "Welcome to the shop" }',
        },
        "`rasp deploy` then does this, and stops at the first step that fails:",
        {
          numbered: [
            "It looks whether `main` is checked out and everything is committed. `branch` and `clean` change that.",
            "It runs the tasks or pipelines in `before`.",
            "It runs the command in `run`, or the one of a `recipe` for Cloudflare.",
            "It asks the address in `check` until it answers as it should, for up to 60 seconds.",
          ],
        },
      ],
    },
    {
      title: "When to use it",
      blocks: [
        {
          list: [
            "To deploy with one command that everyone on the project can use, on your own machine instead of a hosted CI.",
            "In a git hook or a script, with `--if-new`, to deploy after a merge.",
            "To let a coding agent deploy without telling it how. That needs `agents = true` in the table.",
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
              flag: "[NAME]",
              text: "The deployment, as in `[deploy.NAME]`.",
              default: "the only one, when there is one",
            },
            {
              flag: "--list",
              text: "List the deployments and start none.",
            },
            {
              flag: "--dry-run",
              text: "Print the whole plan and start nothing: the commit, what runs before, the command, the names it needs, the check and the way back. Values are never shown. The exit code is `1` when the deployment would be refused.",
            },
            {
              flag: "--status",
              text: "Print which commit is out, since when and by which run, and how many commits are not out yet.",
            },
            {
              flag: "--rollback",
              text: "Go back to the release that was out before. The guide says [how rasp goes back](/docs/deployments/#back).",
            },
            {
              flag: "--if-new",
              text: "Deploy only when the checked out commit is not out yet. On another branch, when there is nothing new, or for a coding agent without `agents = true`, it says so and exits `0`. With changes that are not committed it exits `2`.",
            },
            {
              flag: "--follow",
              text: "Stay, fetch the branch again and again, and deploy each new commit from a clean checkout of it. This is the answer to a merge on GitHub, which starts no hook on your machine. It needs a git remote and one named branch.",
            },
            {
              flag: "--every <SECONDS>",
              text: "How long `--follow` waits between two looks at the branch.",
              default: "`60`",
            },
            {
              flag: "--json",
              text: "Print `--list`, `--dry-run` or `--status` as JSON.",
            },
            {
              flag: "--config <CONFIG>",
              text: "Read this `rasp.toml` instead of searching for one. Not together with `--follow`.",
            },
          ],
        },
        "`--list`, `--dry-run`, `--status`, `--rollback`, `--if-new` and `--follow` exclude each other.",
      ],
    },
    {
      title: "Exit codes",
      blocks: [
        {
          table: {
            head: ["Exit code", "Meaning"],
            rows: [
              [
                "`0`",
                "It is out and the check passed, or `--if-new` had nothing to do.",
              ],
              [
                "`1`",
                "Something that runs before, the command or the check failed. The message says what is still out, or how to go back when rasp knows an earlier release.",
              ],
              [
                "`2`",
                "It was refused and nothing ran: another branch, a working tree that is not clean, a missing variable, an env file that git tracks, or a `rasp.toml` that is not valid.",
              ],
            ],
          },
        },
      ],
    },
    {
      title: "Recipes",
      blocks: [
        {
          recipes: [
            {
              command: "rasp deploy --dry-run",
              text: "See everything it would do.",
            },
            { command: "rasp deploy", text: "Deploy." },
            {
              command: "rasp deploy site --rollback",
              text: "Go back to the last good release of `site`.",
            },
            {
              command: "rasp deploy --follow --every 300",
              text: "Look at the branch every five minutes and deploy what is new.",
            },
            {
              command: "rasp deploy --status --json | jq -r '.[].out.commit'",
              text: "Print the commits that are out.",
            },
          ],
        },
      ],
    },
  ],
  related: [
    { href: "/docs/deployments/", label: "Deployments guide" },
    { href: "/docs/commands/ci/", label: "rasp ci" },
    { href: "/docs/commands/run/", label: "rasp run" },
    { href: "/docs/commands/hooks/", label: "rasp hooks" },
  ],
};

export default guide;
