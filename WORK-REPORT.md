# EMB: lint the shell scripts that live inside of other files

## Result

`rasp lint` now also checks the scripts in makefiles, GitLab and CircleCI configs, composite actions, `package.json` and Markdown blocks that start with a `#!` line. Each kind is described in DIVERGENCES.md under "Shell: the scripts inside of other files are checked", with the findings that stay off, the reason for each, and how to turn a kind of file or a folder off.

The code comes from `wip-shell-ready-2`: `src/tools/shell/embedded/{makefile,markdown,pipelines,text,yaml}.rs` and the test file. Nothing was taken from `crates/rasp-shell/src/lint`, that folder was not opened, and the source of ShellCheck was not read. ShellCheck is only started as a program.

## Decisions

- Levels: only what ShellCheck calls an error is an error in these files. Its warnings do not fail the run, unlike those in a shell file. With them, 145 of about 310 public projects would have turned red, mostly over SC2046 in lines such as `go test $(go list ./...)`. SC1035, SC2045 and SC2068 are warnings too, because `!(cmd)`, `for f in $(ls)` and a bare `$@` do what was meant for most values. A user can raise any rule in `[rules]`.
- A missing, crashing or slow ShellCheck gives a warning for these files and leaves the exit code alone, so a project without shell files does not turn red on a machine that cannot download it.
- YAML that does not parse is counted as skipped. It does not fail the run, except with `--strict`, where a file that was not checked always counts.
- `lint --fix` never changes these files.
- npm scripts use the shell that `.npmrc` (`script-shell`) or `pnpm-workspace.yaml` (`scriptShell`) names.
- A makefile with `include`, or a `.mk` file, without a `SHELL` of its own is checked as bash: the other makefile may set the shell.
- Scripts of only simple words (`tsc && jest --ci`) are not given to ShellCheck. Compared over all projects with this shortcut turned off: one finding was missing (SC2285 for `A += b`), and the shortcut now leaves such lines to ShellCheck.
