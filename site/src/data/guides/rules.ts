import type { CommandGuide } from "../commands";
import rulesTable from "../../../../tests/fixtures/docs/rules-table/output.txt?raw";
import rulesJson from "../../../../tests/fixtures/docs/rules-json/output.txt?raw";

const guide: CommandGuide = {
  group: "Setup",
  lead: "`rasp rules` lists the rules of `rasp check`: the name of each one, how strict it is by default, whether rasp can repair the problem, and what it finds. Use it to choose the rules for your `rasp.toml`, or with `--json` to read the list in a script.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "The list is part of the program, so it always fits the version you run. It does not read `rasp.toml`: it shows the levels of the two [presets](/docs/configuration/#preset), `recommended` and `strict`, and not yours. A project without a `rasp.toml` uses `recommended`. Most rules whose name starts with `css-`, `html-` or `json-` are `off` in both, so they run only when you turn them on under `[rules]`.",
        "The rules of the linters behind [`rasp lint`](/docs/commands/lint/), such as `ruff/E501`, are not in the list.",
        "Run [`rasp explain <rule>`](/docs/commands/explain/) to read more about one rule, or open its page under [All rules](/docs/rules/).",
      ],
    },
    {
      title: "Options",
      blocks: [
        {
          options: [
            {
              flag: "--json",
              text: 'Print a JSON array instead of the table. Each entry has `id`, `summary`, `recommended`, `strict` and `fixable`. Levels are `"error"`, `"warn"` or `"off"`.',
            },
          ],
        },
      ],
    },
    {
      title: "Output",
      blocks: [
        "The table has one row per rule: the id, the level in the recommended preset, the level in the strict preset, `fix` when the rule autofixes, and the summary.",
        {
          code: rulesTable,
        },
        "With `--json`:",
        {
          code: rulesJson,
        },
        "The exit code is always `0`.",
      ],
    },
    {
      title: "Recipes",
      blocks: [
        {
          recipes: [
            { command: "rasp rules", text: "Print the table." },
            {
              command:
                "rasp rules --json | jq -r '.[] | select(.fixable) | .id'",
              text: "List the ids of rules that `--fix` can repair.",
            },
            {
              command:
                "rasp rules --json | jq -r '.[] | select(.recommended == \"off\") | .id'",
              text: "List the rules the default preset leaves off, the ones to consider turning on.",
            },
          ],
        },
      ],
    },
  ],
  related: [
    { href: "/docs/rules/", label: "All rules" },
    { href: "/docs/commands/explain/", label: "rasp explain" },
    { href: "/docs/commands/check/", label: "rasp check" },
    { href: "/docs/configuration/", label: "Configuration" },
  ],
};

export default guide;
