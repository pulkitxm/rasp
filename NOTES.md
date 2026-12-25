# Choices made while CI was fixed

- `tests/honest_languages.rs` failed because the job has Dart only in `RASP_PARITY_DART`, not on `PATH`. Since #928 a run that lacks a needed program fails and names it, and that is right, so the test was changed and not rasp. It passes the Dart of the job on as `RASP_DART`, and in CI it asks for every program.
- `tests/sql_crash.rs` runs rasp without `GITHUB_ACTIONS`, as the other tests do. In CI rasp also prints an annotation that names an example of the files left out, and the tests looked for those names in the whole output.
- `few_open_files_leave_no_sql_unchecked` failed when the test itself had been started with some files open. `rasp fmt` then reached the limit of open files for a moment and gave up on the files that it was reading or saving. A reader now waits up to a second for one to be free, and a writer tries again at the end, as it does on a full disk. The test also runs with five files held open.
- `rasp fmt` does not enter folders that `.prettierignore` or `--ignore-path` lists. Those files do not cover Python, so the search for Python files and ruff still look into them, as before.
- A repeated `rasp fmt` takes its file list from memory. It walks the project again when a folder that was passed by is no longer listed.

# Choices made while main was merged into land-52

- The merge was made against the head of #929, whose tree is the tree of main, because main holds squashed commits and git finds the right common base only in the history of #929. The merge commit names main as its parent.
- Every file or project that a linter could not check is a failure and ends with exit code 2, as on this branch. Tests of main that asked for 1 now ask for 2. A warning about a part of a setup that is not used stays a warning and does not change the exit code.
- A file that waits for something that is not there by design is counted as skipped, and alone it ends with exit code 0: a Protobuf import that only the build adds, CUDA and ROCm sources without their toolkit, and an `.h++` or `.cuh` file that no source includes.
- A Protobuf import that could be one of several files, a file that needs two copies of one name, and a part that does not compile in the source that includes it either are failures.
- A Dart file that is not UTF-8 is a failure when the Dart SDK runs, since Dart reports nothing for it. Without an SDK it is counted as skipped, like every other text that is not UTF-8.
- clippy keeps the reasons of this branch, such as `src/b.rs:2:5 has an error that stops it: mismatched types`, and names the package as main does. When the error is shown in the same run, the files behind it are counted as skipped and the finding decides the exit code. When the rule of that error is turned off, the package is a failure.
- The same reason of cargo is named once for a workspace and its members, and again for another workspace.
- Tests with a fake cargo pass `cargo metadata` on to the real one, because rasp now reads the targets of a package from it.
- `rasp lint /dev/stdin` and other named streams are read, as on main. A named pipe or a device in a project is refused, as on this branch.
- ShellCheck runs as on this branch. A script that makes it crash is named, and a script that needs too much is remembered, as on main.
- `rasp lint --fix` on stdin refuses a report file, as on main, because the fixed input and the report cannot both be complete. The test of this branch that wrote one now asks for the report without `--fix`.
- The known lost findings that main added to `eval/wide.toml` have no `count`. The gate takes such an entry as one without a limit, and `eval/test_gate.py` checks a count only where there is one, because the numbers were not measured here.
- A script counts as sourcing another one only when the `.` stands where a command can stand, so `tar -c . heavy.sh` no longer says that it sources `heavy.sh`.
- `src/tools/shell_sources.rs` keeps the library of land-52 in place of main's `Sources`. Main's unit tests of the path lookup were ported onto it. Those of `heard`, `not_followed` and the question asked to ShellCheck went away with the functions they tested, and `a_source_path_among_the_options_is_read` covers the options of ShellCheck.

# Choices made while the speed job was fixed

- The numbers were taken with the build of the speed job in `ci.yml`: no link-time optimization, one codegen unit for `rasp-cli`, and aligned literals. That is the build the limit of 3% is applied to.
- The folders that ruff linted are resolved only when a line about left out folders or an excluded target asks for them. Most runs never ask.
- `rasp fmt` no longer parses a kept output line as a summary when it cannot be one, because a summary starts with a number. Main did that work too, so the warm Python format is now below main.

# Choices made while the last failures of land-52 were fixed

