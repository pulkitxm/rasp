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
   - `ran again: src/cart.ts changed (`src/**` in `inputs` of build in rasp.toml)`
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
  837 to 961 bytes in a project of 4 to 7 files. Above 3,000 entries it keeps
  one digest per folder.
- `.rasp/cache/last-settings`: the settings of the last 20 versions of
  `rasp.toml`, as digests, once for all tasks.
- Variables, secrets and `.env*` files are kept as 16 bits, so that a stored
  digest cannot confirm a guess. Secrets are salted too. Only names are shown.

## Decisions

- When more than one task has something to say and none has an earlier run,
  there is one line for all of them, `no earlier run of any of them is in the
  cache`, not the same line under each.
- A task that is never cached by its own definition, `--force` and `--no-cache`
  give a reason only in the JSON. The user chose that, a line would be noise.
- After an update of rasp from a version without these files, the first run says
  that there is no earlier run.
- In `tests/pipeline_upstream.rs` a helper took the first line under a task for
  its output. It now steps over the new line. No assertion changed.

## Proof

