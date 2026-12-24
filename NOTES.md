# Local CI: decisions

Goal: run a project's CI on the developer's machine, so hosted CI has less to do.

## Import (`rasp ci import`)

- One task per job, one per matrix combination that runs something different (up to 8). Steps are subshells of one script, so `cd` and `export` in one step do not leak into the next, as on a hosted runner.
- `source` marks a task as owned by the import. A second import rewrites or removes only those. Tasks a person wrote are never touched, and an imported task that a hand-written one still uses is kept.
- A name that is taken, or that is a built-in step such as `lint`, gets the prefix `ci-`.
- Everything that could lose work or reach outside the project is left out and listed: git commands that write, broad `rm`, `sudo`, system packages, toolchain changes, publishing, deploys, scripts piped from the network. A flat script loses only its install lines; any other script is left out whole.
- Dependency installs at the start of a job become shared `setup` tasks. Two jobs that both run `npm ci` in one folder would otherwise delete each other's `node_modules`.
- `needs.*.outputs.*` in a condition counts as true: such gates exist to skip work that is not needed, and locally the cache does that.
- Conditions on `github.event_name` hold when they hold for a push or for a pull request. A branch name is unknown, so a job for one branch only is left out and listed.
- Scripts that call git are not cached: their result depends on more than the files.
- Uploaded files become `outputs` only when git ignores them and their folder has a well-known build name. A cache hit writes outputs back, and a folder such as `data/` may hold work of a person.
- Not read: `variables` and `allow_failure` inside GitLab `rules`, the order of GitLab stages without artifacts, a matrix on a job that calls another workflow (listed as left out).

## Running (`rasp ci`)

- There is one cache, the one of `rasp run`. An earlier version also remembered a pass of the whole pipeline by git tree. It was removed: ignored files, line-ending settings and file modes could make two different trees look the same, and cached tasks are already near instant.
- With `--affected`, a task that passed for the whole project is not run again for a part of it.
- A failure drops the cached pass of that task for the same files, also with `--no-cache`.
- A task ends when its command ends. A process it left in the background no longer holds the run; the output says that it is there.
- A closed stdout (`rasp ci | head -1`) does not stop the run or change its exit code.
- Git variables a hook sets are removed for the tasks when git finds the same repository without them, so `cd sub && git ...` works in a hook as it does in a shell.
- A pipeline that starts itself is stopped through the `RASP_RUNNING` variable.

## Hooks (`rasp hooks install --local-ci`)

- The hooks are ordinary `[hooks]` tables in `rasp.toml`, so a person can read and change them. Uninstall removes only commands whose name and text are the ones the install wrote.
- pre-push compares with the commit the remote has. When that commit is unknown here, or the push brings a new root, the whole pipeline runs.
- Pushed commits that are not checked out are named and not checked: rasp runs on the work tree and never checks out anything.
