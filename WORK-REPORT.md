# Say why a task ran again: independent review

Branch `say-why-on-top-8`, on `settings-with-all-reviews` (8274f3c7). The two commits of `say-why-a-task-ran-again` come
first, the repairs follow, one commit for each group of findings.

## Can it go into 0.2.0?

Yes, if the cost in projects with thousands of tasks is accepted. The benchmark
of the repository stays below the limit of 3 %, but by CPU time a project made
of 1,000 or 5,000 tasks is above it, see "Checks". The branch
`say-why-on-top-8-next` has one commit more that removes most of that cost:
better take both.

No test was found that fails because of this branch. Two things are open on the
base itself: `cargo clippy --all-targets -- -D warnings` fails in files that this
branch does not touch, and five test files fail with and without it, see
"Checks".

No wrong result was found: the notes only explain, and no run takes a result
from the cache because of them. Finding 7 kept a first run out of the cache. Of
118 tasks in 14 projects 108 had the same key with and without the feature. The
other 10 use `env_file`, whose key is salted at random for each cache, so they
cannot be compared and differ between two caches of the base as well.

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

All with the program of the last commit, if nothing else is said:

- All test binaries of `tests/` were run on their own, and 18 of them fail. Five
  of those fail on the base too, with the same tests: fmt_js_unformatted,
  grep_parity, html_and_json_rules, ruff_parity and signals_heard (it names
  `tests/config_migrate.rs`). The other 13 stop because knip or oxlint is not
  installed here.
- Of the area: why_again 38, pipelines 28, pipeline_inputs 44,
  pipeline_upstream 28, pipeline_far 17, pipeline_far_folders 10,
  pipeline_around 13, pipeline_outputs 3, learned_tools 3, docs_examples 3, all
  passed.
- Before the last two commits: the 1,706 unit tests of rasp-cli (11 more are
  ignored by the repository) and the tests of 24 further binaries passed. As
  another user than root why_again 37, honest_files 34 and honest_owner 1
  passed.
- `cargo fmt --all --check` passes.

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

Cost, release builds of the base and of the last commit:

- `scripts/bench.py count`: at most +0.8 % instructions (`plan`), cached run
  +0.6 %, every other command between -0.4 % and +0.1 %, size of the binary
  +0.2 %. The limit is 3 %, and the script passes.
- That benchmark has few tasks. Made projects, median of three, CPU time:

  | | 1,000 tasks | 5,000 tasks |
  |---|---|---|
  | first run | 4.00 to 4.10 s (+2 %) | 19.51 to 23.01 s (+18 %) |
  | cached run | 0.28 to 0.29 s (+4 %) | 1.39 to 1.41 s (+1 %) |
  | `plan`, everything changed | 0.26 to 0.37 s (+42 %) | 1.32 to 2.86 s (+117 %) |
  | run, everything changed | 3.35 to 3.85 s (+15 %) | 20.55 to 24.50 s (+19 %) |

  The first run of 5,000 tasks takes 10.04 to 12.64 s (+26 %) on the
  clock. An earlier single measurement showed +3 % CPU there and was wrong.
  The cost grows faster than the number of tasks. The branch
  `say-why-on-top-8-next` repairs most of it.

Not green or not run:

- The tests of the other crates did not all run.
- clippy for Linux, Windows and macOS, all targets, each to its end: it
  complains only in `src/fmt/biome/kept.rs`, `src/workspaces/far/manifests.rs`,
  `src/skipped.rs` and `tests/pipeline_far.rs`. These four are as in the base.
  With `-D warnings` it fails because of them. This was run on the commit of
  `say-why-on-top-8-next`, which changes little in two files.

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
