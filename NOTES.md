# Local CI: decisions

What the lane is for: run a project's CI on the developer's machine, so hosted CI has less to do.

## Import (`rasp ci import`)

- One task per job, one per matrix combination that runs something different (up to 8). Steps are subshells of one script, so `cd` and `export` in one step do not leak into the next, as on a hosted runner.
- `source` marks a task as owned by the import. A second import rewrites or removes only those. Tasks a person wrote are never touched, and an imported task that a hand-written one still uses is kept.
- A name that is taken, or that is a built-in step such as `lint`, gets the prefix `ci-`.
- Everything that could lose work or reach outside the project is left out and listed: git commands that write, broad `rm`, `sudo`, system packages, toolchain changes, publishing, deploys, scripts piped from the network. A flat script loses only its install lines; any other script is left out whole.
- Dependency installs at the start of a job become shared `setup` tasks. Two jobs that both run `npm ci` in one folder would otherwise delete each other's `node_modules`.
- `needs.*.outputs.*` in a condition counts as true: such gates exist to skip work that is not needed, and locally the cache does that.
- Conditions on `github.event_name` hold when they hold for a push or for a pull request. A branch name is unknown, so a job for `main` only is left out and listed.
- Scripts that call git are not cached: their result depends on more than the files.

## Running (`rasp ci`)

- The files are identified by the git tree of the whole work tree, computed with a copy of the index and a scratch object folder, so nothing in the repository changes.
- A pass is remembered per tree, pipeline, rasp version, affected base and `pass_env` values, for 24 hours. The tree is computed again after the run; when it differs, the pass is not remembered.
- Git variables a hook sets are removed for the tasks when git finds the same repository without them, so `cd sub && git ...` works in a hook as it does in a shell.
- A pipeline that starts itself is stopped through the `RASP_RUNNING` variable.
