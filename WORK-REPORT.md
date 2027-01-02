# Saying why a task ran again costs less: second row

Branch `say-why-on-top-8-next`, one commit on top of `say-why-on-top-8`, which
has its own report. It can go into 0.2.0 together with that branch.

## What was wrong

To say why a task ran again, each task copied and hashed the whole text of all
settings files. Each reason searched the same text once more for the title of
its task. With a rasp.toml that grows with the tasks, the time grew with the
square of their number. No reason and no result was wrong.

## What changed

The settings are hashed once, when they are read. If there is one settings file,
its text is not searched. Keys and results stay as they are.

## Measurements

Made project with 5,000 tasks, CPU time in seconds, median of three, three
binaries built alike (optimized, but without link time optimization):

| | base | say-why-on-top-8 | this branch |
|---|---|---|---|
| first run | 21.66 | 23.41 (+8 %) | 21.80 (+1 %) |
| cached run | 1.43 | 1.43 | 1.49 (+4 %) |
| `plan`, everything changed | 1.36 | 3.10 (+128 %) | 1.73 (+27 %) |
| run, everything changed | 20.33 | 25.56 (+26 %) | 22.82 (+12 %) |

Single runs differ by up to 10 %, so the small differences say little. What is
left of `plan` prints four times as much text, one reason for each task.
`scripts/bench.py` was not run again for this commit.

## Checks

- `a_long_rasp_toml_is_not_hashed_again_for_each_task` in `tests/why_again.rs`
  fails without the repair, with six older tests of that file: a debug build
  stops when a long text is given in the place of a hash. It does not measure
  time.
- why_again 39, pipelines 28, pipeline_inputs 44, pipeline_upstream 28,
  pipeline_far 17, pipeline_far_folders 10, pipeline_around 13,
  pipeline_outputs 3, learned_tools 3, docs_examples 3 and 1,120 unit tests, those
  of the pipeline among them, pass. The other tests were not run again.
- 300 new random projects, 5,638 calls: 8 projects differ from the model, all in
  the known way (a file "counts now" where the model wants "is new").
- clippy for Linux, Windows and macOS names only four files of the base, see the
  report of `say-why-on-top-8`.

## Looked at without a fault

Changed modes, linked folders and files, edits that keep size and time, names
that are not UTF-8 or hold a line break, named pipes, a file of 300 MB, a
repository inside the inputs, outputs that were changed, removed or replaced, a
task that writes its own input, and `env_file`. Each change was seen, and each
second run was cached.

## Still open

- The key of each task also hashes the whole text of the settings. That is older
  than this feature, and another way would change every key.
- A file around a package that was only renamed "counts now".

## For the release notes

Nothing of its own.

READY 9e8b952a49b206dd8d1c1d3c074917402ddd72d7
