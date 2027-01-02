Speed of 0.1.11: run warm +1.7 %, plan +1.6 % (df2431b0a against 26a947d66; the base 1d51d125d is still being built)

# State of 12:34 UTC, not finished

`python3 scripts/bench.py count --base <26a947d66> --head <df2431b0a> --limit 3 --jobs 3 --only "run warm" --only plan`, both built with the settings of the job "No command gets slower":

| command | base | head | change |
|---|---:|---:|---:|
| run warm | 34,721,635 | 35,322,441 | +1.7 % |
| plan | 37,310,754 | 37,897,591 | +1.6 % |
| binary bytes | 184,214,400 | 184,833,456 | +0.3 % |

Both are below 2.5 %, so no repair of the speed is needed. Only the base is not exact yet: 26a947d66 is the commit that this branch starts from.

Found beside it: with 100 packages that share aliases and that all reach each other, the first run is slow: 7.8 s here, 0.4 s with 0.1.10. The code of 0.1.11 has the same cause: after every finished task the far folders are read again.
