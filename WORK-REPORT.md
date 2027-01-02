Speed of 0.1.11: run warm +1.8 %, plan +1.5 % (first number, not yet the exact pair, see below)

# State of 12:24 UTC, not finished

Measured: 46b0a772 with the two patches of `patches/` (884b18a1 here) against 26a947d66, built with the settings of the job "No command gets slower":
`python3 scripts/bench.py count --base <26a947d66> --head <884b18a1> --limit 3 --jobs 2 --only "run warm" --only plan`

| command | base | head | change |
|---|---:|---:|---:|
| run warm | 34,721,347 | 35,332,474 | +1.8 % |
| plan | 37,311,609 | 37,888,286 | +1.5 % |
| binary bytes | 184,214,400 | 184,840,848 | +0.3 % |

Not exact in two points: the head holds my two patches and lacks the two lines for clippy of df2431b0a, and the base is the commit that this branch starts from, not 1d51d125d. Both exact builds run now; their number replaces this one.
Both are below 2.5 %, so no repair of the speed is needed by this number.

Found beside it: with 100 packages that share aliases and that all reach each other, the first run is slow: 7.8 s here, 0.4 s with 0.1.10. The code of 0.1.11 has the same cause: after every finished task the far folders are read again.
