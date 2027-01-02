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

Still to come: the tests of the Python fixes at 0b1a0b578, and three real projects (Django 5.1, rxjs 7.8.1, bokeh 3.6.0).

Found beside it: with 100 packages that share aliases and that all reach each other, the first run is slow: 7.8 s here, 0.4 s with 0.1.10. The code of 0.1.11 has the same cause: after every finished task the far folders are read again.
