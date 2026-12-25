# Notes

Decisions that somebody may want to change.

## Benchmark findings

Decisions made while fixing what the macOS benchmark of 19 public repositories found.

### C files with many `#if` branches

- Only `lib/common/xxhash.h` made `rasp fmt --check` slow on zstd. clang-format reads a file once for every combination of its branches, and this header has 3,360 of them. The formatter in `rasp-cfamily` did the same.
- Many of those runs show the same code as an earlier one. rasp leaves them out, but only when all runs together would read more than 2,000,000 tokens. Leaving them out is not always neutral: in 65 of 25,600 random files made for this, a line that goes on in another branch moved by a column. Below the limit every run is done, so those files come out as before.
- The test guards the speed with a file of 16 million combinations and a limit of 60 seconds. Such a file never finished before.

### Shell

- shfmt already reads a script without a `#!` line as bash, and says nothing about it. rasp does the same and prints no note, because nothing had to be tried again.
- The two scripts of mattermost-mobile that fail start with `#!/bin/sh` and use `[[ ]]`. They still fail, as with shfmt. When the same script parses with a first line for bash, the message says to change that line.

### GraphQL

- `movie_insert.gql` of flutterfire holds only comments. Prettier 3.10.3 rejects it too. rasp leaves it as it is, counts it as skipped with a warning and ends with 0. A strict run ends with 2, because the layout of the comments was not checked. In a project that uses Biome it is formatted, because Biome formats such files.

### Startup

- `grep`, `files` and `loc` have their own copy of the parallel folder walk of the `ignore` crate 0.4.35, in `crates/rasp-grep/src/ignore`. The walk of the crate starts all threads at once and lets idle ones sleep for 1 ms at a time, which costs more than reading a small project. The copy starts a thread only when work waits for one. `fmt`, `lint` and the other commands still use the crate.
- `rasp loc` still reads `rasp.toml`, because `[loc]` lives there.
- The log lines of `rasp grep --debug` name the walker `rasp_grep::ignore::walk` now, not `ignore::walk`.
- The test in `tests/startup.rs` that counts memory pages, on Linux only, holds that the fast commands load no formatter and no linter. It does not notice small costs. Those have their own tests: the arguments in `src/cli/alone.rs`, the file types in `hiargs.rs` and the threads in `walk.rs`.
- Most of what is left before `main` in a glibc build is the dynamic loader, which applies 204,000 relocations. The released Linux builds are linked statically without them, so this is not changed here.
- On macOS every program loads the system libraries it is linked to before it does anything. A release build of rasp no longer links CoreServices, Foundation, IOKit, libobjc and libiconv. A debug build still links IOKit, because the optimizer has not removed the code for the CPU frequency, so the test does not name IOKit. CoreServices was there for `rasp lint --watch` only, which now looks at the times and sizes of the Python and TOML files every 0.2 to 2 seconds.
- On Windows, `rasp lint` runs itself as a child to write paths with `/`, and waited for the end of the child before it printed anything. `rasp lint --watch` never ends, so it never printed anything there. The new tests found it. The output is now passed on line by line.
- Security and CoreFoundation are still linked. They check TLS certificates against the keychain. Replacing that changes which certificates rasp trusts, and that needs a test on a Mac.
- The start time on macOS has not been measured again. The numbers in the commits come from Linux.

## Local CI: decisions

Goal: run a project's CI on the developer's machine, so hosted CI has less to do.

### Import (`rasp ci import`)

