---
name: rasp-doctor
description: Score the health of a project from 0 to 100 with rasp doctor and raise the score by repairing real problems. Use when asked how healthy or clean a codebase is, for an overview of what to improve first, or to hold a score in CI. For findings in the files of one change, use the rasp skill.
---

# Health score

No `rasp` on the `PATH`? Use `npx @pulkitxm/rasp`. When it does not know a command below, update it.

## Measure

```sh
rasp doctor
rasp doctor --verbose
```

The score comes from rule packs that are the same for every project. The project's own lint config does not count, so more is reported than by `rasp lint`. The first command shows a few findings of each rule, `--verbose` all.

The rules know JavaScript, TypeScript, Python and Swift. `not checked` and `read only as text` do not mean clean: use `rasp lint` and `rasp deadcode` there.

- Exit `0`: done. On your machine a low score does not fail.
- Exit `1`: findings at the level of `--fail-on`, or a score below `--min-score`.
- Exit `2`: a part could not run, a pack could not be read, or the lock is missing in CI. A `partial` score is not the score of the project: repair the reason first.

## Raise it

1. Write down the score. `--category security` shows one part of a long list.
2. Security first: one security error keeps the score at 59 or less. Then correctness, which keeps it at 89 or less. Then the rule with the highest cost.
3. Clear a rule completely before the next one: its first finding costs the most.
4. Read the code around each finding, repair the cause, and run the tests.
5. Measure again and tell the user the score before and after, and what is left.

`rasp lint --fix` and `rasp check --fix` repair some of it. Do not rewrite code that works for a style rule without asking.

## Hold it

```toml
[doctor]
fail-on = "error"
min-score = 80
```

```sh
rasp doctor update
```

`update` needs the network and writes `.rasp/doctor.lock`. Commit it: CI uses exactly those packs, and exits `2` without it. On a branch, `rasp doctor --base origin/main` counts only the findings that are new.

## Do not buy points

Never turn a rule off under `[doctor.rules]`, exclude source files, split findings over files or lower `min-score` to get a better number. When a rule does not fit the project, show the user its findings. If they agree, turn that one rule off and write the reason next to it.
