Can 0.1.11 go out? Yes, 31e4abe9 (`release-0.1.11`, 18:03 IST) can go out as soon as a full run of CI is green for it; the run on df2431b0 was red in one unit test only, which 31e4abe9 repairs, and its tests on Linux, macOS and Windows, "No command gets slower" and the coverage were still going when I wrote this.

# A stranger tries 0.1.11 (R11)

## The list, tried with df2431b0 itself (built by me, 12:18 UTC)

My builds are without link-time optimization and with opt-level 1 for the main crate, 0.1.10 is the published program. So my times are on the slow side, and instruction counts between the two say nothing; the limit of 3 % is for CI to judge.

| Point                                                                                                                 | 0.1.10                     | 93b3b12e       | df2431b0               |
| --------------------------------------------------------------------------------------------------------------------- | -------------------------- | -------------- | ---------------------- |
| 8 text that names `<style>` hides a script (Vue, Astro)                                                               | reported                   | reported       | reported               |
| 9 component script below two scripts with `src`, script below `lang="TS"`, `data-lang` before `lang`, `debugger; ---` | silent                     | reported       | reported               |
| 32 script below structured data in Svelte                                                                             | false error                | **silent**     | reported, **repaired** |
| 28 four hook runs at once with unstaged edits, 20 tries                                                               | 19 lose edits              | 0              | 0                      |
| 10 `rasp plan`, tidy Nx, 200 / 500 libraries                                                                          | 0.26 / 0.55 s              | 2.0 / 8.3 s    | 0.43 / 1.5 s           |
| 20 `rasp plan`, 200 libraries in one circle                                                                           | 0.24 s                     | 18.3 s         | 2.3 s                  |
| 37 `rasp plan`, Cargo, 500 / 1,000 crates                                                                             | 0.50 / 0.75 s              | 2.2 / 10 s     | 0.38 / 0.79 s          |
| 41 first run of empty tasks, Nx 200 / Cargo 500                                                                       | 0.3 / 3.5 s                | 12.4 / 16.8 s  | 4.2 / 6.7 s            |
| 41 the same, all cached                                                                                               | 0.09 / 0.24 s              | 1.3 / 0.8 s    | 0.41 / 0.38 s          |
| 33 lint step over a page with one line of 1 MB                                                                        | 0.1 s, 26 MB               | more than 40 s | 4.1 s, 103 MB          |
| 132 real packages, cached in the second run                                                                           | 8 of the 8 that I compared | 130            | 130                    |

The two that are not cached: react-native, because its settings name `/tmp` and something there always changes (point 19, **still there**), and react-native-skia, whose Package.swift computes a path; rasp says so.

Formatter: 6,194 files of the public corpus (every 15th, all languages) come out byte for byte as with 0.1.10, and a second run changes nothing. That was tried with 46b0a772 plus the commit for point 38; df2431b0 differs from it in the formatter by one line that only changes the order of two reads.

## The cached tasks that are still wrong, by kind

Table of 136 random projects and 8,877 observations (run with 93b3b12e; what came later changes the time of the far folders, not what they hold, as far as I know). 0.1.10: 1,583 wrong, now 87. Of these, 35 come from a `build.rs` that reads a file nobody declares, which rasp cannot know. The other 52 are below. I built each kind again by hand with the frozen code: every one is real, and in every one the line with `inputs` in the rasp.toml of the package makes the task run again.

| Where  | Kind                                                      | Number | Small example (package `app`)                                                         | What helps today                                             |
| ------ | --------------------------------------------------------- | ------ | ------------------------------------------------------------------------------------- | ------------------------------------------------------------ |
| git    | Gradle, a script named with `$rootDir`                    | 4      | `app/build.gradle`: `apply from: "$rootDir/gradle-common/x.gradle"`, x.gradle changes | `inputs = ["**", "../gradle-common/**"]`                     |
| git    | `rust-toolchain.toml` above a crate without `[workspace]` | 3      | `rust-toolchain.toml` beside `app/`, its channel changes                              | `inputs = ["**", "../rust-toolchain.toml"]`                  |
| no git | the same `rust-toolchain.toml`                            | 4      | as above                                                                              | as above                                                     |
| no git | .NET, files above the project                             | 20     | `Directory.Build.props` or `nuget.config` beside `app/`                               | `inputs = ["**", "../Directory.Build.props"]`, or `git init` |
| no git | Gradle, settings and version catalog above                | 12     | `gradle/libs.versions.toml` beside `app/`                                             | `inputs = ["**", "../gradle/**"]`, or `git init`             |
| no git | Cargo, `[patch]` at the top                               | 6      | `pt = { path = "third/pt" }` in the top Cargo.toml, `third/pt` changes                | `inputs = ["**", "../third/**"]`, or `git init`              |
| no git | npm and Bun, `overrides` at the top                       | 3      | `"ov": "file:./vendor/ov"` in the top package.json, `vendor/ov` changes               | `inputs = ["**", "../vendor/**"]`, or `git init`             |

