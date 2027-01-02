The repair for 0.2.0 is done: three commits on 0b1a0b578, last one ab8588d3092815af8adc737f9f8d67ce2fc329f3. The whole suite still has to run on it. For 0.1.11: take patches/pipeline_far_during-for-0-1-11.rs (five tests, all pass with 0b1a0b578, clean for clippy and fmt; the version in d80fda739 has two places that clippy refuses, `named` and `create_dir`), not the newest tests/pipeline_far_during.rs: its sixth test needs the repair and fails with 0b1a0b578.

# State of 15:02 UTC, answers to READ-FIRST-9.md

The three cases are one row each in `a_key_after_the_run_does_not_depend_on_what_ends_together_with_it` (tests/pipeline_far_during.rs), four rounds each:

| case | 0b1a0b578 | 3e8d441c | now |
|---|---|---|---|
| 1. tasks of the top folder without inputs | right | not kept, 2 of 4 | right |
| 2. a folder that git ignores, own and far | not kept, 4 of 4 | **stale, 4 of 4** | right |
| 3. a fmt step and a command, folder with a link | not kept, 4 of 4 | not kept, 4 of 4 | right |

**0.1.11 has a part of this**: with 0b1a0b578 the tasks of cases 2 and 3 run every time ("files it reads changed during the run"). Never stale, but never cached. Older than the batch.

## Who reads and writes what under which key

`hashes`, key `Hashed`, which now has a field `reading`:

| reader and writer | reading | expects |
|---|---|---|
| own folder, packages of the workspace, far folder that is a guess, project of a step | Folder | files that git does not ignore. Names of manifests are added when a reader needs them and the writer did not list them |
| far folder that a manifest names | FolderWithIgnored | the same, all files when git ignores every one |
| kinds of files around a step (around.rs) | KindsAround | the hash of these kinds only, no list |
| `shared_by_packages` | SharedByPackages | the hash of the lock files and manifests at the top |

Before, all four had the same key when folder and patterns were equal. An entry for empty inputs is written only as SharedByPackages.

Memory of far folders, key (folder, workspace, list). The list is `OfTheFolder`, `WithIgnored`, `WithoutOtherPackages` or `Walked` (the last two for `--affected`). A look without a list is never stored. `used` in once.rs has a third part in its key, the two lists of aliases INT found.

Random test: I put a task without inputs, a fmt step and an ignored folder into `many-writers.py` of INT. 50 and 60 runs: 0 wrong with this state. It found 0 wrong with 3e8d441c as well, so it does not reach these faults and proves nothing about them. The table test above does.

## The two faults of cbca8ce25

- Below /opt, /run, /var and so on: only the folders themselves are left out, not what lies in them. `change-below-opt.sh`: "cached" before, runs now. Only /usr without /usr/local, /etc, /bin, /lib, /System, /nix, /dev, /proc, /sys, /boot count as the system with everything in them. A path far from the repository counts by its content now and does not stop the cache any more. Tests: `only_what_all_share_is_left_out` and `a_path_from_the_root_that_is_far_from_the_repository_counts_by_its_content`.
- Key depends on the package before: `a_key_does_not_depend_on_the_package_that_was_looked_at_before`, red before. With `key-depends-on-others.sh` q is cached, and runs again after the change in t.

## Speed against 0.1.10, 4 processors, quick build

| packages | first run | one change |
|---|---|---|
| 100 flat | +0.118 s | +0.036 s |
| 20 in a circle, 80 in a chain | +0.220 s | +0.270 s |
| circle of 100 | +0.323 s | +0.362 s |
| chain of 100 | +0.208 s | +0.273 s |

# No command gets slower, ab8588d30 against 1d51d125d (0.1.10)

`python3 scripts/bench.py count --limit 3`, exit 0:

```
command                     base            head   change
start                    2217745         2217973    +0.0%
check cold              36090396        36096077    +0.0%
check warm              17033060        17031858    -0.0%
fmt cold               360102012       360988650    +0.2%
fmt warm                28566231        28577080    +0.0%
fmt rust                34761866        34776921    +0.0%
lint cold              179150322       181522834    +1.3%
lint warm               58808664        60238049    +2.4%
spell cold             175532984       175466995    -0.0%
spell warm              76821172        76831659    +0.0%
grep                    12183289        12182337    -0.0%
files                   14492937        14449797    -0.3%
loc                     22915311        22914782    -0.0%
lint                   146725334       147138272    +0.3%
lint one                 4519499         4526888    +0.2%
long line              158738205       158738064    -0.0%
python lint cold       546367889       548435972    +0.4%
python lint warm        18000093        18005868    +0.0%
python fmt cold        690745936       691314897    +0.1%
python fmt warm         15957612        15963130    +0.0%
deadcode js            100436050       100460545    +0.0%
deadcode python         25268824        25266329    -0.0%
audit web               16112459        16113939    +0.0%
i18n check              90732789        90720573    -0.0%
schema check            26377980        26377932    -0.0%
run warm                34716871        35294137    +1.7%
plan                    37297938        37864268    +1.5%
ci import               59549939        59571943    +0.0%
doctor                  50661732        50874917    +0.4%
watch                  284575592       286582027    +0.7%
binary bytes           184186904       184953536    +0.4%
exit 0
```

