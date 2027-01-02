import type { CommandGuide } from "../commands";
import planCi from "../../../../tests/fixtures/docs/plan-ci/output.txt?raw";
import planAffected from "../../../../tests/fixtures/docs/plan-affected/output.txt?raw";

const guide: CommandGuide = {
  group: "Pipelines",
  lead: "`rasp plan` shows what `rasp run` would do: which tasks would run, in which order, and which results would come from the cache. It starts no task and writes nothing.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "`rasp plan` takes the same pipeline or task as [rasp run](/docs/commands/run/) and prints the tasks in levels. A task starts after the tasks it needs, which are in the levels above it. In a monorepo a task with `workspaces` is listed once for each package.",
        "Each task gets one of three states:",
        {
          defs: [
            [
              "`cached`",
              "A passing result with this key is stored. `rasp run` would restore it.",
            ],
            [
              "`run`",
              "The task is cacheable but nothing is stored for this key, usually because an input changed.",
            ],
            ["`uncached`", "The task never uses the cache and always runs."],
          ],
        },
        "A task is `uncached` when one of these is true:",
        {
          list: [
            "It is a `run` task or an `audit` step with neither `inputs` nor `cache = true`.",
            "It has `cache = false`.",
            "It is a step with `--staged`, `--process` or `--online`.",
            "It has a pattern in `pass_env`, an output above its folder, or an input that cannot be read.",
            "It is a `run` task without `inputs`, and its manifest names a folder that rasp cannot work out.",
            "It depends on a task that is `uncached`.",
          ],
        },
      ],
    },
    {
      title: "When to use it",
      blocks: [
        {
          list: [
            "To check a new `[tasks.*]` or `[pipelines.*]` table before running it.",
            "To see why a task is not cached, or what a change will rebuild.",
            "To see which packages `--affected` selects in a monorepo.",
            "To feed the graph to a script with `--json`, for example to split tasks across CI jobs.",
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
              flag: "[TARGET]",
              text: "The task or pipeline to plan, such as `release` or `build#web`.",
              default: "`ci`",
            },
            {
              flag: "--affected [<REF>]",
              text: "Plan only workspace tasks for packages changed since `REF` and their dependents. Without a value it compares with `HEAD`.",
            },
            {
              flag: "-j, --parallel <N>",
              text: "The number of tasks at once to show in the first line. It does not change the plan.",
            },
            {
              flag: "--config <CONFIG>",
              text: "Read this `rasp.toml` instead of searching for one.",
            },
            { flag: "--json", text: "Print the plan as JSON instead of text." },
          ],
        },
      ],
    },
    {
      title: "Output",
      blocks: [
        "The first line is a summary. Then come the levels. After `<-` are the tasks that a task needs. This is the plan of the [example for rasp run](/docs/commands/run/#configuration):",
        {
          code: planCi,
        },
        "With `--affected`, a second line names the chosen packages. It says that every package is chosen when a file for the whole workspace changed, such as `rasp.toml` or the lockfile. In this monorepo `web` depends on `@shop/ui`, and only `web` changed:",
        {
          code: planAffected,
        },
        "`--json` prints one object with `target`, `kind` (`pipeline` or `task`), `description`, `parallel`, `failFast`, `affected` (the base, whether `all` packages are in scope, and the `packages` list, or `null`), `levels` and `nodes`. Each node has:",
        {
          defs: [
            [
              "`id`, `task`, `package`",
              "The instance id such as `build#web`, the task name, and the package name or `null`.",
            ],
            ["`dir`", "Where the task runs, relative to the project root."],
            [
              "`command`, `kind`",
              "The command label, and `run`, `step` or `group` for a task with neither.",
            ],
            [
              "`deps`, `level`",
              "The ids it waits for, and its level starting at 1.",
            ],
            [
              "`inputs`, `outputs`",
              "The globs that are hashed and the globs that are stored. `inputs` is `null` when the task itself is never cached: `cache = false`, or a `run` task or an `audit` step with neither `inputs` nor `cache = true`. A task that is uncached for another reason, such as a dependency, still lists its `inputs`, with `key` `null`.",
            ],
            [
              "`key`, `status`",
              "The cache key, or `null`, and `cached`, `run` or `uncached`.",
            ],
            [
              "`reason`",
              "Why the task is `uncached`, such as ``no `inputs` ``, or `null`. The text shows it at the end of the line.",
            ],
          ],
        },
        "The exit code is `0`. An unknown target, an invalid `rasp.toml` or a cycle exits `2` with a `rasp:` message, as `rasp run` does.",
      ],
    },
    {
      title: "Recipes",
      blocks: [
        {
          recipes: [
            {
              command: "rasp plan",
              text: "Show the `ci` pipeline and what is cached.",
            },
            {
              command: "rasp plan release --json",
              text: "Print the `release` graph as JSON.",
            },
            {
              command: "rasp plan build --affected=origin/main",
              text: "List the packages a branch would rebuild.",
            },
            {
              command:
                "rasp plan --json | jq -r '.nodes[] | select(.status != \"cached\") | .id'",
              text: "Print the ids of the tasks that would actually run.",
            },
          ],
        },
      ],
    },
  ],
  related: [
    { href: "/docs/commands/run/", label: "rasp run" },
    { href: "/docs/pipelines/", label: "Pipelines guide" },
    { href: "/docs/commands/tasks/", label: "rasp tasks" },
    { href: "/docs/monorepos/", label: "Monorepos" },
  ],
};

export default guide;
