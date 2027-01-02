Real projects, 0b1a0b578: lint cold of Django 5.1 +5.5 %, run cold of rxjs 7.8.1 +3.3 %, all else below 3 %. Patch for lint is being built
Speed of 0.1.11 at 0b1a0b578: every command is below 3 %, exit code 0. Largest: lint warm +2.4 %, python lint cold +2.4 %, lint cold +2.1 %, run warm +1.7 %, plan +1.6 %. watch +1.1 %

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

None is above 2.5 %, so there is no patch. `watch` gives another number in every run (+2.6 % before, +1.1 % now): its own noise is about 1.5 %.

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
```

lint cold of Django: 73 of the 110 million more come from `has_marked_parts`, which looks at every line of every file before it is known whether any fix reaches out of a part; 23 million from `has_types`. The patch asks for the marks only when a fix needs the answer.

run cold of rxjs: 8 files `tsconfig*.json` are parsed again for each of the 8 tasks. On this branch this is repaired (the text is read each time, the parsed form is kept while the text is the same); being measured.

Tests of the Python fixes at 0b1a0b578, with its release binary: python_fix_keeps_imports 12, check_fix_lost 23, check_fix_reviewed 14, check_fix_values 5, check_fix_spaces 4, check_fix_hostile 1, lint_fix_option 4, lint_fix_counts 11, lint_fix_report 3, lint_fix_scope 5, lint_python_findings 12, lint_python_recall 13, ruff_parity 7, lint_mixed 10, python_excludes 10, kept_by_every_writer 5, unsaved_fixes 3, honest_reports 29, check_cli 14: all pass.

Found beside it: with 100 packages that share aliases and that all reach each other, the first run is slow: 7.8 s here, 0.4 s with 0.1.10. The code of 0.1.11 has the same cause: after every finished task the far folders are read again.
