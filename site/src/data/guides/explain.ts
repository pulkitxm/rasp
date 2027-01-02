import type { CommandGuide } from "../commands";
import explainMaxLines from "../../../../tests/fixtures/docs/explain-max-lines/output.txt?raw";
import explainUnknown from "../../../../tests/fixtures/docs/explain-unknown/output.txt?raw";

const guide: CommandGuide = {
  group: "Setup",
  lead: "Each finding of `rasp check` ends with the name of a rule. `rasp explain` says what that rule looks for, how strict it is by default, whether rasp can repair the problem, and how to change or silence the rule.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "It knows the rules that [`rasp rules`](/docs/commands/rules/) lists, which are the rules of `rasp check`. The text is part of the program and does not read `rasp.toml`, so it shows the default levels and not yours. [All rules](/docs/rules/) has a longer page for each one.",
        "It also knows the rules of this project, such as `custom/no-legacy-fetch`, and prints what [`[[custom]]`](/docs/configuration/#custom) in `rasp.toml` says about them.",
        "The linters of [`rasp lint`](/docs/commands/lint/) have rules of their own. For these, the answer names the place to look:",
        {
          table: {
            head: ["Rule", "Where it is explained"],
            rows: [
              [
                "A rule of ruff, such as `ruff/F401`",
                "`rasp lint --explain F401`",
              ],
              [
                "A rule of oxlint, such as `eslint/no-debugger`",
                "The page on oxc.rs that the answer names",
              ],
              [
                "A rule whose name starts with `biome/`",
                "Its page under [Rules from Biome](/docs/rules/#biome). The answer names the page of Biome",
              ],
              [
                "A rule of another linter, such as `hadolint/DL3008`, or `typos`",
                "The message beside the finding. rasp has no longer text about it",
              ],
            ],
          },
        },
        "These answers exit `2` too, because nothing was explained.",
      ],
    },
    {
      title: "Arguments",
      blocks: [
        {
          options: [
            {
              flag: "<RULE>",
              text: "A rule id from `rasp rules`, such as `secrets` or `max-lines`, or the id of a rule under `[[custom]]`.",
            },
          ],
        },
      ],
    },
    {
      title: "Output and exit codes",
      blocks: [
        {
          code: explainMaxLines,
        },
        "The exit code is `0` for a known rule. An unknown id prints an error on stderr and exits `2`:",
        {
          code: explainUnknown,
        },
      ],
    },
    {
      title: "Recipes",
      blocks: [
        {
          recipes: [
            {
              command: "rasp explain secrets",
              text: "Read what the secrets rule looks for.",
            },
            {
              command:
                "rasp rules --json | jq -r '.[].id' | xargs -n1 rasp explain",
              text: "Print the explanation of every rule in one go.",
            },
          ],
        },
      ],
    },
  ],
  related: [
    { href: "/docs/rules/", label: "All rules" },
    { href: "/docs/commands/rules/", label: "rasp rules" },
    { href: "/docs/configuration/", label: "Configuration" },
  ],
};

export default guide;