- One task per job, one per matrix combination that runs something different (up to 8). Steps are subshells of one script, so `cd` and `export` in one step do not leak into the next, as on a hosted runner.
- `source` marks a task as owned by the import. A second import rewrites or removes only those. Tasks a person wrote are never touched, and an imported task that a hand-written one still uses is kept.
- A name that is taken, or that is a built-in step such as `lint`, gets the prefix `ci-`.
- Everything that could lose work or reach outside the project is left out and listed: git commands that write, broad `rm`, `sudo`, system packages, toolchain changes, publishing, deploys, scripts piped from the network. A flat script loses only its install lines; any other script is left out whole.
- Only commands rasp knows to be local, and can follow to the end, are imported. A list of dangerous commands was tried first; reviews kept finding ways around it (scripts named through variables, loops, make pattern rules, wrappers). An unknown command is left out with its name, and `allow` under `[ci]` accepts it. `allow` never accepts a known risk.
- A variable stands for every value the script may have given it. When a command depends on one that is not known, it is left out.
- `rm` of a folder git ignores is refused unless its name says that a build makes it: `data/` may hold work of a person.
- When a job loses steps and only `cd`, `echo` and the like are left, it is not imported. An empty task that passes would look like a check.
- What stays unseen: what a known program does, and Python, Node, Perl and other scripts. They are searched for calls that publish or push, and for writing the files they are given or a file git tracks by name (`fs.writeFileSync("package.json")`). A script that finds its files by itself is not judged.
- Because of what stays unseen, `rasp ci` and `rasp run` copy uncommitted and new files (up to 64 MB and 2000 new files) before the first imported task runs, and compare afterwards. A file that changed is named, with the path of its earlier text in `rasp-ci-work` inside the git folder, where neither the tasks nor a test runner find it, and has the ending `.kept`; the copies of the last ten runs stay. Small files are copied first, and a file that does not fit is named before the run. Of the files git ignores only settings are copied (`.env*` and names with `.local`, not in a folder git ignores as a whole): build output changes in every run. A run that takes everything from the cache copies nothing. The run does not fail for it: hosted CI would not, and a person may have edited the file meanwhile.
- When a step that builds is left out (going by its words, or because a later step runs a program git ignores), the job stays outside the pipeline and is never cached. It would test what an older build left behind. An unknown command counts as a build, unless it is left out for a secret or a condition: then it counts when a later step runs a program git ignores; a lint, a test, an install, an upload or a publish does not. A job that only prints versions afterwards is not imported.
- For an action, its name and the commands given to it decide (`build` in the name, `command: npm run build`). Any other unknown action counts only when a later step runs a program git ignores and nothing in the job has built since.
- The same holds between jobs: one that downloads what a job outside the pipeline makes, or that only says that others passed while one of them is outside, stays outside too. A download counts for every job it waits for, also through others, and for every matrix run of them; the names of the artifacts are not compared. For GitLab, `dependencies` and `artifacts: false` are read.
- `rasp ci` keeps no copy of a file inside a nested repository that is no submodule, of a file whose name is not UTF-8, or of an edit that keeps both size and time. A staged version that differs from the file on disk is not kept either. The target of a changed link is named, not kept. The same goes for the commit of a submodule that moved or is gone. A run stopped with Ctrl-C keeps its copies without naming them.
- Dependency installs at the start of a job become shared `setup` tasks. Two jobs that both run `npm ci` in one folder would otherwise delete each other's `node_modules`.
- Jobs that install different versions of the same thing into one environment (a matrix over a version, `uv sync` with and without extras) install inside their own task and run one at a time. Shared setup would leave both with whatever ran last.
- Commands whose answer depends on git history or on a database of advisories (commitlint, gitleaks, `--affected`, `--since`, govulncheck and the like) are never cached.
- `mkdir x` becomes `mkdir -p x`: a hosted runner starts from an empty checkout, a person's folder has the last build in it.
- `git submodule update` is left out. It would move a submodule in which a person may be working.
- `deno task` and `hatch run <script>` are not followed, so they are left out unless `allow` names them.
- Conditions: a branch is not known, so `github.ref == 'refs/heads/main'` is left out and `github.ref != ...` holds. The head repository is this one.
- A step that is allowed to fail, and whose result a later step turns into a failure (`if: steps.lint.outcome == 'failure'` with `exit 1`), fails the job by itself here. When it is not clear which step that later step judges, or it looks at outputs, the job stays outside the pipeline. A summary that only prints an outcome judges nothing.
- The result of the import is validated like any `rasp.toml` before it is written.
- `just` and Task dependencies with arguments are not split into tasks, because the name alone would lose the arguments. The whole target runs as one task.
- `needs.*.outputs.*` in a condition counts as true: such gates exist to skip work that is not needed, and locally the cache does that.
- Conditions on `github.event_name` hold when they hold for a push or for a pull request. A branch name is unknown, so a job for one branch only is left out and listed.
- Scripts that call git are not cached: their result depends on more than the files.
- Uploaded files become `outputs` only when git ignores them and their folder has a well-known build name. A cache hit writes outputs back, and a folder such as `data/` may hold work of a person.
- Risk is judged on parsed commands, not on text: heredocs, quotes, subshells, `case` and functions are read as a shell reads them, `cd` ends with its subshell, and `make`, `just`, `task`, npm scripts and shell scripts are followed with their variables filled in. What cannot be resolved at the start of a make recipe is refused.
- A script of `package.json` that only calls others is split into tasks. A later part waits for the earlier ones, except for those that only read, such as lint. With a `pre` or `post` hook it is not split.
- `$GITHUB_OUTPUT` and `$GITHUB_ENV` are set only when the text of a step names them, not when a script it calls does.
- Not read: `variables` and `allow_failure` inside GitLab `rules`, the order of GitLab stages without artifacts, a matrix on a job that calls another workflow (listed as left out).

