# SPD: no command slower than the program it replaces

The finish line is reached: with the final code rasp is at most 5% slower at the median in every pair, on 46 public projects (29 with Python files that ruff formats, 28 with scripts that oxlint reads). In six of the seven pairs it is faster at the median. Every single project that is still more than 10% slower is named below with its reason. A few last checks are unfinished, see "What is unfinished".

| pair | projects | median before | median after | geometric mean before | after | more than 10% slower before | after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| fmt / ruff format | 29 | 1.377 | 1.042 | 1.426 | 1.041 | 27 | 5 |
| lint / ruff check | 29 | 1.164 | 0.900 | 1.171 | 0.885 | 19 | 2 |
| files / fd | 46 | 0.822 | 0.787 | 0.852 | 0.793 | 3 | 0 |
| grep / ripgrep | 46 | 0.769 | 0.725 | 0.759 | 0.715 | 0 | 0 |
| lint / oxlint | 28 | 1.029 | 0.688 | 0.716 | 0.468 | 12 | 1 |
| spell / typos | 46 | 0.716 | 0.587 | 0.709 | 0.558 | 7 | 3 |
| loc / tokei | 46 | 0.501 | 0.480 | 0.496 | 0.473 | 0 | 0 |

"Slower" is time of rasp divided by time of the official tool, cold. "Before" is main at 2a970346e, "after" is this branch with main at 6d95022 merged (c72b250). Both binaries and the official tool were measured in the same run, in turns, 20 runs each; Python 60 runs each (three whole measurements).

## How it was measured

- Release builds with the profile of the repository (fat LTO, one codegen unit). Cold as in eval/run.py: `RASP_NO_CACHE=1` and a cache folder that is removed before each run, `--no-cache` for ruff. hyperfine 2.0.0, rounds of 5 runs in turns, one measurement at a time, nothing else running.
- ruff 0.17.7, oxlint 1.98.0 (npm, started through Node like in eval/run.py), typos 1.53.0, ripgrep 16.0.0, fd 10.5.2, tokei 15.0.0. ripgrep, fd, tokei and hyperfine were built with `cargo install --locked`, because downloads of GitHub releases are refused here (403). Their published binaries may be a little faster or slower.
- The machine was replaced once, before the final measurement. The new one is about 15% slower and every ratio of fmt is higher there, also the one of the old binary. The nearly identical code before the last merge had a median of 1.002 for fmt and 0.921 for lint on the first machine. Two binaries measured side by side (before and after the merge) showed no difference, so the merge is not the reason.
- The three measurements of Python on the final code, each on its own: fmt 1.045, 1.041, 1.033; lint 0.886, 0.913, 0.877. Pooled 1.042 and 0.900. The margin of fmt is small: a single measurement on a busy machine can show more than 1.05.

## What cost the time, and the fixes

One commit each, found with perf and callgrind.

| commit | what a profile showed | fix |
| --- | --- | --- |
| ab061da | `rasp` removes ruff's cache folder and writes into it even when no cache is wanted | write nothing while RASP_NO_CACHE is set |
| cc92aa6 | ten threads start only to look for Python files that were already named | look for them on the thread that is there |
| 56bc1f0 | `rasp spell` starts Java for Kotlin files | read them without it |
| 4abf2c8 | named scripts go through a walk that looks at each file again | lint them directly |
| 7d050cd | about 25 readlink and 18 statx for each named file | resolve each folder once |
| 1306bef | every step asks again whether a named file is a file | look once and remember it for the run |
| 0549883 | the search for workflows looks at each named file | decide by name first |
| 601b293 | ignore rules are looked for above files that are no Python | only above Python files |
| d262995 | the count of possible nesting runs over each text several times | one pass |
| 6e1fe55 | one regex of 15 KB for generated headers is built in every run, 4 to 6 ms | 52 small ones, built when needed |
| 00f7094 | `rasp spell` reads its types, then looks for files | both at the same time |
| 4004c57 | line breaks of a report are found byte by byte | memchr |
| 56cb0a3 | full tables are built for each pattern of ignored files: 62% of `rasp files` on a small project, 128 million instructions of every `rasp spell` | no full tables (see Choices) |
| ecc669b | the whole index of git is read into fresh memory: 1.9 ms of page faults on next.js | read it in pieces of 64 KB |
| a3a04a1 | one thread looks at thousands of named files and folders while the others wait, 12 ms on fastapi | share the work from 64 or 128 items on |
| f30e514 | paths of named files are hashed with SipHash, some only for a message that is not shown | a quick hash, and only when needed |
| 9fd2a11 | settings are looked for inside each named file (`a.py/ruff.toml`), 3 of 14 statx per file | start at its folder |

## What is still more than 10% slower, and why

| pair | project | after | reason |
| --- | --- | ---: | --- |
| fmt | vercel/turborepo | 1.41 | 52 files, 4 ms more: rasp's fixed work before and after (own configs, excludes, one look at each file, the check for generated headers) and the index of git, which is read to protect files with a published checksum |
| fmt | vercel/next.js | 1.26 | 2 files, 2.3 ms more: the index of git with 37,179 entries, see the profile |
| fmt | mermaid-js/mermaid | 1.14 | 2 files, 1.3 ms more: the same, 17,342 entries |
| fmt | Textualize/textual | 1.12 | 988 files: work on the main thread before the workers start, and the slower formatting per worker described below |
| fmt | flutter/samples | 1.11 | 1 file, 0.9 ms more: fixed work |
| lint | vercel/turborepo | 1.50 | 52 files, 4.9 ms more: fixed work as for fmt |
| lint | vercel/next.js | 1.20 | 2 files, 1.7 ms more: fixed work |
| spell | nodejs/nodejs.org | 1.93 | Markdown is parsed to decide which typos may be fixed, see the profile |
| spell | date-fns/date-fns | 1.47 | the same |
| spell | XAMPPRocky/tokei | 1.12 | the same |
| lint / oxlint | jestjs/jest | 1.15 | a disturbance: its runs spread from 366 to 556 ms. Repeated alone with 20 runs: 351 against 333 ms, 1.05 |

