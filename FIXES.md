# PIP: rasp run, rasp plan, rasp tasks and the workspaces

Base c1f7ce4673daa4e6a937c5eea334bd3651c401fd of train-ci-parts, branch pipeline-far, later merged with train-ci-parts and with origin/main 2a97034 (#982), whose files are the same.

## Faults and fixes

"Wrong hit" is a task that must run and was taken from the cache. To see one: write the `rasp.toml`, run `rasp run`, make the change, run `rasp run` again; before the fix it says `cached`.

Wrong hits, all fixed:

1. `inputs = ["src/"]`, `["pk/*/src"]` or `["."]`: a file below changed. The same names in `outputs` were not stored.
2. `inputs = ["../shared/**"]` or an absolute path: these files were never read.
3. `inputs = [".env"]` with `.env` in `.gitignore`: a file named in full was left out because git ignores it.
4. A folder that is a link: the files behind it were not read.
5. `pass_env = ["A"]`: `A` empty and `A` not set were the same.
6. `pass_env = ["API_*"]` and an output such as `../dist/**` did nothing, without a word. rasp has no patterns there, so such a task is not cached now and rasp says why.
7. A `rasp.toml` above the project (rasp reads its lint and format settings) changed.
8. A lock file, a root `package.json`, a root `tsconfig.json` and the like changed, for a task with `workspaces`. turbo and nx run the tasks again.
9. A package moved to another folder.
10. Built-in steps: a tool config above the folder or in the home folder, a variable such as `SHELLCHECK_OPTS`, another version of a tool, a file that `args` names, the base of `--changed`, `--staged`, `--process` and `--online`, an ignored `.env` for `env`, a crate beside the one that clippy checks.
11. `step = "audit"` looks at `dist`, which git ignores, and was kept from the cache. It runs every time now unless `cache = true`.

Other faults, all fixed:

12. Outputs came back without the mode bits, without links and without empty folders. A script in `dist` could not be run after a hit.
13. `^build` did not wait for a package behind one that has no `build` (a -> b -> c, `workspaces = ["a", "c"]`). pnpm and turbo wait.
14. A named pipe in the folder made `rasp run` hang for ever, and a socket kept every task out of the cache.
15. `workspaces = ["aps/*"]` that picks nothing passed with 0 tasks. It is an error now (exit 2), and so is a bad glob.
16. The package at the root was never among the changed and affected ones, so `rasp lint --affected` left its files out.
17. A changed `ruff.toml`, `eslint.config.js`, `.editorconfig` and the like at the root affected no package.
18. `rasp plan` needed time that grew with the square of the packages: 400 packages 23 s before, 0.6 s after (debug build).
19. Packages that rasp did not find (see the table): crates that a member depends on by `path` (cargo makes them members) and the rule of `exclude`, hidden folders that a pattern names (`.github/actions/*`, `examples/.*/*`), folders called `target`, `x` itself for `x/**`, the workspaces of a yarn workspace.
20. `"nested": "file:./nested"` led to another package of the same name.
21. A module outside the root (`use ../lib` in `go.work`) was never affected by its files.

## Projects

Official: npm 10 `@npmcli/map-workspaces`, `pnpm ls -r --json`, `yarn workspaces list --json -v`, bun.lock, `cargo metadata --no-deps`, `uv workspace metadata` and uv.lock, `go list -m` with the imports of each module. The package at the root of pnpm, yarn and bun is not counted as missing: rasp leaves it out, as its documentation says.

| Project | Commit | Official: packages, dependencies | Missing before (packages, dependencies) | Missing after |
|---|---|---|---|---|
| apache/datafusion | `6a65391a2b7f` | cargo 51, 328; uv 3, 0 | cargo 0, 0; uv 0, 0 | cargo 0, 0; uv 0, 0 |
| apollographql/apollo-server | `a1803e74b803` | npm 6, 8 | npm 0, 0 | npm 0, 0 |
| astral-sh/ruff | `4372a5d3a0ed` | cargo 56, 369 | cargo 0, 0 | cargo 0, 0 |
| astral-sh/uv | `26bb5c78b06c` | cargo 91, 1075 | cargo 0, 0 | cargo 0, 0 |
| babel/babel | `47844bcdf682` | npm 160, 784; yarn 161, 786 | npm 0, 0; yarn 0, 0 | npm 0, 0; yarn 0, 0 |
| bevyengine/bevy | `e715d2d183c4` | cargo 101, 795 | cargo 12, 0 | cargo 0, 0 |
| biomejs/biome | `21aa8d232fdd` | pnpm 22, 25; cargo 114, 1111 | pnpm 0, 0; cargo 0, 0 | pnpm 0, 0; cargo 0, 0 |
| BurntSushi/ripgrep | `496a9db8afad` | cargo 10, 17 | cargo 0, 0 | cargo 0, 0 |
| bytecodealliance/wasmtime | `2984ebe33cde` | cargo 94, 252 | cargo 59, not counted | cargo 0, 0 |
| clap-rs/clap | `275db34ea9ac` | cargo 8, 9 | cargo 0, 0 | cargo 0, 0 |
| drizzle-team/drizzle-orm | `3bcb6a27ec1f` | pnpm 10, 13 | pnpm 0, 0 | pnpm 0, 0 |
| elastic/eui | `f771bb22acff` | npm 12, 15; yarn 13, 15 | npm 0, 0; yarn 0, 0 | npm 0, 0; yarn 0, 0 |
| excalidraw/excalidraw | `c2afe49b0c37` | pnpm | not compared | not compared |
| facebook/docusaurus | `a6c9d9316f02` | pnpm 48, 233 | pnpm 0, 0 | pnpm 0, 0 |
| facebook/lexical | `327711e55dbc` | pnpm 44, 225 | pnpm 0, 0 | pnpm 0, 0 |
| grafana/grafana | `135da22061b1` | pnpm 25, 77; go 44, 91 | pnpm 0, 13; go 0, 2 | pnpm 0, 13; go 0, 2 |
| honojs/middleware | `b8db150b903c` | pnpm 42, 1 | pnpm 1, 0 | pnpm 0, 0 |
| jestjs/jest | `9284e9fa2052` | npm 70, 285; yarn 71, 293 | npm 0, 0; yarn 0, 0 | npm 0, 0; yarn 0, 0 |
| kubernetes/kubernetes | `83ac48fc3a61` | go 36, 145 | go 0, 0 | go 0, 0 |
| launchbadge/sqlx | `b509740f5f65` | cargo 30, 50 | cargo 6, 0 | cargo 0, 0 |
| lerna/lerna | `28d09c00e46d` | npm 3, 0 | npm 0, 0 | npm 0, 0 |
| marimo-team/marimo | `ac497c139e89` | pnpm 9, 7 | pnpm 0, 0 | pnpm 0, 0 |
| microsoft/agent-framework/python | `7e23e3f1c7e8` | uv 48, 104 | uv 0, 0 | uv 0, 0 |
| modelcontextprotocol/python-sdk | `528341bdd3b0` | uv 17, 17 | uv 0, 0 | uv 0, 0 |
| mui/material-ui | `aa71dfeb7895` | pnpm 31, 40 | pnpm 0, 0 | pnpm 0, 0 |
| napi-rs/napi-rs | `a0fe27d5d677` | npm 12, 15; yarn 13, 16; cargo 17, 36 | npm 0, 0; yarn 0, 0; cargo 0, 0 | npm 0, 0; yarn 0, 0; cargo 0, 0 |
| nestjs/nest | `ae947f4d266f` | npm 10, 24 | npm 0, 0 | npm 0, 0 |
| npm/cli | `7acc37758c66` | npm 16, 12 | npm 0, 0 | npm 0, 0 |
| nrwl/nx-examples | `085e2d6d59c3` | npm 17, 26 | npm 0, 0 | npm 0, 0 |
| openai/codex | `2c3aa99b28a4` | pnpm 4, 0 | pnpm 0, 0 | pnpm 0, 0 |
| openai/codex/codex-rs | `2c3aa99b28a4` | cargo 182, 1339 | cargo 5, 0 | cargo 0, 0 |
| prisma/prisma | `2708915d16ce` | pnpm 138, 1592 | pnpm 0, 0 | pnpm 0, 0 |
| pydantic/pydantic | `ebc393a05d1a` | uv 2, 1 | uv 0, 0 | uv 0, 0 |
| pydantic/pydantic-ai | `4d81a9c27e31` | uv 8, 11 | uv 0, 0 | uv 0, 0 |
| run-llama/workflows-py | `cd0e61755737` | pnpm 14, 12; uv 14, 27 | pnpm 0, 0; uv 0, 0 | pnpm 0, 0; uv 0, 0 |
| rust-lang/cargo | `02e765c49a63` | cargo 28, 37 | cargo 0, 0 | cargo 0, 0 |
| rust-lang/rust-analyzer | `7a25ec2e3a79` | cargo 47, 225 | cargo 1, 0 | cargo 0, 0 |
| sst/opencode | `749499592f03` | npm 36, 85; bun 37, 88 | npm 0, 0; bun 0, 0 | npm 0, 0; bun 0, 0 |
| sveltejs/svelte | `2185d00b751f` | pnpm 3, 2 | pnpm 0, 0 | pnpm 0, 0 |
| swc-project/swc | `65fc676f5910` | pnpm 64, 6; npm 63, 4; cargo 133, 721 | pnpm 0, 0; npm 0, 0; cargo 0, 0 | pnpm 0, 0; npm 0, 0; cargo 0, 0 |
| tailwindlabs/tailwindcss | `4a74dde2ee97` | pnpm 30, 41; cargo 4, 3 | pnpm 0, 0; cargo 0, 0 | pnpm 0, 0; cargo 0, 0 |
| TanStack/query | `591530f5225c` | pnpm 206, 576 | pnpm 0, 0 | pnpm 0, 0 |
| tokio-rs/axum | `de3d9b5265bc` | cargo 5, 14 | cargo 0, 0 | cargo 0, 0 |
| tokio-rs/tokio | `5b726c6fd0b0` | cargo 10, 10 | cargo 0, 0 | cargo 0, 0 |
| trpc/trpc | `cc244082da13` | pnpm 55, 128 | pnpm 8, 0 | pnpm 0, 0 |
| typescript-eslint/typescript-eslint | `e41153d5493f` | pnpm 20, 63; npm 19, 55 | pnpm 0, 0; npm 0, 0 | pnpm 0, 0; npm 0, 0 |
| vercel/turborepo | `be504030ff0b` | pnpm 20, 42; cargo 95, 546 | pnpm 0, 0; cargo 0, 0 | pnpm 0, 0; cargo 0, 0 |
| vitejs/vite | `744c1c3c6a98` | pnpm 305, 177 | pnpm 3, 4 | pnpm 0, 2 |
| vuejs/core | `2f58b1377667` | pnpm 18, 33 | pnpm 0, 0 | pnpm 0, 0 |
| withastro/astro | `828cedfc8053` | pnpm 620, 1182 | pnpm 0, 0 | pnpm 0, 0 |
| yarnpkg/berry | `195744d1cae6` | npm 45, 178; yarn 49, 208 | npm 0, 0; yarn 3, 0 | npm 0, 0; yarn 0, 0 |

grafana: rasp lists the root as the Go module, so what the root `package.json` needs is not shown; the two Go edges are imports that no `require` names. vite: two packages share one name; rasp leads each to its own folder, only the comparison by name sees a difference. excalidraw: its folders ask for pnpm 11, which refuses `pnpm ls` here; the packages of rasp are those of `pnpm-workspace.yaml`.

charmbracelet/x, dagger/dagger, elysiajs/eden, gofiber/contrib, googleapis/google-cloud-go and hashicorp/consul were cloned too, but have no workspace at their root.

## Random changes

A small monorepo with random tasks (run tasks with inputs, outputs, `^` dependencies, `pass_env`, `cwd`, and built-in steps) and random changes: files written, removed, moved, linked, ignored, committed, variables, lock files, tool configs, `rasp.toml`, dependencies, outputs removed or edited. After each change `rasp run` is compared with `rasp run --no-cache` in a fresh copy: exit code, result and text of each task, every output file, and `rasp plan` with what the run took from the cache.

| | States | Different |
|---|---|---|
| before | 1300 | 37 |
| after | 3897 | 0 |

`rasp workspaces --affected` and `rasp plan --affected` against `pnpm ls --filter "...[HEAD]"` after random changes: 798 states, 0 different.

On 23 of the projects, a pipeline of the steps fmt, spell, lint, loc, schema, env and check and one task for each package was compared in the same way after random edits, removals and mode changes: 294 states, 0 different. The other projects were too large for the time, or a change did not end in it.

Order: `rasp plan` over `build` with `^build` and `test` after it, on the 34 projects whose packages do not form a circle: no task stands before one it needs.

## Known differences

- A package task without a `^` dependency does not run again when only a package it depends on changed. turbo does the same.
- Files of an older output that the stored result does not have are left where they are. turbo does the same.
- An `outputs` glob that matches nothing is not reported.
- A variable that is read but not listed in `pass_env`, and the tools of a `run` task, are not in the key; the documentation says so.
- The key of a step holds the size and the time of the installed tools it may start, so a cache carried to another machine can miss where it could hit.
- `creates = ["node_modules"]` looks at the folder itself, not at the files deep inside.
- `^build` over packages that need each other in a circle (16 of the 51 projects, mostly through dev dependencies: babel, jest, nest, tokio, axum) is an error that names the circle, as in turbo. `pnpm -r run` warns and goes on.
- The members of `pnpm-workspace.yaml` that lie outside the root (`../x`) are not listed.
- The step `lint`, `check` or `schema` of a package looks at the whole project, so a change in any package runs it again. rasp cannot tell which other files a linter opens (a crate beside it, an import, a link).
- Two Go modules where one imports the other without a `require` (grafana) have no edge.

## For others

- `bench.py count` does not count `rasp run`, `rasp plan`, `rasp tasks` and `rasp workspaces`, so a slower pipeline goes unseen: `rasp plan` was quadratic in the packages.
- The test `cargo_ends_with_rasp_and_leaves_no_lockfile` (tests/file_changed_while_running.rs) waits 300 s and fails when the tests run under `nohup`, because rasp then ignores SIGHUP as it was told to.

## Checks

On the files of the last commit, Linux x86_64:

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `cargo check --no-default-features`: clean.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`: clean, with stand-ins for the C compiler and the archiver, as nothing is linked.
- `cargo test --workspace --no-fail-fast` with the official tools at the versions of parity-tools for ruff, oxlint, knip, vulture, prettier, ripgrep, fd and typos: 721 of 722 results ok. The other, `atomic_writes`, failed because the program that started the run ignored SIGXFSZ; started without it, it passes.
- 30 of the 31 new tests fail with the rasp of the base. The other guards what was right before (an ignored file below a glob stays out).
- The three new test files 30 times each, 10 processes on 4 cores: 90 of 90 ok.
- As a user who is not root: honest_files, unchecked_files, left_files_fail, scoped_files, hostile_trees, ci_unchecked, ci_import, ci_linters, mcp_unread, cache_clean_together, fmt_unchecked, java_closed_files, pipelines, workspaces and the new files pass. Two tests fail there because of the machine: `works_outside_git_and_without_a_pipeline` (that user cannot read the certificate of the proxy, so shellcheck is not downloaded) and `a_replaced_binary_gets_its_own_daemon_and_the_old_one_ends` (it could not copy or link the binary, which belongs to root).
- `scripts/bench.py count --limit 3` against main: at most +1.2% (lint warm), exit 0. Counted in the same way: `rasp plan` and `rasp run` with 30 packages -12% to -15%, with one task -1.4% to +0.9%, with built-in steps +1.7% to +1.9%, `rasp workspaces` +1.1%. Both programs were built with 16 units for rasp-cli in place of 1.

## Could not be tried

- macOS and Windows: only the check of the types for Windows. The tests of outputs with mode bits and links run on Unix only.
- turbo and nx were not run; what is said about them is from what they document. The random test compares with `--no-cache` and pnpm.
- Tools of other versions: shown with a changed file on the PATH, not with real upgrades.
- A key that lacks the operating system: a cache carried from one system to another gave no wrong hit that a command could show here.

FIX READY b55c6c41ff0a88874f9145a17838072d980f8b15
