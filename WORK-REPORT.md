# AGT5: coding agents use rasp

Work in progress. Base: settings-with-review (de3b7e76).

## Decisions

- Another session works on the same task on the branch wip-agents-use-rasp. Its clean commits are part of this branch, cherry-picked onto the base with the review repairs, so that only one of the two branches has to be taken. Its commit "Keep unfinished work and the report" is not in it. Its "Refuse an empty path in the MCP tools" is left out, because a commit here does the same.
- A plain `rasp lint` still repairs files when the ruff config has `fix = true`: that is documented and has tests. Only runs that promise to look (MCP, `rasp ci`, the editor, `--staged` without `--fix`) no longer do.
- `-q` still hides which files were not checked: a test fixes this as meant. The setup skill now says so.
- A file named on the command line is checked although it is excluded, as documented. The git hook was repaired instead, so that it does not name such files.
- MCP answers still carry each result as text and as structured content: the protocol asks for it for older clients.

## How it was tested

40 public projects that never saw rasp, split among four helpers that had only the skills, `--help` and the MCP server: set up, find and repair faults, run the checks, deploy to a made-up target. Every MCP tool was compared with its command, with wrong arguments, cancelled calls and eight calls at once. About 75 places were written down with a reproduction; each commit names the fault and what its test proves.

## Looked like faults, are none

- MCP `ci` and `rasp ci` do share their cache. The difference came from Python, which sets `LC_CTYPE` for the programs it starts, and the task ran `date`, which depends on it.

## Still open

- Kotlin: the ktlint version that Spotless pins is not followed, and no line says so (okio: 4,910 errors in a project that is clean with its own version). JVM files belong to another session.
- `rasp fmt --check` names a file that should have been checked twice, as a warning and in the list at the end.
- `rasp check`, `rasp deadcode` and `rasp i18n check` print megabytes in very large projects; `-q` is the short form for the first and the last.
- The hooks for coding agents run `rasp check` only, not lint or fmt. Their text says so now.

## For the release notes

- Coding agents: `rasp init --agents` brings older skills up to date and names a file it keeps. MCP answers say when nothing was looked at, count what they leave out of each list and carry the warnings of the command as `notes`. Calls keep the order in which they arrive, a cancelled call writes nothing, and an empty path is an error. `explain` knows every rule id that a finding can have.
- `rasp lint` counts the files of languages that have no linter in rasp, and `--output-format json` has them as `withoutLinter`. `rasp ci` says when a step looked at no file.
- With `fix = true` in the ruff config, `rasp ci`, the editor, the MCP server and `rasp lint --staged` no longer write files.
- `rasp lint --staged` and `--changed` leave excluded and vendored JavaScript alone, and a git hook that is only a rasp command gets no excluded file.
- Findings in Ruby and PHP files say whether `--fix` repairs them.
- `rasp fmt` refuses TOML whose syntax error it used to remove, and says why it skipped files.
- `rasp ci --job lint` runs the step of rasp also when a hosted job has that name.
- Links to `#user-content-...` in Markdown are no longer reported when the heading exists.
- `rasp i18n`: extracted text gets the placeholders and escapes of the project's library, `placeholder-mismatch` compares names and not their number, and locale files of a variant such as `ca-valencia` are checked.
- `rasp spell` leaves translations that are not English alone.
- `rasp deploy`: the plan names the way back from the new commit, `--if-new` says when a commit was rolled back, and the last line says what is live after a failed check.
- `rasp env check` warns when there is no .env file.