### Running (`rasp ci`)

- There is one cache, the one of `rasp run`. An earlier version also remembered a pass of the whole pipeline by git tree. It was removed: ignored files, line-ending settings and file modes could make two different trees look the same, and cached tasks are already near instant.
- A pass is kept only when the inputs still hash the same after the run. An edit during a run would otherwise be recorded as checked. Tasks that depend on such a task are not cached in that run either.
- Files that git tracks are inputs even when an ignore file names them, and so is the right to execute a file.
- With `--affected`, a task that passed for the whole project is not run again for a part of it.
- A failure drops the cached pass of that task for the same files, also with `--no-cache`.
- A task ends when its command ends. A process it left in the background no longer holds the run; the output says that it is there.
- An imported job (a task with `source`) runs in its own session, and what it leaves in the background is stopped when it ends, as the hosted runner does. Without this a server left by one run answers the tests of the next, and broken code passes. Tasks a person wrote keep their background processes. The own session also means no terminal: a prompt for a password fails instead of waiting. On Unix rasp starts itself once more to enter the session, since `pre_exec` needs unsafe code. A daemon that makes its own session is not stopped.
- A job waits through a job that is left out or outside the pipeline: when `smoke` needs `integration` and that needs `build`, `smoke` runs after `build`.
- An imported pipeline with more than one job runs them one at a time. Jobs were written for separate machines: two Cargo jobs swap each other's binary under a test, two servers want one port, two `uv` legs one `.venv`. An earlier version guessed from the commands which jobs clash and guessed wrong in each review.
- CMake and Meson keep options, generator and compiler in the build folder. When jobs set up one folder in different ways, with other options, another preset or another environment, each first removes what the tool keeps there. That happens only in a folder whose name is plain and inside the project, and never to files git tracks. In every other case, and for make, the second job is left out and listed. Make jobs are compared only when the Makefile looks like it compiles or calls make again, by the variables they give and the environment it reads. Builds are followed into shell scripts, package scripts and recipes; what a Python or Node script builds stays unseen.
- What an imported job left running is found by its session, not its process group: `timeout` and `set -m` make groups of their own. All are paused before they are told to end, so a shell does not run its next line when its child is stopped first.
- `uv sync` and `uv run` with `--upgrade`, a `--resolution` other than the usual one, or their settings are left out, since they write `uv.lock` anew.
- The programs of a step that is left out are named when it runs more than the command that is the reason.
- Copies that merge into a folder with tracked files and archives unpacked over them are left out.
- One `rasp ci` at a time per project, through a file lock in `.rasp/cache`. Tasks of two runs would write the same build folder, and one could pass with the files of the other. A run inside a run does not wait. `rasp run` takes no lock, since it also starts servers that do not end.
- A closed stdout (`rasp ci | head -1`) does not stop the run or change its exit code.
- Git variables a hook sets are removed for the tasks when git finds the same repository without them, so `cd sub && git ...` works in a hook as it does in a shell.
- A pipeline that keeps starting itself is stopped after five rounds, through the `RASP_RUNNING` variable. One that ends by itself still works.
- A task that leaves a process in the background is not cached: its outputs may not be complete. Seen only when that process still holds the output of the task; one that sends its output elsewhere is not noticed.
- `--affected` looks up the pass of the whole project, but stores its own. A failure drops both.
- Each PowerShell step runs in its own child process, as on a hosted runner.
- With Makefile, justfile, Taskfile or package.json targets and no `ci` target, a test waits for `build`: tests often read what the build writes, and git ignores that folder, so an old one would pass broken code.
- A `configure` that Autoconf generated is taken without following it. `make` without a Makefile is taken when a configure script or its templates are there, and left out together with a configure script that is refused.

### Hooks (`rasp hooks install --local-ci`)