The last four kinds (41) have one cause: rasp.toml lies in the package and there is no `.git`, so rasp does not look above the package. Tried: with `.git` all four are right. That is the case of a Docker build without `.git` and of a source archive. 0.1.10 is wrong in all seven rows too (tried), nothing here is new. First for 0.2.0: look above without `.git` too (41), then `$rootDir` (4), then `rust-toolchain.toml` (7).

Kinds that my random projects do not hold or hold rarely, each found by hand and also wrong in 0.1.10: a package that is first read in part and then named in full by another (F7), `extends` of a tsconfig package that only the root package.json names, `project(":core")` given in `subprojects {}` of the root build file, `${lib}` in the artifactId of Maven, an alias used only in .scss, an alias that begins with a colon.

## What I changed

- Two repairs of the time and one for scripts below structured data are in the release already (points 10, 20, 32, 37), so are the two places for clippy. The repair of point 37 (the Cargo.toml at the top is read once) has no test of its own, only my measurements.
- Point 38, one commit on this branch on top of 31e4abe9, **not in the release**, for 0.2.0 or earlier: `deadcode --fix --allow-remove-files` deleted files in use when knip.ts holds a spread, a call, an import or a `push`. Now rasp names the setting, removes nothing and ends with exit code 2; a spread of a list in the same file is read. Proof: the 2 new tests in tests/deadcode_knip_settings.rs fail with the frozen code and pass with the commit, all other tests of tests/deadcode_*.rs pass. Clippy with `-D warnings` is clean for the program and this test.

## The tests

31e4abe9 differs from df2431b0 by one line above a unit test, so the program is the same.

- All 801 test programs of tests/ that I could build, against the finished program of df2431b0: 4,863 tests passed, 86 failed, crash_proof did not end in its time. No failure is a fault of the release, as far as I could find the cause:
  - the program of a release build has no places to pause or crash on purpose (`RASP_PAUSE_SAVES`, `RASP_CRASH_ON`, `RASP_DOCTOR_INDEX_URL` are for debug builds): audit_fix, audit_pages, cache_honest, crash_proof, doctor_packs, doctor_url_packs, edited_meanwhile, edited_meanwhile_projects, few_open_files, fuzz_crashes, lsp, stopped_swaps. **The tests in these files that need such a place say nothing in my run, CI has to show them**;
  - `rasp` was not on the PATH or my program had another name: ci_hooks, ci_record, docs_examples, hooks, hooks_migrate_pre_commit, skills, watch and others. All of them pass with the right name and PATH. audit_remeasure failed while much ran at once and passed in a second run;
  - my own Cargo.toml and Cargo.lock: dependencies, globset_builds_no_tables, kotlin_built_in. ripgrep 14.1 instead of a newer one: grep_parity. One download of shellcheck that failed in my container: tool_downloads.
  - Three files do not build outside of the workspace: growth, dart_parity, kept_files_lists.
- tests/honest_files.rs as root and as a user that is not root: 28 of 28 pass each time.
- CI, "Format and lint" on df2431b0: both clippy jobs, `cargo fmt` and the lint for Windows and macOS are green. In the build without the optional languages 1,374 of 1,375 unit tests pass; the one is the test that 31e4abe9 repairs. The steps behind it did not run there; four of the five scripts in Python pass here, the tests of `eval` were not finished after 40 s, the CSS parser I did not run.

## What I did not run

- `cargo test --workspace --no-fail-fast` as such, so the unit tests inside of the crates with all languages.
- The check for Windows and scripts/bench.py. At 09070229a the job "No command gets slower" was red with +3.2 % for `run` warm. Look at that job first.
- A release build with full link-time optimization.

## Still open

- Point 19: a system folder such as `/tmp` or `/usr` named in a manifest is read whole. react-native is never cached, `/usr` in a Podfile or csproj had not ended after 8 s.
- Large workspaces are slower than with 0.1.10 (table above). npm, 1,000 packages: `plan` of one task 0.9 s against 0.02 s. npm, 2,000 packages: plan 9.6 s, 62 MB against 6.8 s, 47 MB (both measured with an earlier build).
- Never cached, though they could be: `includeBuild(System.getenv(..))`, an undefined property in .NET, links in a circle.
- A task can run again without need when .DS_Store, editor or build files change in a far folder: 163 of 3,674 observations in git, 54 before.
- Point 38 until the commit is taken; points 34 and 39 below.
- Point 9, two forms next to it are silent, as in 0.1.10: a script that has `lang="TS"` in capitals itself (Vue), and a third script with code in Svelte, such as `<script>` inside of `<svelte:head>` below the module script and the script of the component. So do not write "every script" in the notes.
- Old: notes of PHP imports may stand at another import after sorting.

