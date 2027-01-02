# Say why a task ran again: independent review

Branch `say-why-on-top-8`, on `settings-with-all-reviews` (8274f3c7). The two commits of `say-why-a-task-ran-again` come
first, the repairs follow, one commit for each group of findings.

## Can it go into 0.2.0?

Yes from what was checked, on two conditions, because this branch was pushed
before every check was green:

1. The whole suite has to run once in CI. Here it did not get to its end, see
   "Not run or not green".
2. `cargo clippy --all-targets -- -D warnings` fails on the base itself, in
   files that this branch does not touch.

No finding was about the result of a task: the notes only explain, and no run
takes a result from the cache because of them. Keys are the same with and
without the feature.

## What was wrong, and what changed

Weight: A to I are the findings of the task, the rest came up in the review.

| | Weight | Finding | Now |
|---|---|---|---|
| A | high | Values of `env`, commands and files were kept as unsalted digests of 32 bits, so a copy of the cache confirmed a guess | Every digest is made with a random key of 256 bits in the home folder, never in the cache |
| B | high | Only files named `.env*` counted as secret | All files alike |
| C | high | A `needs_env` variable that a script names was kept salted and unsalted | Once, with the key |
| 1 | high | A key file of zeros or of one digit was taken, which undid A | A key has 64 hexadecimal digits of at least 8 kinds, or is made anew |
| D | middle | A result from the cache was not the last run, so the next reason named files that had not changed | Every result that is used is the last run |
| F | middle | rasp.toml saved during a run made every old setting "gone" | The settings that the run began with are compared |
| E | middle | A file that is ignored now "is gone", and a removed pattern was blamed on `args` | "does not count any more", with the true cause |
| 2 | middle | Far folders, patch files and manifests above had no reason, or showed a whole path | Named from the project, with the manifest that names them |
| 3 | middle | 300 random projects showed five untrue or missing reasons: a far folder without a matching file, a variable that counts for two reasons, an edited file that "is new", `**/*.txt` blamed for `../gen/data.txt`, an empty table that "is gone" | All five repaired |
| 4 | middle | After an update each first run said "no earlier run is in the cache" and then took results from it | Said only when the cache holds no result either |
| H | middle | 300 packages that share files kept 18 MB of notes, and the JSON had 18 MB | 1.4 MB and 3.8 MB; 50 reasons, then a count |
| I | low | Notes of renamed tasks stayed for good | Removed once a day, when older than an hour |
| G | low | RASP_STRICT was blamed on compilers, and several states of buf had one name | Own text, own names |
| 5 | low | Notes that were cut off were never mended while the task was cached | Their length is checked |
| 7 | middle | With a home folder inside the project, rasp wrote its key into the project: the first run was "not cached: files it reads changed during the run", and a cache of CI could have taken the key along | No key is written there, and only new and gone files are named |
| 8 | low | With `--affected`, check, fmt and lint gave "the commit of `--affected`" as a second reason, which their keys do not hold. The docs showed it | Gone, and the docs example is corrected |
| 6 | low | A target of a link outside of the project had no reason | Named |

The tests are in `tests/why_again.rs` and `src/pipeline/notes.rs`. With the
binary of the two original commits 27 of the then 37 tests of why_again fail.
The other ten pass with it too, so they hold what already worked and prove no
repair. 8 is held by the docs example in `tests/docs_examples.rs`. Finding 7 was
found by that example as well, and its own test came last: it was not tried
against the binary before the repair.

## Checks

Passed on the last commit:

- `tests/why_again.rs` 38 of 38, `tests/docs_examples.rs` 3 of 3.

Passed after the rebase, before the last two commits:

- The 1,706 unit tests of rasp-cli (11 more are ignored by the repository) and
  the tests of 24 further binaries, most of them of the other crates.
- pipelines 28, pipeline_inputs 44, pipeline_upstream 28, pipeline_far 17,
  pipeline_far_folders 10, pipeline_outputs 3, learned_tools 3.