# Earlier today, for 0.1.11

Missing for 0.1.11: b9d301f06 (trial) does not pass clippy, in three places: `create_dir` in tests/pipeline_outputs.rs (seen on that commit), `named` beside `names` in tests/pipeline_far_during.rs (seen on that commit) and `execute` in src/pipeline/mod.rs, 122 lines of 120 (seen on my branch, where the function has the same text). patches/clippy-for-0-1-11.patch repairs all three on top of b9d301f06 and changes nothing else: `cargo clippy --all-targets -- -D warnings` and `cargo fmt --all --check` are clean with it. Take the newer tests/pipeline_far_during.rs from this branch: in bb48b5b3 the test "writes while the folders are looked at again" was never seen red, now it is. 3e8d441c passes all four. The older file also has a name that clippy refuses in `with_many_folders` (`named` beside `names`).

# State of 14:27 UTC, for 3e8d441c (READ-FIRST-7.md)

## 1. Correctness in one run: 3e8d441c passes, and each clearing is needed

`tests/pipeline_far_during.rs`, four tests, run against programs built from 3e8d441c:

| program | result |
|---|---|
| 3e8d441c | 4 of 4 pass |
| without `hashes.clear()` in `complete_all` | 3 fail: "ends together with the one that changed its file", "starts right after others sees what a running one writes", "writes while the folders are looked at again" |
| without `far.forget()` in `complete_all` | 1 fails, with all eight of its cases (file changed, new, deleted, folder made, package.json and tsconfig.json of the same length and time, link moved, file behind a link) "cached" although it had to run |

In bb48b5b3 the test "writes while the folders are looked at again" passed in all three programs: with 150 folders the look for the batch reads everything again and hides the missing clearing. It now runs with 1 folder too, and its reader waits 30 ms. Without `hashes.clear()` it fails, so each of the four is red for one of the two clearings.

## 2. Speed, number first

Run 53307783356, one change: flat 150 +0.136 s, 5+45 0.232 s, 20+80 0.779 s, circle of 100 1.456 s. Flat is in the target, the last two are above 0.5 s.
Here (4 processors, quick build, 3e8d441c first): glob patterns compiled once and no second `own_key` from the same hashes: 20+80 0.550 to 0.453 s, 100 0.979 to 0.836 s. `patches/small-steps-on-3e8d441c.patch` has both and a third step: look up the names of a folder among the aliases and not each alias among the names.

The jobs "Tests of the small repair" failed in 4 tests only because clang-tidy, knip and mago are not installed there.

## 3. Bench case

`patches/bench-many-packages.patch` (for main after the tag): "many plan" and "many changed" in scripts/bench.py. 0.1.10 against 3e8d441c with the first two steps: plan 87 M to 159 M instructions, changed 28 M to 4,591 M with one thread.

## Branches

My task allows me to push only `far-folders-in-0-1-11` and its wip. So `many-packages-0-1-11` and `bench-many-packages` are not pushed by me: take the commits from my branch and the patch from here.

# Older: speed of 0b1a0b578

Speed of 0.1.11: 0b1a0b578 is below 3 % in the whole list (most: +2.4 %), but lint cold of Django 5.1 is +5.5 % and run cold of rxjs 7.8.1 +3.3 %. patches/speed-of-0-1-11.patch brings them to +2.7 % and +2.1 %, tested

# State of 13:18 UTC, not finished

0b1a0b578 against 1d51d125d (0.1.10), both built with the settings of the job "No command gets slower":
`python3 scripts/bench.py count --base <1d51d125d> --head <0b1a0b578> --limit 3 --jobs 4`

```
command                     base            head   change
start                    2217745         2217985    +0.0%
check cold              35776492        35769934    -0.0%
check warm              16710847        16714421    +0.0%
fmt cold               359473761       360346481    +0.2%
fmt warm                28275531        28320798    +0.2%
fmt rust                34699852        34274272    -1.2%
lint cold              178794359       182560179    +2.1%
lint warm               58797611        60233943    +2.4%
spell cold             175483678       175541407    +0.0%
spell warm              76828368        76829275    +0.0%
grep                    12183644        12183042    -0.0%
files                   14465545        14501423    +0.2%
loc                     22915151        22914775    -0.0%
lint                   146391033       148203296    +1.2%
lint one                 4509515         4514026    +0.1%
long line              158695940       158731615    +0.0%
python lint cold       546011584       559153758    +2.4%
python lint warm        18000220        18006733    +0.0%
python fmt cold        690413934       691167721    +0.1%
python fmt warm         15929662        15934156    +0.0%
deadcode js            100493691       100430770    -0.1%
deadcode python         25266944        25264792    -0.0%
audit web               16106086        16113255    +0.0%
i18n check              90726681        90719621    -0.0%
schema check            26377106        26377792    +0.0%
run warm                34720425        35316841    +1.7%
plan                    37311151        37891891    +1.6%
ci import               59516603        59527810    +0.0%
doctor                  50658460        50873802    +0.4%
watch                  266107396       268990488    +1.1%
binary bytes           184186904       184850248    +0.4%
```