## What the release notes should say

- Tasks run again when a folder that a manifest names elsewhere changes. The first run after the update therefore runs more, and very large workspaces plan slower.
- When rasp cannot work out which folder a manifest names, the task is not cached and rasp says why. react-native itself is such a case.
- Outside of git rasp does not look above the folder of rasp.toml: name such files in `inputs`.
- `deadcode --fix --allow-remove-files` does not understand computed lists in knip.ts: look at what it reports before you let it remove files.

## History: earlier states

The patches that are named below are in the release now, or are the commit on this branch. Numbers of points stay as they were given.

### The three questions, final numbers at 93b3b12e

**1. Does `rasp fmt` still lose or change anything?** Practically no. Against 0.1.10, all languages:

| Style           | Files            | Changed | Different from 0.1.10 | Second run changes |
| --------------- | ---------------- | ------- | --------------------- | ------------------ |
| default         | 38,909           | 26,281  | 13                    | 0                  |
| biome.json `{}` | 18,860 web files | 11,263  | 3                     | 0                  |
| .prettierrc     | 18,860 web files | 16,826  | 9                     | 0                  |

No file of a public project comes out differently. The differences are repairs seen in the test files of rasp itself (`{:then}`, test tables, `static const`, Javadoc), 3 SQL templates whose dialect depends on the files beside them, and 2 config files that had another name in the older run. A comment at a random place between two tokens: 19,842 + 9,600 + 14,607 variants, never gone, the second run changes nothing; in Biome style 32 differ, 30 were looked at, in 29 of them 0.1.10 lost the comment. Left are point 22 (the type of a `declare` property, only Biome style, as in 0.1.10) and point 34 (exit code).

**2. Is a cached task ever wrong, and is the cache still used?** Random projects (136, with 2,044 changes and 8,877 observations), compared with what each task really reads:

|                                                          | 0.1.10              | 93b3b12e    |
| -------------------------------------------------------- | ------------------- | ----------- |
| wrongly cached, in git, dependency written in a manifest | 1,125 of 2,600      | 7           |
| wrongly cached, outside of git                           | 409                 | 45          |
| runs again without need, in git                          | 54 of 3,674 (1.5 %) | 163 (4.4 %) |
| a second run of a real package is cached                 | 132 of 132          | 130 of 132  |

60 more projects against `--force` in a copy: 949 comparisons, none different. So it is far more right than 0.1.10, and still reused; the price is time (points 10, 37, 41).

**3. Is anything green although it is broken, or does a fix lose something?** Better than 0.1.10 everywhere except point 32, for which the patch is there. 3,207 public components with a planted `debugger` in 5 forms: 0 missed, 0 damaged. Comments in JavaScript and TypeScript with all fixes on: 18,311 files, none lost (0.1.10: thousands). Still open and old: points 23, 24, 25, 26, 17 and 38.

### 604da5e5 with the three patches (built by me, 11:51 UTC)

| Point                                               | 0.1.10        | 93b3b12e       | now                               |
| --------------------------------------------------- | ------------- | -------------- | --------------------------------- |
| 10 `rasp plan`, tidy Nx, 200 / 500 libraries        | 0.26 / 0.55 s | 2.0 / 8.3 s    | 0.45 / 1.7 s                      |
| 20 tangled, 200 libraries in one circle             | 0.24 s        | 18.3 s         | 2.5 s                             |
| 37 `rasp plan`, Cargo, 500 / 1,000 crates           | 0.50 / 0.75 s | 2.2 / 10 s     | 0.37 / 0.80 s                     |
| 41 first run with empty tasks, tidy 200 / Cargo 500 | 0.3 / 3.5 s   | 12.4 / 16.8 s  | 4.7 / 6.4 s                       |
| 41 the same, all cached                             | 0.09 / 0.24 s | 1.3 / 0.8 s    | 0.48 / 0.33 s                     |
| 32 script below structured data                     | false error   | silent         | `debugger` reported, **repaired** |
| 33 page with one line of 1 MB                       | 0.1 s, 26 MB  | more than 40 s | 3.8 s, 99 MB                      |
| 19 `/tmp` in settings.gradle.kts                    | cached        | never cached   | never cached, **still there**     |

All 27 tests of the three files tests/pipeline_far*.rs pass against this program.