- A run that waits for the lock of a tool install takes over the failure of the run before it only when that failure was written during the wait. The lock can be busy for a moment for another reason, such as a child process that has just been started, and an old failure in the file then stopped a new install.
- `rasp cache clean` waits on Windows for a folder that another clean is removing at that moment, up to the second that a removal already waits. Until then Windows refuses to show such a folder.
- clippy names a package by a path that can be spelled in another way than in `cargo metadata`, on Windows with and without `\\?\`. Both are resolved before they are compared, because an error in one crate otherwise hid the build script that failed in another.
- When the build script of a package fails beside an error in a crate outside the workspace, the package is named with its build script, as on main, and not with the error it does not depend on.
- `rasp cache clean` empties the whole folder of `RASP_CACHE_DIR`, also of files that rasp did not write. Main does the same, so it is left for a change of its own.
- `a_page_that_a_script_leaves_late_does_not_pass_with_the_result_of_the_next_one` asked that every page fails, also one that leaves after Lighthouse has measured it. On a fast machine that page passes with its own result, which is right. The test now asks that a page either fails or holds its own findings.

# Choices made while main was merged into land-53

- The ports of main (`crates/rasp-ci`, `crates/rasp-rustfmt` and `crates/rasp-swift`) stay as released. What this branch adds was put on top of them, so `src/tools/rust_format.rs` is gone and its cases live in `src/tools/rustfmt.rs`.
- A Rust file that the `ignore` of a rustfmt config names is counted as skipped by design, as this branch does for every file that a setting leaves out.
- The time that the scripts of one workflow or Dockerfile share counts processor time, like every other limit on this branch, and wall time only for a run that was stopped. On a busy machine a file no longer runs out of time for work it did not do. The test of main spent that time with `sleep`, which now counts as nothing, so its slow scripts use one second of processor time each.
- A removal in the cache waits as long as on main, up to 5 seconds, also in the places where this branch added a wait.
- The line alignment that this branch added to range formatting wrote the line endings of the formatter into a file that mixes `\r\n` and `\n`. It now keeps the ending of each line, as main does.
- `a_file_edited_while_its_batch_runs_keeps_the_edit` used a fake Dart SDK on main and a fake rustfmt on this branch. Both languages are formatted inside rasp now, so the test uses a fake shfmt, which still runs as a batch.
- `.github/actions/parity-tools/action.yml` takes the Linux and macOS installs of swift-format and the line that puts Go on the path from main, and the Java of the runner from this branch.
- `/benchmarks/` was heavier than on main: 380 KB of HTML (47 KB with gzip) and 6,070 tags against 259 KB (38 KB) and 3,725. Scripts, fonts and images were the same, and the stylesheet about the same. All of it came from the tables of the wide benchmark, which now have a page of their own at `/benchmarks/wide/`, linked from the lead. `/benchmarks/` is now 252 KB (38 KB) with 3,726 tags, no heavier than main. The dots of the charts look the same.
- `rustfmt_parity` takes its files from the crates in `Cargo.lock`, so the crates of this branch brought in five files that the test of main had not seen. rasp does what `PARITY.md` describes in all five: it refuses two files where nightly rustfmt drops a `use` line with another `cfg` or moves a comment to another constant, keeps the imports of two macro calls, and gives the text of the first run where the next run of rustfmt rewrites the comments again. The test now knows these cases, each with a test of its own, and every limit is as on main.
- A Dockerfile with a suffix is recognized by the text in the editor again, as on this branch, and not only by the text on disk. Otherwise the language server never linted one that was empty when it was opened.
- Tests that replaced rustfmt, swift-format or hadolint with a fake one were changed, because rasp no longer starts them. `fmt_second_run` reads the kept results and the formatted text for Rust and uses a fake shfmt for the other config, `honest_formatters` covers the four formatters that still run outside rasp, and the language server test uses the built-in rules.
- A Rust file that is not UTF-8 ends `rasp fmt --check` with exit code 2, as every unchecked file does on this branch. The test of main asked for 0 or 1. Without `--check` it is still skipped with exit code 0.
- The cache key no longer reads `Cargo.toml` by value. Rust files are formatted inside rasp, and their key holds the settings themselves.

# Notes on files with more than one hard link

The docs say how each kind of file is written: `site/src/pages/docs/overview.astro`, section "How rasp writes a file". This page holds the choices behind it.

## Choices

- A file with one link still gets a new file that is swapped in. A file with more than one link is opened once and written in place, because only that keeps the inode, and with it every name, the owner, the mode, the extended attributes and the ACLs.
- Before the first byte is written, the old text is saved and synced in a private copy. If the write fails, the old text is put back. If that fails too, or another program wrote at the same moment, the copy stays and rasp names it. rasp never deletes such a copy by itself, also not in a later run.
- When a run writes a file through several of its names, all of these names must ask for the same text. If they do not, the file is left alone and named, and its findings stay. A name that the run excludes has no say.
- When nested `rasp.toml` files make rasp run ruff more than once, the runs do not know each other. rasp first runs them for the shared files without writing, compares what they would write, and then writes only what all names agree on.
- That first look prints the warnings of ruff, and the real run does not repeat them. It is skipped when no run can write, for example for a plain `rasp lint`.
- `rasp deadcode --fix` does not fix a crate or package it could not read in full. The files of such a crate still count as names, so a manifest it shares with another project is left alone.
- The linters of other languages (SwiftLint rules, RuboCop, ktlint, mago, dart, sqruff) do not tell rasp whether a name has nothing to fix or was not looked at. There, a fix that any name asks for is written. Fixes of different lines are joined. When two names want to change the same lines, the first fix is written and the other one is named.
- The built-in Swift linter returns the fixed text and rasp writes it like the fixes of every other linter, so a linked Swift file is written in place and needs no copy of its own.
- A Rust file whose names belong to two Cargo workspaces is not fixed by Clippy, because a fix that is right in one workspace can break the other. The findings are still reported.
- Cache outputs of `rasp run` get a file of their own. Writing them in place would change the files that the other names belong to.
- Setuid, setgid and file capabilities are lost by any write on Linux, so they are put back afterwards. This is tried on the private copy first, and if it does not work there, the file is not touched.

## Known limits

- When the git folder cannot hold the copy of the old text and `.gitignore` leaves out `*.old` or `.*`, `rasp lint` does not see a copy that a killed run left beside the file.
- Two engines that each fix another name of the same file (`a.py` and `a.js`) do not see each other. The second one finds the file changed and leaves it alone or merges its fix by lines.
- On Linux and macOS another program can write in the short time between the last check and the write. rasp reads the file again afterwards and keeps the old text when it is not what was written. On Windows the file is closed to other writers.
- A reader can see a half-written text while a linked file is written. With one link this cannot happen.
- Formatted texts of linked files are held in memory until all files are read.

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

- `movie_insert.gql` of flutterfire holds only comments. Prettier 3.10.3 rejects it too. rasp leaves it as it is, counts it as skipped with a warning and ends with 0. `rasp fmt --check` and a strict run end with 2, because the layout of the comments was not checked, as for every other file that is left unchecked. In a project that uses Biome it is formatted, because Biome formats such files.

### Startup

- `grep`, `files` and `loc` have their own copy of the parallel folder walk of the `ignore` crate 0.4.35, in `crates/rasp-grep/src/ignore`. The walk of the crate starts all threads at once and lets idle ones sleep for 1 ms at a time, which costs more than reading a small project. The copy starts a thread only when work waits for one. `fmt`, `lint` and the other commands still use the crate.
- `rasp loc` still reads `rasp.toml`, because `[loc]` lives there.
- The log lines of `rasp grep --debug` name the walker `rasp_grep::ignore::walk` now, not `ignore::walk`.
- The test in `tests/startup.rs` that counts memory pages, on Linux only, holds that the fast commands load no formatter and no linter. It does not notice small costs. Those have their own tests: the arguments in `src/cli/alone.rs`, the file types in `hiargs.rs` and the threads in `walk.rs`.
- Most of what is left before `main` in a glibc build is the dynamic loader, which applies 204,000 relocations. The released Linux builds are linked statically without them, so this is not changed here.
- On macOS every program loads the system libraries it is linked to before it does anything. A release build of rasp no longer links Foundation, IOKit, libobjc and libiconv. A debug build still links IOKit, because the optimizer has not removed the code for the CPU frequency, so the test does not name IOKit. `rasp lint --watch` does without CoreServices, as it looks at the times and sizes of the Python and TOML files every 0.2 to 2 seconds, but `rasp watch` and the daemon follow the folders with it, so rasp still links it.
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

# Choices made while the trains were combined in land-54

- Every train was merged against main at #953, which is in all of them, and not against the bases that git finds in the history of land-53. In that history #817 is taken out and brought back, and git would have lost parts of the formatter in silence.
- The formatter of #817 is the version of train-32, with the parts of #948 to #952 on top. The four tests that land-53 had set aside for it are back.
- Every file or project that a linter could not check stays a failure with exit code 2, as on land-53. When the error that stops a crate is shown as a finding in the same run, the files behind it are counted as skipped and the finding decides the exit code. Five tests of #937 asked for a failure in that case and now ask for this.
- An error of clippy in a file that is not part of the run, such as one that git ignores or that the build writes, is a failure of its package, as in #937. land-53 only printed a note, and the run ended with exit code 0.
- A package that waits for another one is named itself in the report, with the place of the error that stops it, in the words of land-53.
- A Rust file beside a `Cargo.toml` that has no package is outside every package, and is counted as skipped with that reason.
- `rasp lint` ignores `fail-fast` and the options that only show things in the `.rubocop` of a project, as on land-53, because they leave files unchecked. The tests of train-30 for a RuboCop that stops early now stop it from a required file.
- `eval/gate.py` counts a command that runs out of time as a lost result and goes on, and a command that is killed for its memory ends the gate, because its numbers would mean nothing.
- `git check-ignore` refuses `--literal-pathspecs`, which `git::succeeds` passes since land-53. The parts of `rasp ci import` that ask which files are ignored now ask through `git::ignores`. Without that, a step that overwrites an ignored settings file was no longer seen as a risk.
- The built-in RuboCop cops of main check and format Ruby. What train-30 does for a RuboCop that is installed, such as going on without a plugin that is missing and naming it, moved with the calls of RuboCop to `src/tools/rubocop.rs`. It counts only for the files that the built-in cops leave to an installed RuboCop.
- When an installed RuboCop could check part of the files, its result stands and rasp names the rest. When it could check none, the built-in cops take over where they can follow the configuration, as on main. With `RASP_RUBOCOP` rasp never takes the built-in cops instead.
- A Ruby file that the configuration leaves out is counted as left out by RuboCop, also when the built-in cops read that configuration. Main did not count it.
- The built-in cops do not apply the correction of `Lint/LiteralInInterpolation` either, because it turns `"#{[__FILE__]}"` into other text. train-30 left it out for an installed RuboCop.
- Main compares the program before and after `rasp fmt` ran an installed RuboCop. That comparison now overlooks the indentation inside a regular expression with the flag `x` and the spaces that `squish` folds, because train-30 lets RuboCop lay those out and Ruby does not read them.
- An option such as `-A` in `.rubocop`, together with `RASP_RUBOCOP`, ends with exit code 2 and changes no file, by the rule of main. The test of train-30 that asked for 0 now sets `allow_unfollowed_settings` for that.
- `rasp ci --record` with `RASP_STRICT=false` still does not record a run in which `rasp fmt --check` met a file it could not read, because that is exit code 2 on land-53 in every mode. The test of train-31 now uses `rasp check`.
- The tests of a plugin that is missing use rubocop-rake, because the parity job now installs rubocop-performance.

# Choices made while main with the built-in RuboCop cops was merged into land-53

- Main checks and formats Ruby inside rasp and keeps an installed RuboCop only for what the built-in cops cannot follow. That is taken as it is. What this branch had changed in the calls of RuboCop moved with them from `src/tools/ruby.rs` to `src/tools/rubocop.rs`: the limit counts processor time, options of the project that write or hide are dropped a second time, and output without RuboCop's own mark before the source is an error.
- Main refuses to run the RuboCop of `RASP_RUBOCOP` when the project passes options that write files or hide findings, and names the option. This branch ran it without them. The rule of main stays, because it says what was not followed and changes no file. The test of this branch now asks for that, and for the same options with the built-in cops, which format as if the options were not there.
- `rasp fmt --check` leaves an unreadable Ruby file unnamed only when the configuration leaves it out. The built-in reader of the configuration now answers that, and RuboCop only where it formats the file. Ruby scripts without an extension are covered too.
- A Ruby file for a newer Ruby than the configuration names ends `rasp fmt --check` with exit code 2, as every unchecked file does on this branch. The test of main asked for 0. Without `--check` it is still skipped with exit code 0.
- Tests of main that used Dart as the language without its program, and tests of this branch that used Ruby for it, now use Kotlin without Java, since both of the others are formatted inside rasp.
- `rasp watch` and the language server also follow `.standard.yml` and `.standard_todo.yml`.
- `rustfmt_parity` has the checks of both sides for a lost import and a moved comment, because they accept different cases.
