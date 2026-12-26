# SPD: no command slower than the program it replaces

Draft, work in progress. Base: origin/main 0f781589a (numbers "before" were measured with 2a970346e).

## Before (cold, medians of 20 runs, time of rasp / time of the official tool)

| pair | projects | median | more than 10% slower |
| --- | ---: | ---: | ---: |
| fmt / ruff format | 29 | 1.298 | 27 |
| lint / ruff check | 29 | 1.097 | 14 |
| files / fd | 46 | 0.801 | 2 |
| grep / ripgrep | 46 | 0.745 | 0 |
| loc / tokei | 46 | 0.493 | 0 |
| lint / oxlint | 28 | 1.235 | 15 |
| spell / typos | 25 | 0.820 | 6 |

## Reasons found with the profiler

- fmt and lint with named Python files: about 25 readlink and 18 statx for each file on the main thread, where ruff makes 0 and 5.
- fmt and lint with named Python files: ten threads are started only to look for files that were already named.