Point 38 is now a patch too: The commit on this branch, on top of the other ones. It is being built and is not proven yet.

### The frozen code, built and tried (12:05 UTC)

Program of 64de31d2 (the same code as 3f8dd1408) with the two patches for the time, as in 46b0a772, and the patch for point 38 on top:

- `rasp plan`: tidy Nx 200 / 500 libraries 0.41 / 1.66 s, tangled 200 libraries 2.5 s, Cargo 500 / 1,000 crates 0.38 / 0.62 s.
- Points 8, 9 and 32: `debugger` is reported in all 3 files tried.
- 10 tries of four hook runs at once with unstaged edits: no edit lost.
- 132 real packages: 130 cached in the second run, the other two are react-native (`/tmp`, point 19) and react-native-skia.
- Formatter: 6,194 files of the public corpus (every 15th, all languages) come out exactly as with 0.1.10, and a second run changes nothing.
- Point 38: The commit on this branch, **not in the release**. Its 2 new tests fail on the frozen code and pass with it, all other tests of tests/deadcode_*.rs pass too. With a spread, a call, an import or a `push` in knip.ts, `--fix` names the setting, removes nothing and ends with exit code 2. Take it into 0.1.11 or the next one; without it the notes should warn.

### Checks on the frozen release (85f50f2d, then 46b0a772)

Its code is byte for byte 3f8dd1408 with my two patches for the time, only pages of the docs came after that.

- `cargo fmt --all --check`: clean.
- The job "rasp checks itself" (`rasp fmt --check`): two pages of the docs were red at 85f50f2d, clean at 46b0a772.
- Clippy for `rasp-oxc-*` and rasp-oxlint, as in CI: clean.
- Clippy for the other crates with all targets, as in CI: **red in two places**, tests/pipeline_far_edges.rs:211 (`format_collect`, in the test of my own patch, my mistake) and src/fmt/biome/kept.rs:181 (`mixed_read_write_in_expression`).
- `patches/clippy-on-the-frozen-release.patch` repairs both, `git am` on 46b0a772. Without it the clippy job of CI ends red. With it both jobs are clean (run by me with the same commands at 12:03 UTC). I may only push to my own two branches, so it is a patch and not the branch wip-after-the-freeze.
- `rasp lint` on the repository: 95 errors and 181 warnings in test files, the same numbers as 0.1.10.

### State 93b3b12e (built by me, 11:28 UTC), in the order that READ-FIRST.md asks for

| Point                                                                            | 0.1.10              | 93b3b12e                                                                                                                   |
| -------------------------------------------------------------------------------- | ------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| 8 text that names `<style>` hides a script, 3 files                              | 3 reported          | 3 reported, **repaired**, but see 32                                                                                       |
| 9 third script of Svelte, second script below `lang="TS"`, fence `debugger; ---` | silent              | all 3 reported, **repaired**, but see 32                                                                                   |
| 10 and 20 `rasp plan`, tidy Nx repository with 200 libraries                     | 0.36 s              | 2.0 s, **still there**                                                                                                     |
| 19 `projectDir = file("/tmp")`                                                   | cached              | never cached, **still there**                                                                                              |
| the real packages that were not cached any more                                  | 8 of 8 cached       | 6 of 8 cached; react-native (`/tmp`) and react-native-skia (a path in Package.swift that is computed, it says why) are not |
| 28 four hook runs at once with unstaged edits, 20 tries                          | 19 tries lose edits | **0 of 20 lose edits, repaired**                                                                                           |

**32. New in 93b3b12e, likely in real projects: loud became silent.** Structured data in the head of a Svelte component hides the script of the component:

```
<svelte:head>
  {@html `<script type="application/ld+json">${JSON.stringify(a)}<\/script>`}
</svelte:head>
<script>
  debugger
</script>
```

0.1.10 and 06164c93 end with a (false) parse error, 93b3b12e says "no problems", exit code 0. A script that holds data is passed over up to the next real `</script>`, and that is the one of the component. Repair: in svelte.rs, vue.rs and astro.rs, where `holds_data(content)` is passed over, go on directly behind the opening tag when the text that would be passed over holds `<script`. Done in `patches/scripts-below-structured-data.patch` (`git am` on 604da5e5): 4 new tests, 3 of them fail without it, 43 tests of the loader pass; 3,207 public components give exactly the same sections as before. Proven with the loader compiled alone, the program with it is not built yet.

33. The page of 1 MB in one line with 5,000 `../` links: `rasp run` of a lint step had not ended after 40 s with 93b3b12e (0.1.10: 0.1 s, 26 MB). 604da5e5 holds a repair, it is being built.