- The hooks are ordinary `[hooks]` tables in `rasp.toml`, so a person can read and change them. Uninstall removes only commands that are exactly what the install wrote; one with a setting or a comment of the user stays and is named.
- pre-push compares with the commit the remote has. When that commit is unknown here, is no ancestor of the pushed one (a force push), or the push brings a new root, the whole pipeline runs. A new branch is compared only with the tip of a branch of the same remote: commits below a tip were pushed, but nobody checked them.
- Whatever the package graph cannot answer runs the whole pipeline, although `--affected` alone would not: a file outside every package or outside the workspace, a changed manifest (a new name or a deleted package cuts the edges that would lead to its users), a submodule, a Go workspace and Nx (their edges come from imports), and a project without packages. Markdown is the exception.
- Known limit: a package that reads the files of another one without declaring it is not run for a change there.
- Two packages with one name, say a crate and an npm package, are kept apart: the second one goes by its path. Before, one of them was dropped from every workspace task.
- An empty list of refs can mean that git has nothing to push, or that a script around the hook read the list first; the two look the same. So nothing runs only when the checked out commit is on a remote already; otherwise it is compared with the upstream branch and checked. A push that has nothing to push then checks unpushed work once, which costs time and never lets a bad commit through. When a tag points at the checked out commit, the release pipeline runs as well, since the push may be of that tag. When such a script swallows the list, a pushed branch or tag of another commit goes unmentioned.
- An entry whose project is gone (no `rasp.toml` in its folder, on disk or in the git index) makes the push fail and says where to install again; the install of a project that has no hooks yet takes it out and names it. An install or uninstall in another project keeps it, since the project may only have moved, and nothing would check it then. A project outside a sparse checkout is still there, so its hook is only skipped.
- git has one hooks folder for each repository, so the hooks of a project in a subfolder go into the `rasp.toml` at the top, with `root` set to the subfolder, and run with its settings. A hooks folder outside the repository is refused without `--force`, because other projects may use it.
- A command counts as cover only when it runs the whole check: `rasp ci --job unit`, `rasp lint docs` or a command with `glob`, `skip` or another `root` does not.
- Known limit: a script around the hook that reads only a part of the list of refs hides those it read.
- Pushed commits that are not checked out are named and not checked: rasp runs on the work tree and never checks out anything.

### Coding agents (`rasp init --agents`)

- The section is found by its two comments. Undo compares the words between them, so a formatter may rewrap it, and an edited section is kept and named.
- The bytes around the section stay as they are, with line endings, BOM and a missing final newline.
- The `ci` tool of the MCP server starts `rasp ci` as a child process, in a process group of its own, so a cancelled call stops every task it started. It takes no lock: a run can take minutes, and the agent must be able to format meanwhile. A pass over files that changed during the run is not cached.

### Trusting a local result (`rasp ci --record`, `rasp ci verify`)

- Off by default on both sides. Recording needs `--record` or `record = true` under `[ci]`, and hosted CI skips nothing unless the workflow sets `trust-local`.
- The trust trade-off: GitHub knows who wrote the status, not what ran. Whoever may write to the repository can write a passing status without running anything. So it is for repositories where those people are trusted already, it speaks for one machine only, and it should not be the only gate before a release. `trusted-users` narrows it.
- It is a commit status and not a check run: only a GitHub App can write check runs, and a status needs one permission (commit statuses, write).
- The status holds the git tree, a hash of `rasp.toml`, the rasp version and the system. All of them must match, so a merge commit that brings in other files is checked as usual. The tree already covers every file, the hash covers a config given with `--config`.
- Only a whole pass of the `ci` pipeline on a clean commit is recorded. `--job` and `--affected` never record. A later failure of the same files turns every earlier success into a failure, on this commit and on others with the same tree (before and after a merge), with or without `--record`: `.rasp/cache/ci-recorded` holds a folder for each tree with one mark for each commit. The mark stays until GitHub confirms, so a failure without a token is made good by the next one with it, and `rasp cache clean` keeps the marks. With recording on and a token, a failure asks GitHub about its own commit even without a mark. Known limit: when `.rasp` was deleted, nothing knows of other commits with the same tree, and without recording on not even of this one. The process that posts after a push reads the same mark and posts nothing once a later run failed.
- With `record = true` and a token the pre-push hook runs the whole pipeline instead of the changed part. The commit is not on GitHub before the push is over, so a separate process posts it afterwards and gives up after two minutes; `.rasp/cache/ci-record.log` says how that went.
- While verifying, a failure recorded for the same files and pipeline on any of the commits it looks at outweighs a pass on another one.
- Known limit: a client that goes away without cancelling leaves the `ci` tool running to its end.
- A Windows program hands its own output to every program it starts. So rasp gives itself a copy that is not handed on before it starts the process that posts after a push; else `git push` would wait for that process.
- Whatever goes wrong while verifying (no token, an API error, an unknown author, a bot) means that hosted CI runs the work.
- A run that records is strict, because hosted CI is strict by default. Otherwise a file that rasp could not check would pass on a machine and then never reach the check that fails for it. `RASP_STRICT` has the last word, as in the action.
