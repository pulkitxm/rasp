Speed of 0.1.11: run warm +1.8 %, plan +1.6 %. But python lint cold +31.0 %, lint +14.5 %, lint cold +13.0 %: the job will fail

# State of 12:45 UTC, not finished

df2431b0a against 1d51d125d (0.1.10), both built with the settings of the job "No command gets slower":
`python3 scripts/bench.py count --base <1d51d125d> --head <df2431b0a> --limit 3 --jobs 3 --only "run warm" --only plan`

| command | base | head | change |
|---|---:|---:|---:|
| run warm | 34,719,335 | 35,331,969 | +1.8 % |
| plan | 37,309,497 | 37,889,491 | +1.6 % |
| binary bytes | 184,186,904 | 184,833,456 | +0.4 % |

Both are below 2.5 %: no repair of the speed is needed. All commands, the same pair, `scripts/bench.py count --limit 3 --jobs 3`, exit code 1:

```
command                     base            head   change
start                    2217745         2220220    +0.1%
check cold              35747185        35747059    -0.0%
check warm              16694469        16701127    +0.0%
fmt cold               359452934       360391572    +0.3%
fmt warm                28285227        28289825    +0.0%
fmt rust                34236827        34718662    +1.4%
lint cold              178804799       202030059   +13.0%
lint warm               58804450        60269825    +2.5%
spell cold             175476285       175517198    +0.0%
spell warm              76839773        76840327    +0.0%
grep                    12183274        12185827    +0.0%
files                   14450580        14483127    +0.2%
loc                     22915197        22917406    +0.0%
lint                   146376283       167613327   +14.5%
lint one                 4516994         4525880    +0.2%
long line              158716799       158741094    +0.0%
python lint cold       546198580       715378398   +31.0%
python lint warm        18000220        18007350    +0.0%
python fmt cold        690486966       691133010    +0.1%
python fmt warm         15918514        15927149    +0.1%
deadcode js            100453437       100456755    +0.0%
deadcode python         25268340        25270336    +0.0%
audit web               16114573        16117329    +0.0%
i18n check              90723103        90717662    -0.0%
schema check            26376711        26379791    +0.0%
run warm                34716879        35333043    +1.8%
plan                    37309637        37895782    +1.6%
ci import               59515174        59518270    +0.0%
doctor                  50651032        50873809    +0.4%
watch                  255713758       262418112    +2.6%
binary bytes           184186904       184833456    +0.4%
lint cold needs 13.0% more instructions, the limit is 3%
lint needs 14.5% more instructions, the limit is 3%
python lint cold needs 31.0% more instructions, the limit is 3%
```

Cause: `loads_in_another_order` in crates/rasp-ruff/src/careful.rs calls `moves_a_part`, and that parses every Python file a second time, also when no import has to be sorted (52 of the 56 million more instructions in a project of 300 Python files). The far folders add nothing: a build of this branch has +0.0 % in all three.
`patches/speed-of-0-1-11.patch` on top of df2431b0a parses only when there is a fix of the imports and a comment that can open or end a part. The result is the same by reasoning: without such a comment there is one part, without a fix the question is not asked. Not built and not measured yet.

Found beside it: with 100 packages that share aliases and that all reach each other, the first run is slow: 7.8 s here, 0.4 s with 0.1.10. The code of 0.1.11 has the same cause: after every finished task the far folders are read again.