34. Small: a type with only a comment in a union (`tsx`, @react-navigation/core 7.25.3, src/types.tsx line 975) is left as it is with Biome style, as in 0.1.10, but `rasp fmt` now ends with exit code 2 instead of 0. The message says that the comment would be lost, Biome would double it.
35. `lint --fix` on 7,807 Python files of 26 public projects with 06164c93: 3,532 changed, all still compile. `except ImportError: import json` becomes `pass`; the official ruff 0.17.8 and 0.1.10 do the same.
36. Real packages, second run, with 93b3b12e: 130 of 132 cached, the other two are react-native and react-native-skia.

37. **Worse than 0.1.10, serious.** Time in a Cargo workspace whose crates stand in `[workspace.dependencies]`: `rasp plan` needs with 500 crates 0.35 s before and 2.2 s now, with 1,000 crates 1.5 to 2.0 s and 10 s, with 2,000 crates it had not ended after 45 s. `crates_above` in src/workspaces/far/above.rs parses the Cargo.toml at the top again for every crate. Keep the parsed table. fd851899 of the far folders does that (`table` in once.rs). Or `patches/cargo-table-once.patch`, on top of the first patch: it is being built.
38. Old gap, deletes files in use: `deadcode --fix --allow-remove-files` with a knip.ts or knip.js whose lists hold a spread, `map`, an import or `push`: `entry: ["src/index.js", ...jobs]` loses `jobs` without a word and deletes `jobs/*.js`. `to_json` in src/deadcode/js/parse.rs drops what it cannot evaluate. It should refuse to remove files then.
39. Wrongly cached, low: an alias of tsconfig that begins with a colon (`":s/*"`), because `after_quotes` in names.rs leaves such names out (0.1.10 is wrong there too).
40. For whoever joins the far folders: fd851899 resolves every target of an alias at once (`Aliases::of`), so the support of a star inside of a path (`"@x/*": ["../*/src"]`, `follow_stars`) of 604da5e5 is lost when its version is taken whole. tests/pipeline_far_edges.rs, `a_name_with_a_star_inside_of_its_path_counts`, shows it. This and the wrong cached of the wide alias speak for the fallback: 604da5e5 with my patch, and from fd851899 only the system folders, the doubts from above and the remembered Cargo.toml.

41. **Worse than 0.1.10: a real run, not only the plan.** Each task of a run works out its key anew, and the memory of far folders is emptied after each finished task (`hashes.clear()` in `complete`, then `far.forget()` in `node_key`). `rasp run build` with tasks that do nothing:

|                                        | 0.1.10 | 93b3b12e | 604da5e5 with the patch for aliases |
| -------------------------------------- | ------ | -------- | ----------------------------------- |
| tidy Nx, 200 libraries, first run      | 0.3 s  | 12.4 s   | 4.0 s                               |
| the same, all cached                   | 0.09 s | 1.3 s    | 0.35 s                              |
| Cargo workspace, 500 crates, first run | 3.5 s  | 16.8 s   | 15.3 s                              |
| the same, all cached                   | 0.24 s | 0.8 s    | 1.1 s                               |

That is 20 to 25 ms more for each task of a first run, beside tasks that take seconds themselves. I would let it go out with a sentence in the notes, but not the 62 ms per task and the cubic growth without the patch. 42. The long line of point 33: with 604da5e5 4.0 s and 100 MB (0.1.10: 0.1 s and 26 MB). No longer endless; a page of this kind is rare.

clippy at 604da5e5 is red in four places (my patches add none). The second clippy job of CI stops at crates/rasp-oxc-linter/src/loader/partial_loader/mod.rs:219, `to_ascii_lowercase` is a disallowed method there (use cow_to_ascii_lowercase). Three are in src/fmt/biome/kept.rs: line 189 `line_after` (similar_names), line 177 unsequenced read of `at` in the condition of the loop (mixed_read_write_in_expression), line 241 `wanted: Vec<Comment>` is not consumed (needless_pass_by_value).

### State 06164c93 (built by me, 11:00 UTC)

