---
name: rasp-hooks
description: Add, change, run or repair git hooks that rasp manages in rasp.toml, such as pre-commit, commit-msg and pre-push. Use when asked for a git hook or commit message rules in a project with rasp, or when a commit or push is stopped by a rasp hook. To move from husky, lefthook or pre-commit, use rasp-migrate.
---

# Git hooks

No `rasp` on the `PATH`? Use `npx @pulkitxm/rasp`. When it does not know a command below, update it.

## Add them

Hooks are tables in `rasp.toml`:

```toml
[[hooks.pre-commit.commands]]
name = "format"
run = "rasp fmt {staged_files}"

[[hooks.pre-commit.commands]]
name = "lint"
run = "rasp lint {staged_files}"

[[hooks.pre-commit.commands]]
name = "check"
run = "rasp check {staged_files}"

[hooks.commit-msg]
conventional = true

[[hooks.pre-push.commands]]
name = "ci"
run = "rasp ci --push"
```

- With `{staged_files}` a command is skipped when no file matches. Without it, it gets no files. `glob = ["*.py"]` narrows it for a tool that reads only some files. rasp picks its files itself.
- What a formatter fixes is staged again. Changes you did not stage stay out of the commit.
- Only errors stop a commit. `rasp check --deny-warnings {staged_files}` stops it on warnings too.
- Keep pre-commit quick. Tests belong in pre-push.

Do not remove or change hooks that are already there unless you were asked to.

## Install and try them

```sh
rasp hooks install
rasp hooks list
rasp hooks run pre-commit
```

- `install` exits `1` with `kept existing hooks` when a script that is not from rasp is in the way. When rasp replaces that script, run `rasp hooks install --force`, which keeps the old one with the ending `.pre-rasp`.
- Each person runs `rasp hooks install` once after cloning. Run it again after you add a hook table.

## When a hook stops a commit or a push

- Exit `0`: the hook lets the commit or push go on.
- Exit `1`: a command failed or the message breaks a rule. The output names it. Repair the cause, stage the change and commit again.
- Exit `1` with `a hook changed lines on or right next to your unstaged edits`: look at the staged version with `git diff --cached`, then commit again.
- Exit `2`: rasp could not run, for example because `rasp.toml` is not valid. Repair that.

Never get around a hook with `--no-verify`, `RASP_SKIP_HOOKS` or by deleting its command. Only the user decides that. When a finding is in code that you did not change, say so and ask.

## Take them out

```sh
rasp hooks uninstall
```

This removes the scripts of rasp, puts back what `--force` moved away, and leaves `rasp.toml` as it is.
