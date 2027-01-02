import type { CommandGuide } from "../commands";

const guide: CommandGuide = {
  group: "Hooks and monorepos",
  lead: "A monorepo is one repository with several packages. `rasp workspaces` lists the packages and shows which one depends on which. With `--affected` it lists only the packages that a change touches, and those that depend on them. `rasp check --affected` and `rasp run --affected` work on the same packages.",
  sections: [
    {
      title: "How it works",
      blocks: [
        "rasp reads the workspace files you already have, so there is nothing to configure. It looks in the current folder and the folders above it, up to the top of the git repository, for one of these:",
        {
          list: [
            "`pnpm-workspace.yaml`, or `workspaces` in `package.json` for npm, yarn and bun",
            "`[workspace]` in `Cargo.toml`",
            "`go.work`",
            "`[tool.uv.workspace]` in `pyproject.toml`",
            "`nx.json`",
          ],
        },
        "Then it reads the manifest of each package, such as its `package.json`, and keeps the dependencies on other packages of the workspace.",
        "One repository can mix them. A folder with a `package.json` and a `Cargo.toml` is one package with two kinds, and rasp knows it by both names.",
        "The [monorepos guide](/docs/monorepos/) says which files are read for each manager and how `--affected` decides what changed.",
      ],
    },
    {
      title: "When to use it",
      blocks: [
        {
          list: [
            "To check that rasp sees every package and the dependencies you expect before you rely on `--affected`.",
            "To print the packages a branch affects, for a CI matrix or a deploy script.",
            "To get the package graph as JSON for another tool.",
          ],
        },
        "In a repository without a workspace config it fails with an error. Single-package projects do not need it.",
      ],
    },
    {
      title: "Options",
      blocks: [
        {
          options: [
            {
              flag: "--affected [<REF>]",
              text: "Only list packages changed since `REF` and every package that depends on them, directly or not. Changed packages are marked `changed`. Pass the ref with `=`, as in `--affected=origin/main`.",
              default: "`HEAD` when the flag has no value",
            },
            {
              flag: "--json",
              text: "Print the workspace as JSON. With `--affected` the JSON gets an extra `affected` object.",
            },
          ],
        },
      ],
    },
    {
      title: "Output and exit codes",
      blocks: [
        "The first line names the managers, the root and any tools. Each package line has the name, the path, its kinds and, after `->`, the packages it depends on:",
        {
          code: "pnpm workspace at /work/acme (turbo)\n  @acme/web    apps/web        pnpm  -> @acme/ui\n  @acme/ui     packages/ui     pnpm  -> @acme/utils\n  @acme/utils  packages/utils  pnpm\nFound 3 packages in 6ms",
        },
        "With `--affected` after an edit in `packages/ui`:",
        {
          code: "pnpm workspace at /work/acme (turbo)\n  @acme/web  apps/web     pnpm  -> @acme/ui\n  @acme/ui   packages/ui  pnpm  -> @acme/utils  changed\n2 packages affected by 1 changed file since HEAD\nChecked 3 packages in 18ms",
        },
        "If a workspace-wide file such as a lockfile changed, every package is listed and the line under them says `a workspace-wide file changed since HEAD`.",
        "`--json` prints `root`, `managers`, `tools` and `packages`. Each package has `name`, `path`, `kinds`, `dependencies`, `dependents`, and `aliases` when it has more than one name. With `--affected` there is also:",
        {
          lang: "json",
          code: '"affected": {\n  "base": "HEAD",\n  "all": false,\n  "changed_files": 1,\n  "changed": ["@acme/ui"],\n  "packages": ["@acme/web", "@acme/ui"]\n}',
        },
        "`changed` holds the packages that contain a changed file, and `packages` adds their dependents. `all` is `true` when a workspace-wide file changed.",
        "The exit code is `0` when a workspace is found and `2` when none is found or a manifest cannot be parsed.",
      ],
    },
    {
      title: "Recipes",
      blocks: [
        {
          recipes: [
            {
              command: "rasp workspaces",
              text: "List every package and its dependencies.",
            },
            {
              command: "rasp workspaces --affected",
              text: "List what your uncommitted and untracked changes affect.",
            },
            {
              command: "rasp workspaces --affected=origin/main",
              text: "List what your branch affects compared with `origin/main`.",
            },
            {
              command:
                "rasp workspaces --json --affected=origin/main | jq -r '.affected.packages[]'",
              text: "Print one affected package name per line for a script.",
            },
            {
              command:
                "rasp workspaces --json | jq '.packages[] | select(.dependents == []) | .name'",
              text: "Find the packages nothing else depends on, usually your apps.",
            },
            {
              command: "rasp check --affected=origin/main",
              text: "Check only the files in the affected packages.",
            },
          ],
        },
      ],
    },
    {
      title: "Limits and troubleshooting",
      blocks: [
        {
          defs: [
            [
              "`no workspace found from ...`",
              "rasp found no workspace config between the current directory and the repository root. Run it from inside the monorepo, and check that the root config lists your packages.",
            ],
            [
              "A package is missing",
              "Its directory must match a member glob and contain the manifest for that manager: package.json, Cargo.toml, pyproject.toml, go.mod or project.json. A Cargo member without `[package] name` is skipped.",
            ],
            [
              "A dependency is missing",
              "Only dependencies on other members show up. External packages such as `react` are left out on purpose.",
            ],
          ],
        },
        "Nx projects get their dependencies from `implicitDependencies` in project.json. Dependencies Nx infers from imports are not read.",
      ],
    },
  ],
  related: [
    { href: "/docs/monorepos/", label: "Monorepos" },
    { href: "/docs/commands/new/", label: "rasp new" },
    { href: "/docs/commands/run/", label: "rasp run" },
    { href: "/docs/commands/check/", label: "rasp check" },
  ],
};

export default guide;