| Point                                                                                                                        | 0.1.10                             | 06164c93                                                           |
| ---------------------------------------------------------------------------------------------------------------------------- | ---------------------------------- | ------------------------------------------------------------------ |
| 1 .NET property and SolutionDir                                                                                              | cached                             | cached, repaired                                                   |
| Expo and Flutter settings, nested Swift fixture, two members of one name                                                     | cached                             | cached, repaired                                                   |
| 2 broken member above a task with `cwd`                                                                                      | cached                             | never cached, still there (f1b66c32 of the far folders repairs it) |
| 7 CMake with a variable of find_package                                                                                      | cached                             | never cached, says why, acceptable                                 |
| 8 text that names `<style>` or `<textarea>` hides a script                                                                   | reports `debugger` in 3 of 3 files | reports it in 1 of 3, **still there**. `<svg><title>` is repaired  |
| 9 third script of a Svelte file, `lang="TS"`, Astro fence `debugger; ---`                                                    | silent                             | silent, old gap                                                    |
| 10 `rasp plan` in an Nx repository, 100 / 200 / 500 libraries                                                                | 0.10 s / 0.14 s / 0.34 s           | 1.95 s / 18.3 s / not ended after 25 s, **still there**            |
| 10 the same in a tidy Nx repository (domains of 25 libraries in layers, each library imports 4), 200 / 500 / 1,000 libraries | 0.36 s / 0.36 s / 0.62 s           | 2.3 s / 8.3 s / not ended after 15 s, **still there**              |
| `rasp run` of ONE task in a repository of 200 tangled libraries                                                              | 0.01 s CPU                         | 1.7 s CPU                                                          |
| 19 react-native, `/tmp` in settings.gradle.kts                                                                               | cached, 0.4 s                      | never cached, 3.9 s                                                |
| 132 real packages of npm, pub, crates.io, PyPI and others, second run                                                        | 132 cached                         | 130 cached: all but react-native and react-native-skia             |
| time of that second run, mean                                                                                                | 267 ms                             | 409 ms (other work ran beside it)                                  |

Cause of point 10, seen in samples of the stack and in strace: (a) `follow_aliases` in src/workspaces/far/mod.rs asks the disk for the real path of every alias target, for every reached folder, before it asks whether the alias is used at all; (b) `use_alias` lists the folders above each target again each time; (c) `Beyond::of` in src/pipeline/mod.rs compares each place as a path in a sorted set. My repair is `patches/soon-with-shared-aliases.patch` (`git am`, fits on 604da5e5): only used aliases are looked up, each target once. Its test needs 8.2 s with 06164c93 (limit 5 s) and so fails without it. **Proven at 11:44 UTC** with the program of 604da5e5 and the patch: all 27 tests of tests/pipeline_far.rs, pipeline_far_edges.rs and pipeline_far_folders.rs pass, the new one among them.

| `rasp plan`, second call             | 0.1.10 | 06164c93 and 93b3b12e | with the patch |
| ------------------------------------ | ------ | --------------------- | -------------- |
| tidy Nx repository, 200 libraries    | 0.26 s | 2.0 to 2.3 s          | 0.37 s         |
| tidy, 500 libraries                  | 0.55 s | 8.3 s                 | 1.55 s         |
| tangled, 200 libraries in one circle | 0.24 s | 18.3 s                | 2.5 s          |

### Findings

Proven with the program of 10:05 (9ce5f3a1), the same projects are cached with 0.1.10 (beside the nine points of READ-FIRST.md on `wip-far-folders-in-0-1-11`, which I do not repeat):

1. .NET, a property that is known too late (src/workspaces/far/manifests.rs, `dot_net`): for a task at the top, `App/App.csproj` is read before `Directory.Build.props`, because files come in the order of their names. `$(LibDir)/Lib.csproj` is then unknown, raises doubt, and the task is never cached. The same for `$(SolutionDir)`.
2. A workspace above a task with `cwd` that cannot be understood (src/workspaces/far/above.rs, `workspace_above`), for instance one broken package.json in another member: the task is never cached any more. In 0.1.10 it was.
3. Links behind links (src/pipeline/cache.rs, `below_links`): every link that is found behind a linked folder is now followed too, without a limit. A linked folder that holds a link to a large folder outside is walked whole.

Seen with 0.1.10, and the code is the same in 0e8ef11b with the repairs of 10:05 (both are also in READ-FIRST.md of `wip-right-answers-in-0-1-11`, here with one more input each):

4. `extend-exclude = 'pb2.py'` of Black with `x_pb2.py`, `'data/cases'` with `tests/data/cases/a.py`, `'/gen/out/'` with `a/gen/out/a.py`: `config migrate --remove-sources` says imported and removes the table, then `rasp fmt` rewrites the file that Black left out (src/migrate/python.rs, `exclude_glob`).
5. Astro: `--- <p>a</p>` and `debugger; ---` as the closing fence hide the whole block from lint, exit code 0. The compiler of Astro takes all of these.

6. A package that is a git submodule of its own (`packages/a/.git`) inside an npm workspace: a task in it stays cached after a change in the workspace package that it uses. The search for the workspace ends at the first folder with `.git` (src/pipeline/graph.rs, `place`; src/workspaces/far/mod.rs, `top`). Old gap, 0.1.10 does the same. Small; name it in the docs or search further up.
7. CMake, `add_subdirectory(${FOO_ROOT}/../src build)` with a variable of find_package: never cached, 0.1.10 caches it. It says why. Acceptable.

