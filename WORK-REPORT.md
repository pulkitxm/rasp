# Say why a task ran again (WHY)

Branch `say-why-a-task-ran-again`, two commits on top of
`one-settings-file-and-more-rules` (5a9b02bf), then this report.

## What was wrong

1. `rasp plan` in a project without a finished run read every installed program
   again each time, and the second `rasp run` read them once more. What rasp
   learned about them was saved only when `.rasp/cache/runs` was there already.
2. `rasp run` and `rasp ci` ran a task again without a word about the reason,
   and `rasp plan` only said `run`.

## What changed

1. What a plan or a run learns about the programs is saved from the first time
   on. A project with nothing to cache, a run with `--no-cache` and
   `RASP_NO_CACHE` still create no file.
2. One line under the task says why it ran, and where that input is named:
   - a file that changed, is new or is gone, a variable, a program, a setting, a
     task it depends on, another version of rasp, a failed last run, a result
     that is gone, or no earlier run
   - ``ran again: src/cart.ts changed (`src/**` in `inputs` of build in rasp.toml)``
   - `rasp plan` says the same after `because`, before anything runs
   - `rasp plan --json` and `--report json=PATH` list every reason under `why`
   - documented in `site/src/pages/docs/pipelines.astro` ("Why a task ran
     again") and in the guides of `run`, `ci` and `plan`. The example is the
     output of a real run, `tests/fixtures/docs/run-why`.

The reason comes from the code that computes the key. That code can now also
note what it puts into the key. Neither the inputs of the key nor their order
changed.

What is stored beside the results, only to explain:

- `.rasp/cache/last-runs`: one file per task with 32 bit digests of its inputs,
  360 to 467 bytes in the small project of the docs. Above 3,000 entries it keeps
  one digest per folder.
- `.rasp/cache/last-settings`: the settings of the last 20 versions of
  `rasp.toml`, as digests, once for all tasks.
- Variables, secrets and `.env*` files are kept as 16 bits, so that many
  values share a digest and a match proves no guess. Secrets are salted too. Only names are shown.

## Decisions

- When more than one task has something to say and none has an earlier run,
  there is one line for all of them, `no earlier run of any of them is in the
cache`, not the same line under each.
- A task that is never cached by its own definition, `--force` and `--no-cache`
  give a reason only in the JSON. Who passes an option or writes
  `cache = false` knows it, and the line would come on every run.
- After an update of rasp from a version without these files, the first run says
  that there is no earlier run.
- In `tests/pipeline_upstream.rs` a helper took the first line under a task for
  its output. It now steps over the new line. No assertion changed.

## Proof

Keys: `rasp plan --json` of the base and of this branch, over 22 projects (the
examples of the docs, the generated projects of `scripts/bench.py`, and one with
secrets, a setup task, scripts and four built-in steps). Each was compared
before and after a run, after an edit, with `--affected` and with other
variables. Each binary also read the results that the other one had stored. The
keys and states are the same, with one exception that the base has against
itself too: before the first run there is no stored salt, so the key of a task
with secrets differs in each `rasp plan`.

Instructions, `scripts/bench.py count --limit 3`, built as in the job "No
command gets slower": it passes.

| command             | change         |
| ------------------- | -------------- |
| `run warm`          | +0.1%          |
| `plan`              | +0.4%          |
| every other command | -0.3% to +0.2% |
| size of the program | +0.1%          |

Cases that the benchmark does not have, on its generated project of 12 tasks:

| command                                                   | change |
| --------------------------------------------------------- | ------ |
| `rasp plan`, everything cached                            | +0.8%  |
| `rasp run`, everything cached                             | +0.1%  |
| `rasp plan`, 1 of 12 tasks would run                      | +0.2%  |
| `rasp plan`, all 12 would run and each has an earlier run | +3.7%  |

The last row is above 3%. It is the price of reading 12 earlier runs and naming
12 reasons, about 0.1 million instructions for each task that will run. It was
13.5% before the settings were kept once for all tasks.

First part: three `rasp plan` in a row in a new project whose task starts
node, python and git took 43, 43 and 43 ms before and take 43, 11 and 11 ms now.

Tests, on Linux:

- `cargo test --workspace`: every test file passes, 12,565 tests. The files
  were built once and run three at a time. The tests that compare with knip,
  prettier, oxlint and others ran with those programs installed.
- New: `tests/learned_tools.rs` (3), `tests/why_again.rs` (11) and unit tests
  in `src/pipeline/notes.rs`.
- As a user that is not root: `honest_files`, `why_again`, `learned_tools`, the
  pipeline tests and every other test file that takes a permission away, 36
  files, all pass.
- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`
  are clean.
- Windows and macOS: clippy for both targets is clean, with the compiler
  stand-in of `scripts/clippy-elsewhere.py`, because a plain `cargo check` for
  Windows stops here in the C part of `psm`. The tests did not run on either.
- The site builds, and the new section was read in the built page.

## Still open

- `wip-say-why-a-task-ran-again` could not be deleted: the remote refuses that
  from here with HTTP 403. It holds nothing that is not on this branch, so it
  can be deleted.
- `rasp plan` when every task would run needs 3.7% more, see above.
- Seen on the way, not changed, because the key had to stay: a task with
  `inputs` that starts a script which is not among them does not count the
  variables that only this script reads. Such a task stays cached when one of
  them changes. The base does the same: a task with `inputs = ["src/**"]` that
  runs `sh tools/s.sh` stayed cached when the variable in `tools/s.sh` changed.
- The files of a task that was renamed or removed stay in
  `.rasp/cache/last-runs` until the cache is cleaned. Each is small.

## For the release notes

- `rasp run`, `rasp ci` and `rasp plan` say why a task runs again: which file,
  variable, program, setting or task changed, and where it is named. Every
  reason is in the JSON output under `why`. Values of variables are never shown.
- The second `rasp plan` in a new project is about four times as fast.

READY a9f862499b27a45a1b6cb502d2bb92fae7bae18f