None is above 2.5 %. `watch` gives another number in every run (+2.6 % before, +1.1 % now): its own noise is about 1.5 %.

Same bytes: 2,310 real Python files of Django 5.1 and sympy 1.13.3, 1,102 of them with a pair of marks put around imports (`# region`, `[START `, `--8<--`, `tag::`, `###{`), in the others some imports put out of order. `rasp lint --fix` of df2431b0a and of 0b1a0b578 writes the same bytes into all of them (1,532 files changed) and prints the same findings.

Real projects (`instructions` of scripts/bench.py, 1d51d125d against 0b1a0b578; tasks of my own, `true` with `cache = true`, one for each folder):

```
python (Django 5.1) 3680 files
  lint cold      2103095547     2218222590   +5.5%
  lint warm       110037520      110408861   +0.3%
  fmt cold       2463499536     2442630157   -0.8%
  run cold       3709802260     3714175901   +0.1%
  run warm       2095074831     2095990946   +0.0%
  plan           2913786924     2914680581   +0.0%
  watch          4267564661     4387147735   +2.8%
js and ts (rxjs 7.8.1) 261 files
  lint cold        87898100       88232305   +0.4%
  lint warm        87890521       88226909   +0.4%
  fmt cold        360551787      362330631   +0.5%
  run cold        106995743      110490117   +3.3%
  run warm         62875240       63445587   +0.9%
  plan             91862301       92407294   +0.6%
  watch           194617979      192643299   -1.0%
mixed (bokeh 3.6.0) 1284 files
  lint cold      2697430469     2739938694   +1.6%
  lint warm      2134232854     2144434814   +0.5%
  fmt cold       3785846507     3789058903   +0.1%
  run cold       3312983358     3316351001   +0.1%
  run warm       1967153775     1968553661   +0.1%
  plan           3282655880     3283079767   +0.0%
  watch          5191908681     5221245186   +0.6%
```

`patches/speed-of-0-1-11.patch` is for 0b1a0b578 (git am), two commits:

1. crates/rasp-ruff/src/careful.rs: `has_marked_parts` looked at every line of every Python file before it was known whether any fix reaches out of a part (73 of the 110 million more on Django). Now it is asked only when a fix needs the answer. lint cold of Django 2,145,012,718 -> 2,203,146,925, +2.7 %.
2. src/workspaces/far/mod.rs: after each finished task the manifests are read again, because the task may have changed them, and they were parsed again as well. Now the parsed form is kept as long as the text is the same. run cold of rxjs 107,022,782 -> 109,293,514, +2.1 %.

With the patch: the same bytes and the same findings of `rasp lint --fix` in the 2,310 files as with df2431b0a. Passed with its release binary: python_fix_keeps_imports 12, check_fix_* 47, lint_fix_* 23, lint_python_* 25, ruff_parity 7, journeys 25, pipeline_far 12, pipeline_far_edges 5, pipeline_far_folders 10, pipeline_inputs 43, pipeline_outputs 3, pipeline_upstream 8, workspace_graph 7, workspaces 16.
The list of the job with the patch, exit code 0:

```
command                     base            head   change
start                    2217745         2220250    +0.1%
check cold              36081606        36105915    +0.1%
check warm              17025803        17030399    +0.0%
fmt cold               360057445       360968742    +0.3%
fmt warm                28543931        28568840    +0.1%
fmt rust                34313201        34362490    +0.1%
lint cold              179118159       181470579    +1.3%
lint warm               58794639        60222776    +2.4%
spell cold             175465374       175515808    +0.0%
spell warm              76821449        76830457    +0.0%
grep                    12182498        12184363    +0.0%
files                   14493485        14489383    -0.0%
loc                     22915197        22917081    +0.0%
lint                   146681241       147100940    +0.3%
lint one                 4509052         4519780    +0.2%
long line              158699555       158756973    +0.0%
python lint cold       546320773       548365460    +0.4%
python lint warm        18001716        18008052    +0.0%
python fmt cold        690895048       691240836    +0.1%
python fmt warm         15958047        15965540    +0.0%
deadcode js            100445143       100421365    -0.0%
deadcode python         25271640        25271108    -0.0%
audit web               16113747        16115613    +0.0%
i18n check              90718416        90721332    +0.0%
schema check            26377430        26378321    +0.0%
run warm                34719914        35287403    +1.6%
plan                    37310904        37864444    +1.5%
ci import               59549734        59560282    +0.0%
doctor                  50661092        50872716    +0.4%
watch                  264294259       265472413    +0.4%
binary bytes           184186904       184854208    +0.4%
```

For 0.2.0 the three commits (far folders, parsed manifests kept, marked parts) lie on top of 0b1a0b578; they are merged into this branch and are being tested.

Without the patch, at 0b1a0b578, the same tests of the Python fixes pass as well.

Found beside it: with 100 packages that share aliases and that all reach each other, the first run is slow: 7.8 s here, 0.4 s with 0.1.10. The code of 0.1.11 has the same cause: after every finished task the far folders are read again.