Scripts of components at 8c8cee37 of `wip-all-repairs-of-0-1-11`:

8. **Worse than 0.1.10, must be repaired.** Text that only names `<style>`, `<title>` or `<textarea>` above a script hides the script, as soon as a real element of that name closes below it. Lint then says "no problems":
   `printf '<template>\n<code>{{ "<style>" }}</code>\n</template>\n<script>\ndebugger\n</script>\n<style>a{}</style>\n' > a.vue; rasp lint`. 0.1.10 finds no-debugger. In Astro `{`<style>`}` or `<svg><title>a</title>` does the same. Cause: `length_before_a_script` in crates/rasp-oxc-linter/src/loader/partial_loader/mod.rs looks for `<script` in the tag, but not in the text that it passes over. When that text holds `<script`, step over the tag alone.
9. Old gaps, silent in 0.1.10 and now, so the sentence "every script of a Vue, Svelte or Astro file is linted" is not true yet:
   - .vue: `<script lang="coffee">` or `lang="TS"` ends the search, the `<script setup>` below it is not read either (vue.rs, `SourceType::from_extension(lang) else return None`).
   - .vue: `data-lang="x"` before `lang="ts"` is taken for the language (`content.find("lang")`).
   - .vue and .svelte: only two scripts are read. `<svelte:head><script src=a></script><script async src=b></script></svelte:head><script>debugger</script>`: the script of the component is the third and is never read.
   - .astro: `debugger; ---`, `--- text`, `---{a}` and a block on one line.

Cached tasks, proven with the program of 10:05 (far folders at 9ce5f3a1); the newer state is tried as soon as it is built:

10. **Worse than 0.1.10, serious.** Time in a repository of the Nx kind: 500 libraries, one tsconfig.base.json with 500 `paths` that each library extends, three imports each. `rasp plan` had not ended after 40 s, 0.1.10 needs 0.43 s. `follow_aliases` walks and reads every reached folder again for each package. (Points 8 and 9 of READ-FIRST.md there; the number shows that it cannot go out without the repair.)
11. Old gap, small: a folder is first read as a package of the workspace without the member nested in it, then a manifest names it in full (`"include": ["../b/**/*.ts"]` with a member in `b/inner/c`, or `path` of `[lib]` in Cargo.toml). A change in `b/inner/c` stays cached. `Beyond::of` in src/pipeline/mod.rs passes over the second place because the folder is in `seen`; compare the folder together with what is left out.
12. Old gap, medium: `"extends": "@repo/tsconfig/base.json"` when only the package.json at the top names `@repo/tsconfig`: a change in packages/tsconfig/base.json stays cached. Fine when the package itself names it.
13. Old gap, medium: Gradle, `subprojects { dependencies { implementation(project(":core")) } }` in the build file at the top, or in a plugin of build-logic: a change in core stays cached.
14. Old gap, outside of git only: patches, overrides, `[patch]` of Cargo, Directory.Build.props and Gradle settings above the folder do not count.
15. Old gaps, rare: a Maven artifact named by a property, `baseUrl: "../.."` with a plain import, `package.workspace` of Cargo, vendored sources by source replacement, rust-toolchain.toml and .editorconfig above.
16. Runs too often, small: an import of `@o/s2` counts as a use of `@o/s`.

Lint and migrations, both old gaps of 0.1.10:

17. Medium, green although files are no longer read: `config migrate` writes the exclude of Black to `extend-exclude` of ruff, which also turns off lint there (and the exclude of Flake8 turns off fmt). `[tool.black] extend-exclude = '/snapshots/'` with `import os` in snapshots/a.py: lint reports F401 before the move and nothing after it. It belongs to `[tool.ruff.format] exclude` and `[tool.ruff.lint] exclude`.
18. Rare: `import/no-duplicates --fix` with both imports on one line at the end of the block of an Astro file pulls the closing fence onto the line of the import: `import {x} from './foo'; ---`. The block is then not read any more.

Formatter, 92,909 public files: with `biome.json` `{}` the 45,441 web files come out the same as with 0.1.10, and a second run changes nothing. Two old faults, practically never seen: `<b>< /* c */ u/></b>` is written as `</* c */ u />` (only with Biome style), and `import source, { a } from "m"` is refused there although it is valid.