- 147 of the 812 other test binaries of rasp-cli. Some of them ran while the
  binary was built again for the last two commits.
- As another user than root: why_again 37, honest_files 34, honest_owner 1.
- `cargo fmt --all --check`.

Random projects with one to three changes, compared with a second model of the
rules: 300 projects, 5,841 calls. 16 projects differ. In 15 a file "counts now"
where the model wants "is new". In those looked at, an ignore file had changed
as well, so rasp cannot know better, but one is the renamed file under "Still
open". In the last one the model was wrong. 120 of them were run again on the
last commit, with the same result.

Hostile states (broken, swapped and read-only files, several runs at once):
about 2.0 million candidates for digests in each of 3 projects matched no
number in the notes. Runs side by side broke nothing in 20 rounds. This was
before the last two commits.

Cost, measured before the last rebase and the last two commits, and not again:

- Instructions, base against branch: at most +0.8 % (`plan`), cached run and
  lint +0.6 %, doctor +0.4 %, size of the binary +0.1 %. The limit is 3 %.
- That benchmark has few tasks. By CPU time a project made of 5,000 tasks costs
  more: cached run 1.30 to 1.42 s (+9 %), first run 17.9 to 18.5 s (+3 %), and
  `plan` with everything changed 1.39 to 3.05 s, because every task then says
  why. With 1,000 tasks that plan takes 0.28 to 0.36 s and the first run 2.95
  to 3.48 s.

Not run or not green:

- About 660 test binaries of rasp-cli were not run on this branch.
- `sql_reads_more`, `fmt_growth`, `rustfmt_parity` and `never_falsely_clean`
  were stopped after 170 s on a machine that compiled at the same time. They
  have no result.
- `deadcode_node_test` needs knip, and 2 of the 13 tests of `pipeline_around`
  need shellcheck. Neither is installed here. They fail for that reason.
- clippy on Linux stops at `src/fmt/biome/kept.rs:189` and
  `tests/pipeline_far.rs:2893`, both from the base. It names nothing in files of
  this branch, but targets behind an error may not have been looked at.
- clippy for Windows type-checked the program and stopped at lints of the base
  in `src/skipped.rs:720`, `src/fmt/biome/kept.rs:177` and `:241` and
  `src/workspaces/far/manifests.rs:172` and `:176`. It named nothing in files of
  this branch. That was before the last two commits. macOS was not reached.

## Still open

- Older than this feature: the names of the files in
  `.rasp/cache/names-<version>/` are a plain SHA-256 over names and digests of
  the inputs, and the key of a task holds the values of `pass_env` without a
  salt. Whoever has the cache and knows every other input can confirm a guess
  with them. The key above could be used there too, but then a cache would not
  be shared between machines any more.
- A CI machine with a fresh home folder has another key, so there rasp names
  only what is new or gone and says once that it cannot tell the rest. A key
  that CI passes in would help. Nothing untrue is said.
- A folder in the place of a notes file or of the key is left alone. Tasks
  then say that rasp knows no earlier run.
- Whoever can write to the cache can swap notes and get an untrue reason. The
  same person could swap results.
- A package step that also reads files around its package says "counts now" of
  a file there that was only renamed. "is new" would be better.
- `buf`, `uv`, Go and Maven manifests were tried by hand and by tests, not by
  the random projects.

## For the release notes

- rasp says in one line under a task why it ran again, and `rasp plan` says it
  before. All reasons are in the JSON of `plan` and `--report json` under
  `why`.
- rasp writes one random key to `~/.local/state/rasp/last-runs.key` (on Windows
  below `%LOCALAPPDATA%`). It never leaves the machine and no result depends on
  it.
- The first run after the update cannot say what changed.
- With a home folder inside the project no key is written, and rasp names only
  files that are new or gone.

READY d6de454c67531bfa347f25b6bf4a984f2cb60a3e
