import type { CommandGuide } from "../commands";
import ciAgain from "../../../../tests/fixtures/docs/ci-again/output.txt?raw";
import ciFailure from "../../../../tests/fixtures/docs/ci-failure/output.txt?raw";

const guide: CommandGuide = {
  group: "Pipelines",
  lead: "`rasp ci` runs the project's CI on your machine: the `ci` pipeline of `rasp.toml`, with a summary and the time of each task. `rasp ci import` fills that pipeline from the CI a project already has. The [local CI guide](/docs/local-ci/) walks through both on an example.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "`rasp ci` builds the same graph as [`rasp run ci`](/docs/commands/run/): dependencies first, independent tasks in parallel, unchanged tasks from the cache. It differs in what it prints.",
        {
          list: [
            "It prints the output of a task that fails or has findings. `--verbose` prints all of it.",
            "One `rasp ci` runs in a project at a time. A second one waits, then takes what it can from the cache.",
            "It ends with a table of every task, its state and its time, and the command that runs a failed task alone.",
            "A task whose files, environment and `rasp.toml` are the ones it last passed with comes from the cache, also after you commit them.",
            "When a task runs again, the line under it says [why](/docs/pipelines/#why-a-task-ran-again), such as `ran again: src/cart.ts changed`. `--report json=PATH` lists every reason.",
          ],
        },
        "Imported tasks are cached, except those that read git, look something up that changes by the day, or upload files that git does not ignore or whose folder is not a known build folder. A task you write is cached when it says `cache = true` or lists `inputs`. When a task fails, its earlier pass for the same files is dropped.",
      ],
    },
    {
      title: "Options",
      blocks: [
        {
          options: [
            {
              flag: "--job <NAME>",
              text: "Run one task of the pipeline and what it depends on, or every task that was imported from the hosted CI job of this name. Repeatable.",
            },
            {
              flag: "--push",
              text: "Check what a push sends: read git's refs from stdin, or compare with the upstream branch, and limit the run to what changed since then. A pushed tag runs the `release` pipeline when there is one, and the whole `ci` pipeline otherwise. The pre-push hook runs this. Not together with `--job`, `--affected` or `--report`.",
            },
            {
              flag: "--record",
              text: "After a pass of the whole pipeline on a clean commit, write a commit status on GitHub that hosted CI can trust. It needs a token in `RASP_GITHUB_TOKEN`, `GITHUB_TOKEN` or `GH_TOKEN`. `record = true` under `[ci]` does the same on every run. Not together with `--job` or `--affected`. [Read this first](/docs/local-ci/#record).",
            },
            {
              flag: "--verbose",
              text: "Print the output of every task, not only of those that fail.",
            },
            {
              flag: "--affected [<REF>]",
              text: "Limit workspace tasks to the packages changed since `REF` and those that depend on them, and the built-in steps to what changed. Without a value it compares with `HEAD`.",
            },
            {
              flag: "-j, --parallel <N>",
              text: "Run at most `N` tasks at once.",
              default: "the pipeline's `parallel`, or the number of CPUs",
            },
            {
              flag: "--force",
              text: "Run every task, whatever passed before.",
            },
            { flag: "--no-cache", text: "Reuse and store no results." },
            {
              flag: "--fail-fast, --no-fail-fast",
              text: "Stop starting tasks after the first failure, or keep going.",
              default: "the pipeline's `fail_fast`",
            },
            {
              flag: "--report <FORMAT=PATH>",
              text: "Write a report file, as [`rasp run`](/docs/commands/run/) does.",
            },
            {
              flag: "--config <CONFIG>",
              text: "Read this `rasp.toml` instead of searching for one.",
            },
          ],
        },
        { h3: "rasp ci import" },
        {
          options: [
            {
              flag: "--dry-run",
              text: "Print the change to `rasp.toml` as a diff and write nothing.",
            },
            {
              flag: "--from <ORIGIN,...>",
              text: "Read only these: `github`, `gitlab`, `make`, `just`, `task` or `npm`.",
              default:
                "GitHub Actions and GitLab CI, or the first task runner file when there is no hosted CI rasp can import",
            },
          ],
        },
        { h3: "rasp ci verify" },
        "Exits 0 when someone recorded a pass for exactly the files checked out here, with the same pipeline and rasp version, and 1 otherwise. The rasp action runs it when `trust-local` is set.",
        {
          options: [
            {
              flag: "--trusted <LOGIN,...>",
              text: "Count only results these GitHub users recorded.",
              default: "every person who may write to the repository",
            },
            {
              flag: "--same-os",
              text: "Count only results from the operating system and processor this runs on.",
            },
            {
              flag: "--config <CONFIG>",
              text: "Read this `rasp.toml` instead of searching for one.",
            },
          ],
        },
      ],
    },
    {
      title: "Output and exit codes",
      blocks: [
        "A failure shows its output, the tasks that could not run because of it, and how to run it again:",
        { code: ciFailure },
        "A second run takes the tasks from the cache:",
        { code: ciAgain },
        {
          table: {
            head: ["Exit code", "Meaning"],
            rows: [
              ["`0`", "Every task passed, now or from the cache."],
              ["`1`", "At least one task failed."],
              [
                "`2`",
                "rasp could not start: an invalid `rasp.toml`, an unknown job, a CI file that is not valid YAML, or no CI rasp can import.",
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
              command: "rasp ci import --dry-run",
              text: "See what the import would add to `rasp.toml`.",
            },
            {
              command: "rasp ci import --from make",
              text: "Import the check targets of the Makefile, even when there are workflows.",
            },
            { command: "rasp ci", text: "Run everything." },
            {
              command: "rasp ci --job test --verbose",
              text: "Run one hosted CI job and watch its output.",
            },
            {
              command: "rasp ci --affected origin/main",
              text: "Narrow tasks with `workspaces` and the built-in steps to what the branch touches. Imported tasks run whole until you give them `workspaces`.",
            },
            {
              command: "rasp ci --record",
              text: "Let hosted CI skip the pipeline for this commit when it passes here.",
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
            "Tasks run on your machine with the tools installed there. An imported job that needs another system, a service container or a secret stays out of the pipeline.",
            "rasp cannot see files git ignores, such as `.env`, unless `inputs` names them, or what a task reads over the network. Use `--force` after changing one.",
            "The import leaves out commands it does not know and scripts it cannot follow. Name them in [`allow` under `[ci]`](/docs/local-ci/#allow) and import again.",
            "Without a `ci` pipeline in `rasp.toml`, `rasp ci` runs `check`, `fmt` and `lint`.",
            "A task that starts `rasp ci` again is stopped with an error instead of looping.",
          ],
        },
      ],
    },
  ],
  related: [
    { href: "/docs/local-ci/", label: "Local CI guide" },
    { href: "/docs/pipelines/", label: "Pipelines guide" },
    { href: "/docs/commands/run/", label: "rasp run" },
    { href: "/docs/hooks/", label: "Git hooks" },
    { href: "/docs/ci/", label: "Hosted CI" },
  ],
};

export default guide;