19. **Worse than 0.1.10, found in a real project.** A system folder that a manifest names is read whole and counts in the key. The package react-native itself has `project(":packages").projectDir = file(System.getProperty("java.io.tmpdir", "/tmp"))` in settings.gradle.kts. rasp takes `/tmp` as a folder that the package is built from, hashes all of it (3.3 s instead of 1.0 s) and never hits, because something in /tmp always changes: `! b is not cached: files it reads changed during the run (env-manager.log)`. Small form: `include(":a")` and `project(":a").projectDir = file("/tmp")`. In the newer state (1a624463) `seen_beside` takes every text with a `/` in a far manifest, so `include_directories(/usr/include)` or `-L/usr/lib` in a far CMakeLists.txt or Package.swift would read these folders too (still to be proven). An absolute path should count only inside of the repository, or beside it, never `/`, `/tmp`, `/usr`, `/opt`, `/etc`, `/var`, the folder for temporary files and the home folder itself.

Real projects as a count of hits: 130 packages from npm, pub.dev, PyPI and crates.io, each a repository of its own with one task at the top, run twice. 0.1.10 keeps all. The program of 10:05 keeps 123. It never caches the template of Expo, @shopify/react-native-skia (Package.swift), react-native-fs (.csproj), async-storage, react-native-camera and react-native-video (`.vcxproj` of Windows with a property such as `$(ReactNativeWindowsDir)`), and react-native (point 19).

20. Number 10 measured further: 100 libraries 0.05 s with 0.1.10 and 5.9 s of processor time now, 200 libraries 0.09 s and 17.8 s, 500 libraries 0.4 s and more than 40 s. Even a plan for one task grows with the square: 1.3 s with 100, 5.9 s with 200.
21. Old gap, medium: Gradle, `apply from: "$rootDir/gradle-common/x.gradle"` in a subproject, the usual way to write it: a change of that file stays cached. The report of the far folders names it as not seen. `$rootDir` should lead to the folder of the settings file.
22. Old fault, only with Biome style, loses code: a comment `biome-ignore format` inside a member of a class that has no value: `declare x /* biome-ignore format: k */: number;` becomes `declare x /* biome-ignore format: k */;`. The type is gone, the property is `any`. The same with `abstract`. The check of comments passes because the comment is there. Rare, such comments stand above a member.
23. Old gap, green although broken: a broken rasp.toml in a folder below (`printf '[lint\n' > web/rasp.toml`): `rasp lint` from the top says "no problems", exit code 0, without a word. `check` and `fmt` end with 2.
24. Old gap: `lint --staged` and `check --staged` read the file on disk. A staged `debugger;` that is corrected on disk but not added again gives "no problems", and the commit holds it. `rasp hooks` puts the unstaged edits aside and is right.
25. Old gap, small: `check` leaves out a broken .oxlintrc.json without a word, exit code 0, `lint` ends with 2. With an unresolved merge `--staged` says "no file was checked", exit code 0.
26. Old gap, small: .pre-commit-config.yaml is removed although `fail_fast`, `default_language_version`, `verbose`, `log_file` and `require_serial` were dropped, and nothing says so.
27. Old fault, rare: `jest/prefer-spy-on` with --fix-suggestions writes code that cannot be read when a comment follows a dot: `foo[bar] = jest.fn()./* c */mockReturnValue(1)` becomes `.mockImplementation()/mockReturnValue(1)`. `oxc/only-used-in-recursion` with --fix-dangerously does the same to `function Test({a /* c */, b})`.

28. Old gap, the most serious old one: several hook runs at once (4 x `rasp hooks run pre-commit`) with staged and unstaged edits of the same 5 files. The unstaged edits are lost in 19 of 20 tries with 0.1.10 and in 17 of 20 with 06164c93. 7fca1ffc is the repair, it is in 93b3b12e and will be tried there.
29. Needless reruns, 136 projects with 3,674 observations in git: 54 with 0.1.10, 163 with 06164c93 (1.5 % and 4.4 %): .DS_Store, swap files and `x~` in far folders, `bin` and `obj` there, patches and overrides of the whole workspace. Wrongly cached in the same projects: 1,125 of 2,600 with 0.1.10, 7 with 06164c93 (`$rootDir` of Gradle, rust-toolchain.toml above).
30. Very rare: the sign U+200B between two tokens of JavaScript vanishes in Biome style.
31. Windows only, by reading: `leads_out` in src/workspaces/far/manifests.rs does not know `C:\x` and `C:/x`, so an own manifest with only such a path is passed over.

Real manifests, a second count: 223 public projects with 1,866 tasks, 16 never cached (the same projects as above, and four that were cut out of a larger repository).

Finished. The final state is the branch stranger-tries-0-1-11 (f07addbda). This branch can be deleted; GitHub refused that to me with 403.