Single measurements of fmt also had django (1.17, 1.14), celery (1.15, 1.10), fastapi (1.11) and kotlinx.coroutines (1.10) at or above 1.10; pooled they are below. For the first three it is the formatting per worker and the safety checks, for the last one fixed work.

### Profile of the two reasons

`rasp spell` on nodejs.org, share of the time of all threads: 73 to 77% in `markdown::to_mdast` (crate `markdown`: `push_impl`, `subtokenize`, `edit_map`), called by `Page::read` in src/spell/prose.rs. Its result decides which typos may be fixed and is told as the reason when one is left alone, so it cannot be skipped without changing the output. A faster Markdown parser would be a change of its own.

`rasp fmt --check` on next.js with two Python files, instructions on one thread in a build without LTO (43 million, ruff needs 13.5 million in its own release build):

| share | what |
| ---: | --- |
| 43% | `keep::listed::in_project`: the index of git (37,179 entries, 5.7 MB) is read to find lists of checksums that name the file, so that no file with a published checksum is changed |
| 18% | settings of ruff (needed by ruff as well) |
| 16% | `keep::by_itself`: is the file generated or marked as not to be changed |
| 13% | parsing, formatting, printing (ruff's own code) |
| 10% | configs of rasp, arguments, report |

On projects with many files (sqlmodel, 335 files) 83% is ruff's own formatting code and 8% is rasp's work before and after. Per worker the same formatting code needs about 7 to 12% more time than in the published ruff binary. That is the allocator and the compiler's layout of a program five times as large, plus the check for deep nesting and the token checks (1 to 2%). On Django, `broken_layout` (5%) reads each formatted file again before it is taken. These checks stay.

## Instructions

`scripts/bench.py count`, set up like the job "No command gets slower", main 9266c92 against this branch with it merged. Limit 3%, exit code 0.

```
command                     base            head   change
start                    2145377         2145465    +0.0%
check cold              35870596        35879921    +0.0%
check warm              16591203        16593108    +0.0%
fmt cold               359227568       358506753    -0.2%
fmt warm                32292828        32304361    +0.0%
fmt rust                33427602        33450798    +0.1%
lint cold              173160068       173171662    +0.0%
lint warm               58062244        58058173    -0.0%
spell cold             309365968       173495409   -43.9%
spell warm             209056022        75021885   -64.1%
grep                    12138277        12141745    +0.0%
files                   14361256        14342599    -0.1%
loc                     22261238        22260013    -0.0%
lint                   150713547       141922566    -5.8%
lint one                 4353877         4312225    -1.0%
long line              158698017       157744312    -0.6%
python lint cold       573932763       564470057    -1.6%
python lint warm        20313081        20306286    -0.0%
python fmt cold        705098665       689029782    -2.3%
python fmt warm         15549685        15539441    -0.1%
deadcode js            110617592       110193791    -0.4%
deadcode python        112205233       112206585    +0.0%
audit web               16001907        16000875    -0.0%
i18n check              92068593        92074745    +0.0%
schema check            31325537        29560267    -5.6%
run warm                45760360        45764389    +0.0%
plan                    45685674        45677749    -0.0%
ci import               58234908        58244405    +0.0%
doctor                  49613620        49610356    -0.0%
watch                  341908572       341309706    -0.2%
binary bytes           164249960       164432024    +0.1%
```

On next.js, which is not part of that benchmark, `fmt --check` needs 2.3% more instructions than before the index was read in pieces, and 2 ms less time: the instructions replace page faults, which the counter does not see.

## Results stay the same

- 385 outputs (stdout, stderr and exit code of every command with each project's file lists, and the files that fmt writes) on 46 projects: all byte-identical between main 6d95022 and this branch at c72b250, times taken out.
- 264 runs over 33 whole projects without named files (fmt, lint, spell, fmt as JSON; cold and warm): none different. These compared main 6d95022 with this branch at c72b250.
- Against the old main 2a970346e 57 of the 385 outputs differ, only in the line `filesFixed` that main added (#1007) and in durations.

## Choices

- `crates/globset` is a copy of globset 0.4.22 with one difference: `.dfa(false)` for both regex builders. The features of other crates switch on full tables in regex-automata for the whole program, and each pattern of an ignore rule then built one. ripgrep, fd and typos do not have that feature. Published crates cannot carry a patch, so `cargo install` still uses the unpatched crate: same results, slower start. The licence is entered in packaging/licenses, THIRD-PARTY.md and the site's data.
- Python files that are named are no longer looked for with threads. One assertion of tests/refused_threads.rs therefore had to name another case: `python_files_stay_as_they_are_when_no_thread_can_look_for_them` now also names a folder, because with files alone no thread is needed any more and formatting works. A new test covers that.
- In a cold `rasp fmt --check`, a file that is left out both by .raspignore and by `files.exclude` may be told with the other of its two true reasons.
- With 64 named files and more, the folder checks run on the workers that format afterwards. In verbose mode they stay one after the other, so that the log keeps its order.
- Commit messages, code and tests hold no trailers and no comments, as the rules ask. REPORT.md and site/src/data/fixes.json are untouched.

## What is unfinished

The work was stopped on request while the last checks ran. The code is complete; the last commit before this report is a clean merge of main 9266c92 (#1046), which touches src/engine.rs and the walk of `rasp files`. For that merge:

- Done: cargo fmt, all clippy passes, the lints for Windows and macOS, licences, the instruction count above.
- Not finished: `cargo test --workspace` was stopped after 563 of about 745 test programs, 5495 tests passed and none failed until then. The run on c72b250, the state before it, was complete.
- Not repeated: the times, the comparison of the 385 outputs and of the whole projects. They are from c72b250.
- The tests that take permissions away ran as a user that is not root only on 9fd2a11, before the last two merges. A later attempt started old test programs by mistake and does not count. Run at least tests/honest_files.rs once more as such a user.

## Checks

- `cargo fmt --all --check`; clippy for the workspace, for the vendored crates; `scripts/clippy-elsewhere.py`, which lints all targets for Windows and macOS; `scripts/licenses.py --check`: all pass.
- `cargo check --all-targets --target x86_64-pc-windows-msvc` alone stops in the build scripts of stacker, psm and ring, which need the C headers of Windows. clippy-elsewhere.py lints the same targets with a stand-in for the C compiler and passes.
- `cargo test --workspace --no-fail-fast`: 9323 passed, 2 failed, 13 ignored on c72b250 (the two of `oxlint_parity` below); stopped early on the last merge, see above.
- As a user that is not root (on 9fd2a11): honest_files 26 of 26, left_files_fail 51, daemon 32, unchecked_files 37, rust_killed_fix 7 of 7 and 16 other files, all pass; rust_unchecked 68 of 70, see below.
- New tests 30 times each with 8 busy loops on 4 cores: no failure. This was before the last two merges.

## Every test that failed, and why

- `oxlint_parity`: `help` and `help_short`. oxlint from npm runs through Node and prints `Usage: [-c` where the native binary prints `Usage: <bin> [-c`. The native binary cannot be downloaded here.
- `rust_unchecked` as a user that is not root: `a_finding_in_included_documentation_is_shown_with_its_crate` needs a download of lychee (403), `rustup_installs_no_toolchain_unless_asked` calls the toolchain of root. Both pass as root.
- `rust_killed_fix` and `rust_unchecked` failed once as a whole for that user because `cargo` was not in its path. They pass (except the two above) with a toolchain.
- 97 tests of parity with knip, vulture, prettier, oxlint, ruff and ripgrep in an early run, because the tools were missing or had another version. With the pinned versions they pass.
- Tests that send signals, in the first two whole runs: my launcher made its children ignore signals. They pass when started with the default signals.
- `named_files` tests that I first put into the modules of rasp-oxlint did not compile there (its test crates are not part of this repository); they are in tests/oxlint_named_files.rs.
- A loop that ran the new tests of rasp-ruff 30 times failed 30 times because it started a wrong path; repeated with the right one: 0 failures.

## What could not be tried

- Runs on macOS and Windows; only the lints ran for them.
- The published musl binaries, and the native oxlint binary without Node.

## All projects

Milliseconds are medians.

### fmt / ruff format

| project | official ms | before ms | after ms | before | after |
| --- | ---: | ---: | ---: | ---: | ---: |
| vercel/turborepo | 9.6 | 24.8 | 13.5 | 2.58 | 1.41 |
| vercel/next.js | 8.9 | 17.2 | 11.2 | 1.93 | 1.26 |
| mermaid-js/mermaid | 9.4 | 15.7 | 10.8 | 1.67 | 1.14 |
| Textualize/textual | 67.4 | 106.4 | 75.4 | 1.58 | 1.12 |
| flutter/samples | 7.8 | 17.8 | 8.7 | 2.28 | 1.11 |
| celery/celery | 271.8 | 315.3 | 298.9 | 1.16 | 1.10 |
| facebook/react-native | 12.9 | 19.6 | 14.1 | 1.51 | 1.09 |
| scrapy/scrapy | 55.1 | 75.1 | 59.8 | 1.36 | 1.09 |
| fastapi/fastapi | 69.1 | 115.7 | 74.9 | 1.68 | 1.08 |
| django/django | 241.1 | 395.1 | 258.2 | 1.64 | 1.07 |
| Kotlin/kotlinx.coroutines | 8.1 | 11.8 | 8.5 | 1.46 | 1.06 |
| pypa/pip | 59.0 | 77.0 | 62.2 | 1.31 | 1.05 |
| nvbn/thefuck | 60.7 | 76.5 | 63.7 | 1.26 | 1.05 |
| microsoft/markitdown | 26.0 | 34.5 | 27.2 | 1.33 | 1.04 |
| Textualize/rich | 30.0 | 39.0 | 31.3 | 1.30 | 1.04 |
| pytest-dev/pytest | 52.5 | 62.3 | 54.1 | 1.19 | 1.03 |
| mattermost/mattermost-mobile | 8.0 | 11.9 | 8.2 | 1.48 | 1.03 |
| python-poetry/poetry | 45.0 | 61.7 | 46.0 | 1.37 | 1.02 |
| pallets/flask | 16.9 | 22.6 | 17.2 | 1.34 | 1.02 |
| streamlit/streamlit | 170.2 | 236.6 | 173.1 | 1.39 | 1.02 |
| fastapi/sqlmodel | 20.8 | 34.3 | 20.9 | 1.65 | 1.00 |
| encode/starlette | 21.6 | 25.8 | 21.2 | 1.20 | 0.98 |
| helix-editor/helix | 8.3 | 11.7 | 8.1 | 1.42 | 0.98 |
| immich-app/immich | 17.8 | 21.6 | 17.2 | 1.22 | 0.97 |
| psf/black | 255.7 | 256.1 | 241.8 | 1.00 | 0.95 |
| jesseduffield/lazygit | 7.8 | 10.8 | 7.2 | 1.38 | 0.92 |
| XAMPPRocky/tokei | 7.4 | 10.3 | 6.7 | 1.38 | 0.91 |
| psf/requests | 18.2 | 19.9 | 16.2 | 1.09 | 0.89 |
| encode/httpx | 16.7 | 18.9 | 14.7 | 1.13 | 0.88 |

### lint / ruff check

| project | official ms | before ms | after ms | before | after |
| --- | ---: | ---: | ---: | ---: | ---: |
| vercel/turborepo | 9.8 | 24.9 | 14.7 | 2.55 | 1.50 |
| vercel/next.js | 8.8 | 14.2 | 10.5 | 1.62 | 1.20 |
| mermaid-js/mermaid | 9.0 | 12.6 | 9.8 | 1.40 | 1.09 |
| flutter/samples | 8.3 | 16.0 | 8.9 | 1.94 | 1.08 |
| pytest-dev/pytest | 57.1 | 67.5 | 60.1 | 1.18 | 1.05 |
| fastapi/fastapi | 64.5 | 119.2 | 67.1 | 1.85 | 1.04 |
| pypa/pip | 47.2 | 61.7 | 49.0 | 1.31 | 1.04 |
| scrapy/scrapy | 84.4 | 98.3 | 86.4 | 1.16 | 1.02 |
| python-poetry/poetry | 49.0 | 66.2 | 50.1 | 1.35 | 1.02 |
| fastapi/sqlmodel | 20.0 | 33.2 | 20.1 | 1.66 | 1.01 |
| pallets/flask | 16.5 | 19.9 | 16.3 | 1.21 | 0.99 |
| mattermost/mattermost-mobile | 8.3 | 9.9 | 8.2 | 1.20 | 0.98 |
| Kotlin/kotlinx.coroutines | 8.5 | 10.3 | 8.1 | 1.21 | 0.95 |
| streamlit/streamlit | 311.6 | 356.8 | 288.9 | 1.15 | 0.93 |
| XAMPPRocky/tokei | 7.5 | 8.6 | 6.8 | 1.15 | 0.90 |
| facebook/react-native | 14.8 | 18.0 | 13.0 | 1.21 | 0.88 |
| Textualize/textual | 96.9 | 126.0 | 85.0 | 1.30 | 0.88 |
| jesseduffield/lazygit | 7.6 | 8.4 | 6.6 | 1.11 | 0.88 |
| helix-editor/helix | 9.0 | 9.7 | 7.8 | 1.08 | 0.86 |
| immich-app/immich | 16.0 | 16.8 | 13.7 | 1.05 | 0.85 |
| encode/starlette | 18.1 | 19.8 | 15.4 | 1.10 | 0.85 |
| Textualize/rich | 37.2 | 38.5 | 31.3 | 1.03 | 0.84 |
| encode/httpx | 14.8 | 14.7 | 12.1 | 0.99 | 0.82 |
| psf/requests | 15.7 | 15.2 | 12.8 | 0.96 | 0.81 |
| celery/celery | 132.2 | 122.2 | 104.0 | 0.92 | 0.79 |
| django/django | 390.5 | 449.4 | 304.2 | 1.15 | 0.78 |
| microsoft/markitdown | 37.3 | 33.0 | 27.2 | 0.89 | 0.73 |
| nvbn/thefuck | 38.5 | 36.7 | 24.3 | 0.95 | 0.63 |
| psf/black | 541.8 | 142.4 | 122.3 | 0.26 | 0.23 |

### files / fd

| project | official ms | before ms | after ms | before | after |
| --- | ---: | ---: | ---: | ---: | ---: |
| django/django | 13.5 | 12.9 | 13.4 | 0.96 | 0.99 |
| nodejs/nodejs.org | 6.5 | 7.1 | 6.4 | 1.10 | 0.99 |
| date-fns/date-fns | 8.9 | 8.6 | 8.8 | 0.96 | 0.98 |
| mermaid-js/mermaid | 14.7 | 14.1 | 13.8 | 0.96 | 0.94 |
| chartjs/Chart.js | 6.6 | 5.8 | 6.2 | 0.87 | 0.94 |
| vercel/next.js | 54.4 | 60.1 | 50.9 | 1.10 | 0.94 |
| facebook/react-native | 14.0 | 13.7 | 13.0 | 0.98 | 0.93 |
| nestjs/nest | 8.3 | 6.5 | 7.6 | 0.79 | 0.92 |
| facebook/react | 11.0 | 8.9 | 9.9 | 0.81 | 0.90 |
| remix-run/react-router | 6.3 | 5.7 | 5.7 | 0.90 | 0.90 |
| microsoft/markitdown | 4.1 | 3.9 | 3.5 | 0.94 | 0.85 |
| vercel/turborepo | 15.7 | 13.4 | 13.2 | 0.85 | 0.84 |
| drizzle-team/drizzle-orm | 6.5 | 4.4 | 5.4 | 0.68 | 0.83 |
| facebook/docusaurus | 10.1 | 9.5 | 8.3 | 0.94 | 0.83 |
| Kotlin/kotlinx.coroutines | 7.0 | 6.3 | 5.7 | 0.90 | 0.82 |
| streamlit/streamlit | 11.9 | 9.4 | 9.7 | 0.79 | 0.82 |
| flutter/samples | 11.9 | 13.6 | 9.7 | 1.15 | 0.81 |
| pallets/flask | 4.3 | 3.5 | 3.5 | 0.82 | 0.81 |
| fastapi/sqlmodel | 6.1 | 4.4 | 4.9 | 0.71 | 0.80 |
| python-poetry/poetry | 6.1 | 4.9 | 4.8 | 0.81 | 0.80 |
| typeorm/typeorm | 9.9 | 8.7 | 7.9 | 0.88 | 0.80 |
| nvbn/thefuck | 4.4 | 3.8 | 3.5 | 0.86 | 0.79 |
| celery/celery | 6.7 | 5.0 | 5.3 | 0.74 | 0.79 |
| withastro/astro | 13.5 | 12.0 | 10.6 | 0.88 | 0.79 |
| jesseduffield/lazygit | 7.1 | 5.8 | 5.4 | 0.83 | 0.77 |
| fastapi/fastapi | 7.8 | 6.2 | 5.9 | 0.80 | 0.76 |
| jestjs/jest | 9.1 | 7.1 | 6.9 | 0.78 | 0.76 |
| felangel/bloc | 9.1 | 11.0 | 6.9 | 1.21 | 0.75 |
| mattermost/mattermost-mobile | 9.2 | 9.7 | 6.9 | 1.05 | 0.75 |
| shadcn-ui/ui | 9.5 | 8.3 | 7.0 | 0.87 | 0.74 |
| encode/starlette | 4.2 | 3.3 | 3.1 | 0.78 | 0.74 |
| helix-editor/helix | 6.7 | 5.6 | 4.9 | 0.84 | 0.74 |
| hoppscotch/hoppscotch | 8.3 | 6.0 | 6.1 | 0.73 | 0.73 |
| Textualize/textual | 6.9 | 5.6 | 5.1 | 0.81 | 0.73 |
| psf/requests | 4.0 | 3.1 | 2.9 | 0.76 | 0.73 |
| pypa/pip | 6.1 | 4.8 | 4.4 | 0.79 | 0.73 |
| scrapy/scrapy | 6.3 | 4.4 | 4.5 | 0.70 | 0.72 |
| XAMPPRocky/tokei | 4.3 | 3.5 | 3.1 | 0.80 | 0.72 |
| encode/httpx | 4.3 | 3.3 | 3.1 | 0.77 | 0.72 |
| psf/black | 5.7 | 4.4 | 4.1 | 0.78 | 0.71 |
| android/architecture-samples | 5.2 | 3.6 | 3.7 | 0.70 | 0.71 |
| immich-app/immich | 8.9 | 6.7 | 6.2 | 0.75 | 0.69 |
| pytest-dev/pytest | 6.3 | 6.1 | 4.3 | 0.97 | 0.69 |
| nuxt/nuxt | 8.1 | 8.3 | 5.5 | 1.02 | 0.68 |
| serde-rs/serde | 4.8 | 3.4 | 3.2 | 0.72 | 0.68 |
| Textualize/rich | 6.4 | 4.8 | 4.2 | 0.74 | 0.66 |

### grep / ripgrep

| project | official ms | before ms | after ms | before | after |
| --- | ---: | ---: | ---: | ---: | ---: |
| mermaid-js/mermaid | 40.0 | 37.6 | 36.9 | 0.94 | 0.92 |
| streamlit/streamlit | 23.7 | 20.9 | 20.4 | 0.88 | 0.86 |
| facebook/react-native | 25.3 | 21.9 | 21.4 | 0.87 | 0.85 |
| withastro/astro | 20.0 | 16.9 | 16.6 | 0.84 | 0.83 |
| vercel/next.js | 94.7 | 82.0 | 77.5 | 0.87 | 0.82 |
| django/django | 21.0 | 17.6 | 17.2 | 0.84 | 0.82 |
| mattermost/mattermost-mobile | 14.6 | 12.3 | 11.8 | 0.84 | 0.81 |
| shadcn-ui/ui | 16.7 | 14.0 | 13.5 | 0.84 | 0.81 |
| vercel/turborepo | 27.7 | 23.3 | 22.1 | 0.84 | 0.80 |
| fastapi/fastapi | 10.4 | 8.3 | 8.3 | 0.80 | 0.79 |
| facebook/react | 18.3 | 14.8 | 14.5 | 0.81 | 0.79 |
| facebook/docusaurus | 13.9 | 11.0 | 10.8 | 0.79 | 0.77 |
| immich-app/immich | 13.7 | 11.1 | 10.6 | 0.81 | 0.77 |
| jesseduffield/lazygit | 10.4 | 8.3 | 7.9 | 0.79 | 0.75 |
| jestjs/jest | 11.4 | 8.8 | 8.6 | 0.77 | 0.75 |
| Textualize/textual | 8.7 | 6.9 | 6.4 | 0.79 | 0.74 |
| typeorm/typeorm | 13.6 | 10.4 | 10.0 | 0.76 | 0.74 |
| nuxt/nuxt | 9.5 | 7.3 | 7.0 | 0.77 | 0.74 |
| XAMPPRocky/tokei | 3.7 | 2.9 | 2.7 | 0.79 | 0.74 |
| hoppscotch/hoppscotch | 11.0 | 8.2 | 8.1 | 0.75 | 0.74 |
| encode/starlette | 4.0 | 3.1 | 2.9 | 0.77 | 0.73 |
| psf/requests | 5.1 | 4.0 | 3.8 | 0.77 | 0.73 |
| nestjs/nest | 10.2 | 8.0 | 7.4 | 0.79 | 0.73 |
| encode/httpx | 3.9 | 3.1 | 2.8 | 0.78 | 0.72 |
| nodejs/nodejs.org | 8.6 | 6.3 | 6.2 | 0.73 | 0.72 |
| felangel/bloc | 16.4 | 14.0 | 11.6 | 0.86 | 0.71 |
| date-fns/date-fns | 10.3 | 7.2 | 7.2 | 0.70 | 0.70 |
| remix-run/react-router | 7.1 | 5.1 | 4.9 | 0.73 | 0.69 |
| fastapi/sqlmodel | 6.2 | 4.4 | 4.3 | 0.71 | 0.69 |
| helix-editor/helix | 8.0 | 5.7 | 5.5 | 0.72 | 0.69 |
| chartjs/Chart.js | 7.5 | 5.4 | 5.0 | 0.72 | 0.66 |
| pypa/pip | 6.7 | 4.6 | 4.4 | 0.69 | 0.66 |
| python-poetry/poetry | 6.5 | 4.4 | 4.2 | 0.68 | 0.66 |
| android/architecture-samples | 4.1 | 2.8 | 2.7 | 0.70 | 0.65 |
| Kotlin/kotlinx.coroutines | 7.0 | 4.7 | 4.6 | 0.66 | 0.65 |
| drizzle-team/drizzle-orm | 7.5 | 5.3 | 4.9 | 0.70 | 0.65 |
| celery/celery | 6.1 | 4.2 | 4.0 | 0.68 | 0.65 |
| scrapy/scrapy | 6.0 | 4.0 | 3.8 | 0.68 | 0.64 |
| Textualize/rich | 5.7 | 4.1 | 3.6 | 0.72 | 0.63 |
| psf/black | 5.5 | 3.7 | 3.4 | 0.67 | 0.63 |
| microsoft/markitdown | 5.3 | 3.8 | 3.3 | 0.72 | 0.62 |
| flutter/samples | 18.8 | 15.2 | 11.6 | 0.81 | 0.62 |
| pytest-dev/pytest | 6.7 | 5.4 | 4.1 | 0.81 | 0.62 |
| nvbn/thefuck | 5.0 | 3.1 | 3.0 | 0.63 | 0.60 |
| serde-rs/serde | 4.9 | 3.1 | 2.9 | 0.64 | 0.60 |
| pallets/flask | 4.9 | 3.0 | 2.9 | 0.61 | 0.59 |

### lint / oxlint

| project | official ms | before ms | after ms | before | after |
| --- | ---: | ---: | ---: | ---: | ---: |
| jestjs/jest | 378.3 | 446.3 | 436.4 | 1.18 | 1.15 |
| typeorm/typeorm | 170.2 | 374.3 | 180.1 | 2.20 | 1.06 |
| date-fns/date-fns | 57.9 | 117.8 | 54.7 | 2.03 | 0.94 |
| mattermost/mattermost-mobile | 208.6 | 303.4 | 182.1 | 1.45 | 0.87 |
| withastro/astro | 214.9 | 486.7 | 184.6 | 2.27 | 0.86 |
| mermaid-js/mermaid | 375.2 | 560.1 | 320.1 | 1.49 | 0.85 |
| shadcn-ui/ui | 199.5 | 387.0 | 166.1 | 1.94 | 0.83 |
| facebook/react | 102.2 | 128.7 | 83.4 | 1.26 | 0.82 |
| streamlit/streamlit | 155.8 | 152.4 | 118.8 | 0.98 | 0.76 |
| hoppscotch/hoppscotch | 118.5 | 128.6 | 89.3 | 1.09 | 0.75 |
| nestjs/nest | 135.8 | 184.6 | 99.8 | 1.36 | 0.73 |
| nuxt/nuxt | 153.8 | 207.0 | 112.8 | 1.35 | 0.73 |
| facebook/react-native | 93.8 | 138.1 | 66.4 | 1.47 | 0.71 |
| immich-app/immich | 118.7 | 128.1 | 82.0 | 1.08 | 0.69 |
| drizzle-team/drizzle-orm | 94.8 | 85.2 | 65.0 | 0.90 | 0.69 |
| remix-run/react-router | 101.4 | 82.8 | 61.4 | 0.82 | 0.61 |
| facebook/docusaurus | 75.3 | 87.6 | 42.4 | 1.16 | 0.56 |
| chartjs/Chart.js | 66.1 | 53.2 | 33.4 | 0.81 | 0.51 |
| nodejs/nodejs.org | 62.1 | 47.6 | 24.3 | 0.77 | 0.39 |
| django/django | 75.7 | 28.9 | 25.1 | 0.38 | 0.33 |
| felangel/bloc | 43.7 | 17.4 | 10.6 | 0.40 | 0.24 |
| fastapi/sqlmodel | 40.6 | 7.3 | 6.6 | 0.18 | 0.16 |
| XAMPPRocky/tokei | 38.5 | 6.7 | 6.2 | 0.17 | 0.16 |
| helix-editor/helix | 39.3 | 7.4 | 6.3 | 0.19 | 0.16 |
| fastapi/fastapi | 40.3 | 7.4 | 6.3 | 0.18 | 0.16 |
| flutter/samples | 39.9 | 7.1 | 6.0 | 0.18 | 0.15 |
| pypa/pip | 46.2 | 8.2 | 6.9 | 0.18 | 0.15 |
| Textualize/textual | 40.3 | 6.4 | 5.6 | 0.16 | 0.14 |

### spell / typos

| project | official ms | before ms | after ms | before | after |
| --- | ---: | ---: | ---: | ---: | ---: |
| nodejs/nodejs.org | 312.7 | 601.2 | 604.1 | 1.92 | 1.93 |
| date-fns/date-fns | 130.2 | 210.3 | 191.2 | 1.62 | 1.47 |
| XAMPPRocky/tokei | 26.7 | 41.9 | 29.9 | 1.57 | 1.12 |
| vercel/next.js | 394.2 | 366.3 | 345.8 | 0.93 | 0.88 |
| encode/httpx | 36.4 | 46.5 | 31.5 | 1.28 | 0.86 |
| remix-run/react-router | 140.3 | 135.8 | 117.1 | 0.97 | 0.84 |
| nvbn/thefuck | 27.2 | 33.0 | 21.6 | 1.21 | 0.79 |
| flutter/samples | 191.9 | 194.9 | 141.9 | 1.02 | 0.74 |
| Textualize/rich | 72.2 | 65.3 | 52.5 | 0.90 | 0.73 |
| mermaid-js/mermaid | 2760.2 | 1997.9 | 1989.2 | 0.72 | 0.72 |
| psf/black | 79.1 | 72.2 | 55.2 | 0.91 | 0.70 |
| serde-rs/serde | 32.0 | 33.9 | 22.2 | 1.06 | 0.69 |
| android/architecture-samples | 23.4 | 79.6 | 15.5 | 3.40 | 0.66 |
| fastapi/sqlmodel | 31.8 | 31.8 | 20.9 | 1.00 | 0.66 |
| Kotlin/kotlinx.coroutines | 100.3 | 117.8 | 65.7 | 1.17 | 0.66 |
| immich-app/immich | 443.4 | 303.3 | 283.9 | 0.68 | 0.64 |
| pallets/flask | 34.0 | 32.1 | 21.2 | 0.95 | 0.62 |
| helix-editor/helix | 141.2 | 129.7 | 87.6 | 0.92 | 0.62 |
| facebook/docusaurus | 279.6 | 185.7 | 171.5 | 0.66 | 0.61 |
| fastapi/fastapi | 90.3 | 68.9 | 54.8 | 0.76 | 0.61 |
| chartjs/Chart.js | 80.1 | 67.3 | 48.1 | 0.84 | 0.60 |
| typeorm/typeorm | 147.1 | 94.8 | 88.2 | 0.64 | 0.60 |
| encode/starlette | 35.9 | 32.8 | 21.2 | 0.91 | 0.59 |
| python-poetry/poetry | 67.0 | 50.6 | 39.1 | 0.76 | 0.58 |
| facebook/react | 431.6 | 269.8 | 250.4 | 0.63 | 0.58 |
| drizzle-team/drizzle-orm | 173.2 | 122.0 | 100.3 | 0.70 | 0.58 |
| microsoft/markitdown | 71.3 | 52.1 | 40.7 | 0.73 | 0.57 |
| scrapy/scrapy | 98.3 | 70.8 | 54.2 | 0.72 | 0.55 |
| pypa/pip | 125.4 | 83.3 | 68.2 | 0.66 | 0.54 |
| pytest-dev/pytest | 112.8 | 80.3 | 60.2 | 0.71 | 0.53 |
| jestjs/jest | 181.7 | 112.2 | 95.2 | 0.62 | 0.52 |
| hoppscotch/hoppscotch | 231.1 | 146.7 | 120.8 | 0.63 | 0.52 |
| withastro/astro | 240.2 | 141.3 | 123.3 | 0.59 | 0.51 |
| vercel/turborepo | 457.3 | 243.5 | 230.6 | 0.53 | 0.50 |
| nuxt/nuxt | 200.0 | 114.0 | 100.4 | 0.57 | 0.50 |
| streamlit/streamlit | 519.7 | 278.1 | 260.1 | 0.54 | 0.50 |
| django/django | 595.9 | 318.5 | 296.9 | 0.53 | 0.50 |
| celery/celery | 137.8 | 84.7 | 68.5 | 0.62 | 0.50 |
| nestjs/nest | 156.7 | 99.2 | 75.6 | 0.63 | 0.48 |
| Textualize/textual | 334.8 | 173.0 | 157.9 | 0.52 | 0.47 |
| shadcn-ui/ui | 409.1 | 199.8 | 190.3 | 0.49 | 0.47 |
| mattermost/mattermost-mobile | 598.1 | 260.0 | 234.8 | 0.43 | 0.39 |
| psf/requests | 88.0 | 43.0 | 34.5 | 0.49 | 0.39 |
| jesseduffield/lazygit | 331.5 | 131.8 | 115.5 | 0.40 | 0.35 |
| facebook/react-native | 2758.8 | 380.4 | 357.5 | 0.14 | 0.13 |
| felangel/bloc | 6965.2 | 184.9 | 154.8 | 0.03 | 0.02 |

### loc / tokei

| project | official ms | before ms | after ms | before | after |
| --- | ---: | ---: | ---: | ---: | ---: |
| XAMPPRocky/tokei | 4.6 | 4.0 | 3.5 | 0.87 | 0.78 |
| encode/httpx | 6.0 | 5.0 | 4.6 | 0.84 | 0.77 |
| android/architecture-samples | 4.4 | 3.5 | 3.3 | 0.79 | 0.74 |
| serde-rs/serde | 7.1 | 5.6 | 5.1 | 0.79 | 0.71 |
| nvbn/thefuck | 6.3 | 4.6 | 4.4 | 0.73 | 0.70 |
| pallets/flask | 7.4 | 5.2 | 4.9 | 0.70 | 0.67 |
| encode/starlette | 7.0 | 4.4 | 4.1 | 0.62 | 0.59 |
| jesseduffield/lazygit | 34.4 | 20.2 | 19.8 | 0.59 | 0.57 |
| vercel/turborepo | 143.0 | 80.8 | 80.5 | 0.56 | 0.56 |
| helix-editor/helix | 25.8 | 14.8 | 14.3 | 0.57 | 0.56 |
| immich-app/immich | 60.9 | 34.2 | 33.6 | 0.56 | 0.55 |
| pytest-dev/pytest | 23.3 | 13.1 | 12.6 | 0.56 | 0.54 |
| facebook/react | 76.8 | 41.6 | 41.0 | 0.54 | 0.53 |
| nodejs/nodejs.org | 24.0 | 13.3 | 12.7 | 0.56 | 0.53 |
| microsoft/markitdown | 12.9 | 7.5 | 6.8 | 0.58 | 0.53 |
| nestjs/nest | 41.0 | 20.2 | 20.9 | 0.49 | 0.51 |
| jestjs/jest | 33.5 | 17.0 | 16.7 | 0.51 | 0.50 |
| chartjs/Chart.js | 17.0 | 8.9 | 8.4 | 0.53 | 0.50 |
| mermaid-js/mermaid | 158.0 | 78.5 | 77.7 | 0.50 | 0.49 |
| hoppscotch/hoppscotch | 47.4 | 24.4 | 23.3 | 0.52 | 0.49 |
| celery/celery | 19.1 | 9.7 | 9.4 | 0.51 | 0.49 |
| facebook/docusaurus | 40.4 | 20.4 | 19.7 | 0.50 | 0.49 |
| Kotlin/kotlinx.coroutines | 16.6 | 8.4 | 8.0 | 0.51 | 0.48 |
| psf/requests | 11.3 | 5.8 | 5.4 | 0.52 | 0.48 |
| vercel/next.js | 367.1 | 180.9 | 175.5 | 0.49 | 0.48 |
| scrapy/scrapy | 20.8 | 10.1 | 9.6 | 0.49 | 0.46 |
| withastro/astro | 72.0 | 34.8 | 33.1 | 0.48 | 0.46 |
| flutter/samples | 36.8 | 21.1 | 16.7 | 0.57 | 0.45 |
| shadcn-ui/ui | 103.1 | 44.1 | 46.6 | 0.43 | 0.45 |
| python-poetry/poetry | 20.3 | 9.4 | 9.1 | 0.46 | 0.45 |
| Textualize/rich | 15.7 | 7.6 | 7.1 | 0.48 | 0.45 |
| mattermost/mattermost-mobile | 68.6 | 30.9 | 30.5 | 0.45 | 0.44 |
| django/django | 112.8 | 47.1 | 46.3 | 0.42 | 0.41 |
| typeorm/typeorm | 60.2 | 24.7 | 24.7 | 0.41 | 0.41 |
| drizzle-team/drizzle-orm | 33.6 | 13.8 | 13.5 | 0.41 | 0.40 |
| fastapi/fastapi | 45.1 | 17.9 | 17.9 | 0.40 | 0.40 |
| date-fns/date-fns | 31.6 | 12.5 | 12.2 | 0.40 | 0.39 |
| nuxt/nuxt | 56.3 | 22.4 | 21.6 | 0.40 | 0.38 |
| pypa/pip | 31.2 | 12.5 | 11.8 | 0.40 | 0.38 |
| remix-run/react-router | 37.1 | 15.3 | 13.7 | 0.41 | 0.37 |
| facebook/react-native | 131.1 | 47.0 | 46.5 | 0.36 | 0.35 |
| psf/black | 27.5 | 9.1 | 8.8 | 0.33 | 0.32 |
| fastapi/sqlmodel | 21.9 | 7.4 | 6.9 | 0.34 | 0.32 |
| felangel/bloc | 46.3 | 17.9 | 14.5 | 0.39 | 0.31 |
| streamlit/streamlit | 117.0 | 37.2 | 33.9 | 0.32 | 0.29 |
| Textualize/textual | 64.9 | 18.1 | 17.8 | 0.28 | 0.27 |

FIX READY 5fe05174c1e99b5e506d892ae806c4c186164315
