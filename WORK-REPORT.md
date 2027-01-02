Speed of 0.1.11: run warm +1.8 %, plan +1.6 %

# State of 12:45 UTC, not finished

df2431b0a against 1d51d125d (0.1.10), both built with the settings of the job "No command gets slower":
`python3 scripts/bench.py count --base <1d51d125d> --head <df2431b0a> --limit 3 --jobs 3 --only "run warm" --only plan`

| command | base | head | change |
|---|---:|---:|---:|
| run warm | 34,719,335 | 35,331,969 | +1.8 % |
| plan | 37,309,497 | 37,889,491 | +1.6 % |
| binary bytes | 184,186,904 | 184,833,456 | +0.4 % |

Both are below 2.5 %: no repair of the speed is needed. All other commands are being counted now.

Found beside it: with 100 packages that share aliases and that all reach each other, the first run is slow: 7.8 s here, 0.4 s with 0.1.10. The code of 0.1.11 has the same cause: after every finished task the far folders are read again.
