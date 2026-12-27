NOT SAFE (review still running, see "What is missing")

# review-75-fixes: the last review of land-75

Base: main 9266c924f. Reviewed: origin/land-75 at cad5f03b2. The repairs below go on top of it, one commit each. Every one has a test that fails without it.

## Repairs, worst first

A formatter that changes what a script does:

1. `Leave a shell script whose strings need their carriage returns`: a script with LF lines and a CR LF inside a quoted string or a here-document lost the CR when it was formatted, as with shfmt, so it sent or wrote something else. rasp now leaves the file as it is and says why.
2. `Keep arithmetic in a script for sh together`: `((i++))` below `#!/bin/sh` became `( (i++))`, as with shfmt. A shell such as bash in its sh mode ran arithmetic before and a command in two subshells after.

A fix that changes code:

3. `Keep a local value that a script asks terraform console for`: `rasp lint --fix` removed a local value that a script, makefile or workflow of the repository reads with `echo local.x | terraform console`.

A result that is called clean without being checked:

4. `Report a breaking change that only the rules of its user forbid`: in a workspace with `buf.work.yaml` a change was dropped without a word when the module of the file allows it and a module that imports the file forbids it. buf reports it.
5. `Read the older Protobuf files behind a linked folder`: with `against = "../before"`, files behind a linked folder in `before` were not compared and nothing said so.
6. `Compare again when a sparse checkout ends`: `rasp run` gave the old green answer from the cache.
7. `Refuse to compare Protobuf files with themselves`: `against = "."` was always green.
8. `Check a Terraform module that has a backup beside it`: a file such as `main.tf~`, `main.tf.orig` or `.#main.tf` turned the new Terraform rules off for the whole module, without a word.
9. `Keep the findings of a script that has a note about its syntax`: in a recipe with `$(X)` or a step with `${{ }}`, one harmless remark of ShellCheck dropped every other finding of the script.
10. `Check package scripts again when the shell of npm changes`: `rasp watch` kept the old findings after a change of `.npmrc` or `pnpm-workspace.yaml`.

A project that was green with 0.1.6 and is red now, or a false finding:

11. `Let a pipeline pass when ShellCheck is missing for scripts in other files`: on a machine without ShellCheck and without a network, `rasp run` and `rasp ci` failed for every project with a makefile or a `package.json` that has a real script. `rasp lint` passed.
12. `Do not fail a run for scripts in other files that work`: `exit -1`, `((a) || b)`, `echo === a ===` and a loop over one quoted word are warnings now, no errors. rxjs, cluster-api, cson, domain-browser, nested-error-stacks and tempusdominus went from green to red. A comment in a recipe of several lines, which needs its backslash, and `NODE_ENV=test mocha` give nothing any more.
13. `Leave batch commands in package scripts and CI jobs alone`: `tsc && if not exist dist mkdir dist` and GitLab jobs with the tag `win10` were read as sh and gave errors.
14. `Warn about a name that Terraform may never read`: a wrong name in the `content` of a `dynamic` block failed the run although `terraform validate` accepts it. It is a warning unless `for_each` is a written list or map with values.
15. `Compare Protobuf files with the buf.yaml above their settings`: with a `rasp.toml` below the `buf.yaml`, the comparison ignored that `buf.yaml`, so it used other rules or stopped at imports.
16. `Read a workspace with its old name at the compared commit`: with a `buf.work` file, every comparison failed, also of an unchanged tree.
17. `Do not call a Protobuf file deleted that a dependency brings now`.

A run that hangs, raw text, tests and docs:

18. `Refuse an .editorconfig that is a pipe or a device`: the new formatter waited for ever for a pipe and read `/dev/zero` until the memory was full. The shfmt program was stopped by a time limit.
19. `Escape file names in the warnings of lint`: a file name with an escape sequence or a line break reached the terminal and the log of GitHub Actions raw.
20. `Make the Windows test of a killed run start its tool`: the batch had moved the test to shfmt, which is no program any more, so it checked nothing.
21. `Search the packaging texts across line breaks`: the Snap text still promised type checkers; the test of the batch missed it because the words are on two lines.
22. `Remove a double row and reorder the Dart paragraph`.

## What is missing

The whole test suite, the speed measurement and the checks for Windows.
