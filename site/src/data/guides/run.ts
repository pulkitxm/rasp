import type { CommandGuide } from "../commands";
import runCached from "../../../../tests/fixtures/docs/run-cached/output.txt?raw";
import runFailure from "../../../../tests/fixtures/docs/run-failure/output.txt?raw";

const guide: CommandGuide = {
  group: "Pipelines",
  lead: "`rasp run` runs the tasks of your project, such as build, test and lint, with one command. You write them in `rasp.toml`. rasp runs them in the right order, several at a time, and skips a task when nothing it reads has changed.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "A task is one command, such as `npm test`. A pipeline is a list of tasks with a name. Name one of them:",
        {
          table: {
            head: ["You write", "rasp runs"],
            rows: [
              [
                "`rasp run`",
                "The pipeline `ci`. Until you write your own, it is `check`, `fmt` and `lint`.",
              ],
              ["`rasp run release`", "The pipeline or task named `release`."],
              [
                "`rasp run lint`",
                "A built-in step. `check`, `lint`, `fmt`, `spell`, `loc`, `env`, `schema` and `audit` work with no configuration.",
              ],
              [
                "`rasp run build#web`",
                "The task `build` for the package `web` of a [monorepo](/docs/monorepos/).",
              ],
            ],
          },
        },
        "What happens then:",
        {
          numbered: [
            "rasp reads the nearest `rasp.toml`. Its folder is the project root. Without one, the root is the top of the git repository.",
            "It adds the tasks that yours depend on, named in `deps`. In a monorepo a task with `workspaces` runs once for each package.",
            "It starts each task as soon as its dependencies have passed. Tasks that do not depend on each other run at the same time.",
            "It skips a task when it passed before with the same inputs. The task is then marked `cached`, its output is printed again and the files it made are put back.",
            "It prints the output of a task when the task ends, so the output of two tasks is never mixed.",
          ],
        },
        { h3: "Good to know" },
        {
          list: [
            "A `run` command goes to `sh -c`, or to the `shell` of the task, and cannot ask for input. On Windows, rasp uses the `sh.exe` from `PATH` or from Git.",
            "A built-in step fails on errors. Warnings are printed and do not fail it.",
            "Results are kept in `.rasp/cache`. They count for the same task, the same contents of its inputs, the same results of its dependencies, the same `rasp.toml` and the same rasp version. The [pipelines guide](/docs/pipelines/#caching) lists everything that counts.",
            "Tasks that wait for each other are an error that names the loop, such as `task dependency cycle: a -> b -> a`.",
          ],
        },
      ],
    },
    {
      title: "When to use it",
      blocks: [
        {
          list: [
            "As the one command your CI runs, so local and CI runs do the same work.",
            "To replace a Makefile, npm scripts or a task runner when you want dependencies, parallelism and caching without another tool.",
            "In a monorepo, to build and test only the packages a change touches with `--affected`.",
          ],
        },
        "Run a single check directly when you are iterating on it: `rasp check` or `rasp lint` prints richer output than the same step inside a pipeline. Use `rasp run` when you want the whole set, the cache or a report.",
      ],
    },
    {
      title: "Options",
      blocks: [
        { h3: "What to run" },
        {
          options: [
            {
              flag: "[TARGET]",
              text: "The task or pipeline to run: a pipeline name, a task name, a built-in step or `task#package`.",
              default: "`ci`",
            },
            {
              flag: "--affected [<REF>]",
              text: "Limit workspace tasks to packages changed since `REF` and the packages that depend on them, and pass `--affected=REF` to the built-in `check`, `lint`, `fmt` and `spell` steps. In a project without workspaces the steps get `--changed=REF`. Without a value it compares with `HEAD`.",
            },
            {
              flag: "--config <CONFIG>",
              text: "Read this `rasp.toml`, under any name, instead of searching for one. Its directory becomes the project root. The built-in steps read it too, in place of the `rasp.toml` beside it, and a `rasp.toml` in a folder below still counts there. Only `loc` has no such option. A `run` command does not: write `rasp deadcode --config team.toml` there.",
            },
          ],
        },
        { h3: "Scheduling" },
        {
          options: [
            {
              flag: "-j, --parallel <N>",
              text: "Run at most `N` tasks at once. Wins over the pipeline's `parallel` key.",
              default: "the pipeline's `parallel`, or the number of CPUs",
            },
            {
              flag: "--fail-fast",
              text: "Stop starting new tasks after the first failure. Tasks already running finish.",
            },
            {
              flag: "--no-fail-fast",
              text: "Keep running every task that does not depend on a failed one.",
            },
          ],
        },
        "Without either flag, the `fail_fast` key of the pipeline decides. Its default is `true`. The built-in `ci` pipeline has `false`, so you see every problem in one run. A single task stops at the first failure.",
        { h3: "Cache" },
        {
          options: [
            {
              flag: "--force",
              text: "Ignore stored results and run every task. Passing results are still written, so the next run can hit them.",
            },
            { flag: "--no-cache", text: "Reuse and store no results." },
          ],
        },
        { h3: "Output" },
        {
          options: [
            {
              flag: "--report <FORMAT=PATH>",
              text: "Write a report file after the run. `FORMAT` is `junit` (or `xml`), `sarif`, `gitlab` (or `codequality`, `code-quality`), `json` or `markdown` (or `md`, `summary`). Repeat the flag for more files. Paths start in the current folder, and missing folders are created.",
            },
            {
              flag: "--quiet",
              text: "Print one line per task and the summary, without task logs. There is no short `-q` form.",
            },
          ],
        },
      ],
    },
    {
      title: "Configuration",
      blocks: [
        "This `rasp.toml` has a pipeline that checks, builds and tests a project:",
        {
          title: "rasp.toml",
          code: '[tasks.build]\ndescription = "Bundle the app"\nrun = "npm run build"\ninputs = ["src/**", "package.json"]\noutputs = ["dist/**"]\n\n[tasks.test]\nrun = "npm test"\ndeps = ["build"]\ninputs = ["src/**", "tests/**"]\n\n[tasks.typos]\nstep = "spell"\nargs = ["src"]\n\n[pipelines.ci]\ndescription = "Checks, build and tests"\ntasks = ["check", "fmt", "typos", "test"]\nparallel = 4',
        },
        "`test` needs `build`, so `build` runs too, although the pipeline does not list it. `inputs` are the files a task reads, and `outputs` are the files it makes. The [pipelines guide](/docs/pipelines/#task-keys) explains every key. rasp rejects a key it does not know and lists the valid ones.",
      ],
    },
    {
      title: "Output and exit codes",
      blocks: [
        "Each task prints one line when it ends, with its output below it. When nothing has changed, a second run takes every task from the cache:",
        {
          code: runCached,
        },
        "When a task fails, the tasks that need it are skipped, and rasp says why. Here the pipeline `release` has a task `flaky` that fails:",
        {
          code: runFailure,
        },
        {
          table: {
            head: ["Exit code", "Meaning"],
            rows: [
              ["`0`", "Every task passed or was restored from the cache."],
              ["`1`", "At least one task failed."],
              [
                "`2`",
                "rasp could not start the run: an unknown target, an invalid `rasp.toml`, a dependency cycle or a bad `--report` value. The message starts with `rasp:`.",
              ],
            ],
          },
        },
        "Inside GitHub Actions, rasp shows each finding at its line in the pull request and writes a table of the tasks into the job summary. The [CI guide](/docs/ci/) shows how to set it up.",
      ],
    },
    {
      title: "Variables a task can read",
      blocks: [
        "Every `run` command sees these variables, on top of the task's `env` table:",
        {
          defs: [
            ["`RASP_TASK`", "The task name, such as `build`."],
            [
              "`RASP_TASK_ID`",
              "The instance id, such as `build#web` in a workspace task.",
            ],
            ["`RASP_ROOT`", "The project root."],
            ["`RASP_PACKAGE`", "The package name, in workspace tasks only."],
            [
              "`RASP_PACKAGE_DIR`",
              "The package directory, in workspace tasks only.",
            ],
          ],
        },
        "`RASP_CACHE_DIR` moves the cache. A relative value starts at the project root.",
        "`rasp run` does not pass `RASP_GITHUB_TOKEN` on to a task, unless the task names it in `pass_env`.",
      ],
    },
    {
      title: "Recipes",
      blocks: [
        {
          recipes: [
            { command: "rasp run", text: "Run the `ci` pipeline." },
            {
              command: "rasp run release",
              text: "Run the pipeline or task named `release`.",
            },
            {
              command: "rasp run lint",
              text: "Run one built-in step with no configuration.",
            },
            {
              command: "rasp run build#web",
              text: "Build one workspace package and the packages it depends on.",
            },
            {
              command: "rasp run --affected=origin/main -j 4",
              text: "In a monorepo, run only what a branch touches, four tasks at a time.",
            },
            {
              command:
                "rasp run --report junit=reports/rasp.xml --report markdown=reports/summary.md",
              text: "Write a JUnit file for the CI test view and a markdown summary.",
            },
            {
              command: "rasp run --force",
              text: "Run everything again after a change rasp cannot see, such as new data behind a network address.",
            },
            {
              command: "rasp run --no-fail-fast --quiet",
              text: "Report every failure in one short run.",
            },
          ],
        },
      ],
    },
    {
      title: "What it replaces",
      blocks: [
        "`rasp run` does the main work of Turborepo, Nx and Lerna as task runners: tasks that depend on each other across packages, a cache by file contents, tasks at the same time, and runs for changed packages only. It also replaces simple Makefiles and chains of npm scripts.",
        "The cache is on the local disk. Machines do not share it, so a hosted CI has to keep `.rasp/cache` between jobs. The [rasp action](/docs/ci/#the-rasp-action) does that for you.",
      ],
    },
    {
      title: "Limits and troubleshooting",
      blocks: [
        {
          list: [
            "A `run` task without `inputs` runs every time. Add `inputs`, or `cache = true` to count every file in its folder.",
            "A task that depends on a task without a cache is not cached either.",
            "Files that git ignores do not count as inputs, unless `inputs` names one in full, such as `.env`. If a task reads a generated file that git ignores, let it depend on the task that writes the file.",
            "Run `rasp plan` to see the graph, what would run and what is cached, without running anything.",
          ],
        },
      ],
    },
  ],
  related: [
    { href: "/docs/pipelines/", label: "Pipelines guide" },
    { href: "/docs/ci/", label: "CI guide" },
    { href: "/docs/commands/ci/", label: "rasp ci" },
    { href: "/docs/commands/plan/", label: "rasp plan" },
    { href: "/docs/commands/tasks/", label: "rasp tasks" },
    { href: "/docs/commands/cache/", label: "rasp cache" },
    { href: "/docs/monorepos/", label: "Monorepos" },
  ],
};

export default guide;
