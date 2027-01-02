# Speed and size for 0.2.0

The base is one-settings-file-and-more-rules at 5a9b02bf. Its measured programs were built from 07a0b04b, two commits earlier, which differs only in one formatter template and two test files. 0.1.9 and 0.1.10 were built here like the base; 0.1.9 was also measured as the published program.

In short: nothing is more than 1 percent slower than 0.1.9 any more, a cold rasp check needs 9 percent and rasp ci import 22 percent fewer instructions than the base, lint of a large Ruby project takes a third less time, and the release program is 7.8 percent smaller on glibc and 2.3 percent on musl. All results are the same bytes.

## What was wrong and what changed

One commit per step; each message holds what was wrong and its share of the cost. In short:

- check: files are read without zeroing the buffer first, rule levels are looked up by hash, JSON is parsed once for its two rules, the patterns of secrets are built only when one of their marks occurs, the marks of kept literals are searched with memmem.
- fmt: maps of paths use the fast hasher, the nesting of a script is measured only when a cheap bound allows it to be too deep, Go comments and import paths are looked at once.
- lint: the arguments of the JavaScript linter are parsed once; the Ruby rules share their patterns and use the fast hasher (a lint of Active Record: 9.76 to 5.57 thousand million instructions, 43 percent less); rasp lint starts without three patterns that most projects never need. That last step repairs watch.
- ci import asks Git once for the files of the project instead of once per group.
- size: comparing and merging lines runs in rasp-diff over numbers instead of in many copies of generic code; Linux releases carry no unwind tables and one of each equal function.

## What got slower since 0.1.9

Instructions, scripts/bench.py count. All programs are built as the job "No command gets slower" builds them (Rust 1.100.1, 4 cores, 16 GB, Linux x86_64). The columns against 0.1.9 compare two programs of one run.

| Command | 0.1.9 | 0.1.10 | Base | Base against 0.1.9 | This branch | Against 0.1.9 | Against the base |
|---|---:|---:|---:|---:|---:|---:|---:|
| start | 2,186,867 | 2,186,660 | 2,188,417 | +0.1% | 2,186,997 | +0.0% | -0.1% |
| check cold | 35,703,522 | 35,708,663 | 36,193,803 | +1.4% | 33,111,105 | -8.3% | -9.5% |
| check warm | 16,642,731 | 16,648,242 | 16,827,986 | +1.1% | 16,917,361 | -0.8% | -1.9% |
| fmt cold | 359,353,765 | 359,308,538 | 361,334,781 | +0.6% | 356,240,374 | -1.1% | -1.6% |
| fmt warm | 28,175,300 | 28,201,659 | 28,673,753 | +1.8% | 26,410,727 | -7.6% | -9.1% |
| fmt rust | 34,645,040 | 34,174,848 | 34,439,931 | -0.6% | 34,002,856 | -0.7% | -1.4% |
| lint cold | 178,722,600 | 178,699,602 | 180,365,724 | +0.9% | 180,500,352 | +0.8% | -0.1% |
| lint warm | 58,761,908 | 58,754,610 | 58,956,908 | +0.3% | 58,909,122 | +0.3% | -0.1% |
| spell cold | 175,443,951 | 175,462,589 | 175,550,081 | +0.1% | 173,495,436 | -1.1% | -1.2% |
| spell warm | 76,797,484 | 76,786,337 | 76,899,000 | +0.1% | 74,227,992 | -3.3% | -3.4% |
| grep | 12,163,253 | 12,158,226 | 12,157,395 | -0.0% | 12,157,664 | -0.1% | -0.0% |
| files | 14,502,440 | 14,470,750 | 14,456,026 | -0.3% | 14,470,852 | -0.0% | -0.2% |
| loc | 22,882,288 | 22,880,686 | 22,908,910 | +0.1% | 22,879,079 | +0.0% | -0.1% |
| lint | 146,329,354 | 146,305,762 | 148,274,539 | +1.3% | 147,683,686 | +0.7% | -0.7% |
| lint one | 4,489,232 | 4,474,147 | 4,547,182 | +1.3% | 4,183,053 | -6.8% | -8.0% |
| long line | 158,676,660 | 158,684,509 | 158,512,417 | -0.1% | 158,464,242 | -0.1% | -0.0% |
| python lint cold | 545,902,149 | 545,984,286 | 547,447,033 | +0.3% | 548,173,296 | +0.3% | +0.0% |
| python lint warm | 17,967,588 | 17,966,339 | 18,025,127 | +0.3% | 17,755,295 | -1.2% | -1.5% |
| python fmt cold | 690,282,109 | 690,352,065 | 693,700,255 | +0.5% | 694,010,098 | +0.5% | +0.0% |
| python fmt warm | 15,891,247 | 15,894,612 | 15,788,932 | -0.6% | 15,847,038 | -0.6% | -0.1% |
| schema tables | 18,078,506 | 18,085,950 | 14,733,555 | -18.5% | 14,732,125 | -18.5% | +0.0% |
| deadcode js | 100,378,478 | 100,367,018 | 100,793,698 | +0.4% | 100,753,587 | +0.4% | -0.0% |
| deadcode python | 25,240,163 | 25,244,133 | 25,235,419 | -0.0% | 25,224,021 | -0.1% | -0.0% |
| audit web | 16,077,601 | 16,074,578 | 16,188,685 | +0.7% | 15,969,305 | -0.7% | -1.4% |
| i18n check | 90,686,681 | 90,697,785 | 90,817,562 | +0.1% | 90,455,429 | -0.3% | -0.4% |
| schema check | 26,324,043 | 26,345,767 | 21,350,688 | -18.9% | 21,355,707 | -18.9% | -0.1% |
| run warm | 38,196,993 | 34,672,832 | 34,674,178 | -9.2% | 34,438,004 | -9.8% | -0.7% |
| plan | 38,548,340 | 37,273,644 | 37,286,856 | -3.3% | 37,044,398 | -3.9% | -0.6% |
| ci import | 58,975,519 | 58,976,979 | 59,620,412 | +1.1% | 46,350,133 | -21.5% | -22.3% |
| doctor | 50,608,381 | 50,631,227 | 50,539,041 | -0.1% | 49,718,430 | -1.8% | -1.6% |
| watch | 256,959,646 | 256,724,652 | 262,144,606 | +2.0% | 257,097,872 | -0.6% | -2.4% |
| binary bytes | 184,022,760 | 184,186,904 | 199,059,752 | +8.2% | 180,193,808 | -2.1% | -9.5% |

More than 1 percent slower in the base: watch, fmt warm, check cold, lint, lint one, check warm, ci import. Nothing is any more: the largest rest is lint cold with 0.8 percent.

## Wall time in milliseconds

The median of five runs, the programs taking turns, lint without fixing, fmt as fmt --check.

| Project | Command | Run | 0.1.9 | 0.1.10 | Base | This branch |
|---|---|---|---:|---:|---:|---:|
| activerecord (Ruby) | check | cold | 9.2 | 8.8 | 9.0 | 9.1 |
| activerecord (Ruby) | check | warm | 6.7 | 7.0 | 6.7 | 6.8 |
| activerecord (Ruby) | check | one changed file | 8.5 | 8.1 | 8.6 | 8.6 |
| activerecord (Ruby) | lint | cold | 603.7 | 592.6 | 593.3 | 409.2 |
| activerecord (Ruby) | lint | warm | 564.0 | 479.3 | 477.5 | 387.0 |
| activerecord (Ruby) | lint | one changed file | 600.8 | 589.0 | 600.7 | 348.9 |
| activerecord (Ruby) | fmt | cold | 766.4 | 656.6 | 654.5 | 733.9 |
| activerecord (Ruby) | fmt | warm | 633.8 | 648.5 | 647.3 | 603.5 |
| activerecord (Ruby) | fmt | one changed file | 668.0 | 653.3 | 648.9 | 622.8 |
| activerecord (Ruby) | spell | cold | 34.1 | 35.3 | 34.2 | 32.9 |
| activerecord (Ruby) | spell | warm | 15.0 | 15.0 | 15.4 | 15.1 |
| activerecord (Ruby) | spell | one changed file | 16.2 | 16.0 | 16.5 | 15.9 |
| coroutines (Kotlin) | check | cold | 11.1 | 10.8 | 10.8 | 11.0 |
| coroutines (Kotlin) | check | warm | 7.4 | 7.4 | 7.5 | 7.5 |
| coroutines (Kotlin) | check | one changed file | 8.2 | 8.2 | 8.6 | 8.5 |
| coroutines (Kotlin) | lint | cold | 155.5 | 163.4 | 154.4 | 150.3 |
| coroutines (Kotlin) | lint | warm | 60.8 | 61.6 | 60.7 | 63.3 |
| coroutines (Kotlin) | lint | one changed file | 83.3 | 71.9 | 79.0 | 82.5 |
| coroutines (Kotlin) | fmt | cold | 514.5 | 510.4 | 506.4 | 505.5 |
| coroutines (Kotlin) | fmt | warm | 15.1 | 14.8 | 15.1 | 15.1 |
| coroutines (Kotlin) | fmt | one changed file | 32.2 | 45.5 | 43.4 | 43.4 |
| coroutines (Kotlin) | spell | cold | 24.8 | 25.0 | 25.7 | 25.3 |
| coroutines (Kotlin) | spell | warm | 14.6 | 14.8 | 14.6 | 14.3 |
| coroutines (Kotlin) | spell | one changed file | 14.5 | 14.7 | 15.1 | 15.0 |
| django (Python) | check | cold | 48.3 | 47.3 | 47.9 | 47.2 |
| django (Python) | check | warm | 18.3 | 18.7 | 18.9 | 18.6 |
| django (Python) | check | one changed file | 19.5 | 19.6 | 19.8 | 19.6 |
| django (Python) | lint | cold | 575.4 | 581.2 | 577.6 | 581.9 |
| django (Python) | lint | warm | 27.1 | 27.3 | 27.5 | 27.5 |
| django (Python) | lint | one changed file | 128.3 | 127.3 | 127.2 | 128.3 |
| django (Python) | fmt | cold | 430.2 | 435.9 | 434.4 | 438.5 |
| django (Python) | fmt | warm | 20.1 | 19.8 | 20.2 | 20.5 |
| django (Python) | fmt | one changed file | 190.2 | 190.5 | 192.0 | 188.3 |
| django (Python) | spell | cold | 272.7 | 270.2 | 266.6 | 261.2 |
| django (Python) | spell | warm | 30.9 | 31.2 | 31.1 | 31.0 |
| django (Python) | spell | one changed file | 34.6 | 34.4 | 34.2 | 33.1 |
| gitea (Go, TypeScript, CSS) | check | cold | 51.6 | 50.5 | 53.5 | 49.7 |
| gitea (Go, TypeScript, CSS) | check | warm | 19.9 | 19.9 | 20.4 | 19.9 |
| gitea (Go, TypeScript, CSS) | check | one changed file | 20.3 | 20.3 | 20.4 | 20.4 |
| gitea (Go, TypeScript, CSS) | lint | cold | 2654.2 | 2667.3 | 3245.8 | 3204.7 |
| gitea (Go, TypeScript, CSS) | lint | warm | 1971.1 | 1955.8 | 1949.4 | 1993.6 |
| gitea (Go, TypeScript, CSS) | lint | one changed file | 2051.9 | 2064.2 | 2069.6 | 2053.9 |
| gitea (Go, TypeScript, CSS) | fmt | cold | 298.2 | 282.1 | 302.5 | 293.8 |
| gitea (Go, TypeScript, CSS) | fmt | warm | 73.0 | 72.9 | 81.5 | 80.1 |
| gitea (Go, TypeScript, CSS) | fmt | one changed file | 74.5 | 77.5 | 81.0 | 81.9 |
| gitea (Go, TypeScript, CSS) | spell | cold | 289.1 | 267.8 | 271.9 | 266.2 |
| gitea (Go, TypeScript, CSS) | spell | warm | 32.1 | 32.3 | 32.6 | 32.2 |
| gitea (Go, TypeScript, CSS) | spell | one changed file | 31.1 | 31.9 | 32.6 | 31.9 |
| guava (Java) | check | cold | 14.4 | 13.6 | 13.6 | 14.2 |
| guava (Java) | check | warm | 8.7 | 8.6 | 8.8 | 8.8 |
| guava (Java) | check | one changed file | 11.0 | 10.7 | 11.2 | 11.2 |
| guava (Java) | lint | cold | 213.8 | 215.0 | 212.4 | 229.6 |
| guava (Java) | lint | warm | 219.3 | 251.3 | 250.1 | 216.2 |
| guava (Java) | lint | one changed file | 208.8 | 208.4 | 213.2 | 209.2 |
| guava (Java) | fmt | cold | 332.6 | 331.4 | 344.1 | 329.6 |
| guava (Java) | fmt | warm | 16.0 | 15.9 | 15.7 | 15.2 |
| guava (Java) | fmt | one changed file | 35.3 | 34.8 | 34.6 | 33.9 |
| guava (Java) | spell | cold | 64.0 | 64.0 | 63.0 | 62.2 |
| guava (Java) | spell | warm | 16.1 | 16.0 | 16.3 | 15.9 |
| guava (Java) | spell | one changed file | 17.7 | 17.2 | 17.8 | 17.7 |
| hugo (Go) | check | cold | 30.7 | 29.6 | 30.6 | 29.2 |
| hugo (Go) | check | warm | 11.0 | 11.1 | 10.9 | 11.0 |
| hugo (Go) | check | one changed file | 13.3 | 12.0 | 12.5 | 12.7 |
| hugo (Go) | lint | cold | 2027.7 | 2057.8 | 2084.0 | 2042.5 |
| hugo (Go) | lint | warm | 1499.3 | 1469.2 | 1461.7 | 1475.7 |
| hugo (Go) | lint | one changed file | 1457.4 | 1447.1 | 1474.8 | 1450.8 |
| hugo (Go) | fmt | cold | 241.7 | 259.8 | 215.7 | 221.7 |
| hugo (Go) | fmt | warm | 17.5 | 18.5 | 18.9 | 19.3 |
| hugo (Go) | fmt | one changed file | 32.2 | 32.4 | 33.2 | 33.3 |
| hugo (Go) | spell | cold | 117.1 | 99.6 | 95.1 | 106.4 |
| hugo (Go) | spell | warm | 18.9 | 18.2 | 18.7 | 18.2 |
| hugo (Go) | spell | one changed file | 18.7 | 18.9 | 19.2 | 19.3 |
| numpy (Python, C) | check | cold | 75.4 | 75.7 | 77.7 | 74.5 |
| numpy (Python, C) | check | warm | 15.7 | 15.7 | 15.7 | 16.0 |
| numpy (Python, C) | check | one changed file | 17.3 | 18.2 | 17.9 | 18.2 |
| numpy (Python, C) | lint | cold | 21226.5 | 21372.6 | 20500.7 | 20679.9 |
| numpy (Python, C) | lint | warm | 301.8 | 294.4 | 284.5 | 295.6 |
| numpy (Python, C) | lint | one changed file | 330.4 | 328.4 | 324.9 | 319.0 |
| numpy (Python, C) | fmt | cold | 8592.7 | 8581.0 | 8482.5 | 8637.1 |
| numpy (Python, C) | fmt | warm | 311.8 | 297.0 | 293.9 | 343.4 |
| numpy (Python, C) | fmt | one changed file | 900.9 | 920.6 | 910.0 | 941.0 |
| numpy (Python, C) | spell | cold | 419.1 | 387.4 | 363.3 | 365.7 |
| numpy (Python, C) | spell | warm | 26.9 | 26.9 | 27.1 | 27.3 |
| numpy (Python, C) | spell | one changed file | 30.5 | 30.5 | 29.8 | 29.3 |
| redis (C) | check | cold | 39.5 | 40.8 | 39.5 | 39.1 |
| redis (C) | check | warm | 12.8 | 12.4 | 12.8 | 12.6 |
| redis (C) | check | one changed file | 15.2 | 15.4 | 15.3 | 15.3 |
| redis (C) | lint | cold | 13399.2 | 13182.7 | 13325.5 | 13242.8 |
| redis (C) | lint | warm | 145.3 | 142.4 | 147.1 | 140.0 |
| redis (C) | lint | one changed file | 1024.5 | 1012.2 | 1019.0 | 1028.7 |
| redis (C) | fmt | cold | 2820.3 | 2657.1 | 2684.0 | 2813.7 |
| redis (C) | fmt | warm | 228.5 | 267.9 | 276.7 | 247.3 |
| redis (C) | fmt | one changed file | 428.1 | 410.7 | 400.9 | 405.3 |
| redis (C) | spell | cold | 144.3 | 142.1 | 140.2 | 140.4 |
| redis (C) | spell | warm | 18.9 | 19.1 | 18.9 | 18.4 |
| redis (C) | spell | one changed file | 27.7 | 27.0 | 28.5 | 27.8 |
| roundcube (PHP, JavaScript) | check | cold | 28.2 | 27.6 | 27.5 | 27.0 |
| roundcube (PHP, JavaScript) | check | warm | 11.2 | 11.3 | 11.3 | 11.3 |
| roundcube (PHP, JavaScript) | check | one changed file | 14.4 | 14.1 | 14.3 | 14.2 |
| roundcube (PHP, JavaScript) | lint | cold | 928.9 | 950.3 | 935.0 | 943.3 |
| roundcube (PHP, JavaScript) | lint | warm | 454.3 | 445.6 | 449.6 | 439.6 |
| roundcube (PHP, JavaScript) | lint | one changed file | 463.2 | 450.7 | 458.1 | 466.4 |
| roundcube (PHP, JavaScript) | fmt | cold | 476.0 | 478.7 | 482.7 | 466.5 |
| roundcube (PHP, JavaScript) | fmt | warm | 243.1 | 226.1 | 239.0 | 229.4 |
| roundcube (PHP, JavaScript) | fmt | one changed file | 260.2 | 261.9 | 267.3 | 259.8 |
| roundcube (PHP, JavaScript) | spell | cold | 131.2 | 129.0 | 128.0 | 127.0 |
| roundcube (PHP, JavaScript) | spell | warm | 21.5 | 21.7 | 22.0 | 21.4 |
| roundcube (PHP, JavaScript) | spell | one changed file | 22.9 | 23.1 | 22.7 | 22.9 |
| rxjs (TypeScript) | check | cold | 21.3 | 21.8 | 21.5 | 21.9 |
| rxjs (TypeScript) | check | warm | 8.6 | 8.5 | 8.9 | 8.6 |
| rxjs (TypeScript) | check | one changed file | 10.8 | 11.1 | 11.0 | 11.3 |
| rxjs (TypeScript) | lint | cold | 159.5 | 158.3 | 153.6 | 156.3 |
| rxjs (TypeScript) | lint | warm | 54.9 | 49.3 | 54.3 | 49.9 |
| rxjs (TypeScript) | lint | one changed file | 49.0 | 46.6 | 48.3 | 48.1 |
| rxjs (TypeScript) | fmt | cold | 46.2 | 46.0 | 46.7 | 45.1 |
| rxjs (TypeScript) | fmt | warm | 10.8 | 10.9 | 10.7 | 10.7 |
| rxjs (TypeScript) | fmt | one changed file | 25.9 | 23.6 | 24.1 | 24.1 |
| rxjs (TypeScript) | spell | cold | 23.1 | 22.9 | 22.9 | 22.8 |
| rxjs (TypeScript) | spell | warm | 14.5 | 15.2 | 14.8 | 15.1 |
| rxjs (TypeScript) | spell | one changed file | 15.4 | 15.2 | 15.2 | 15.1 |
| three (JavaScript) | check | cold | 41.9 | 44.7 | 43.2 | 41.2 |
| three (JavaScript) | check | warm | 9.0 | 9.0 | 8.8 | 9.1 |
| three (JavaScript) | check | one changed file | 11.2 | 11.2 | 11.4 | 11.4 |
| three (JavaScript) | lint | cold | 214.3 | 228.5 | 240.3 | 219.4 |
| three (JavaScript) | lint | warm | 202.1 | 198.8 | 216.7 | 209.8 |
| three (JavaScript) | lint | one changed file | 187.6 | 197.6 | 194.9 | 201.5 |
| three (JavaScript) | fmt | cold | 475.0 | 465.8 | 461.6 | 461.7 |
| three (JavaScript) | fmt | warm | 16.7 | 17.1 | 16.9 | 17.3 |
| three (JavaScript) | fmt | one changed file | 27.8 | 28.2 | 28.4 | 28.6 |
| three (JavaScript) | spell | cold | 126.1 | 124.5 | 125.7 | 125.9 |
| three (JavaScript) | spell | warm | 17.7 | 18.0 | 18.2 | 17.8 |
| three (JavaScript) | spell | one changed file | 18.1 | 18.7 | 19.8 | 18.0 |
| uv (Rust) | check | cold | 27.4 | 27.1 | 30.4 | 27.6 |
| uv (Rust) | check | warm | 8.8 | 8.9 | 8.8 | 8.6 |
| uv (Rust) | check | one changed file | 9.2 | 9.4 | 9.4 | 9.3 |
| uv (Rust) | lint | cold | 578.4 | 582.1 | 565.1 | 564.7 |
| uv (Rust) | lint | warm | 507.6 | 510.7 | 510.5 | 512.7 |
| uv (Rust) | lint | one changed file | 555.2 | 560.0 | 553.4 | 568.4 |
| uv (Rust) | fmt | cold | 1057.6 | 1070.8 | 1047.3 | 1035.8 |
| uv (Rust) | fmt | warm | 55.6 | 53.9 | 54.1 | 52.1 |
| uv (Rust) | fmt | one changed file | 181.6 | 178.2 | 162.4 | 160.9 |
| uv (Rust) | spell | cold | 174.5 | 177.3 | 169.9 | 169.8 |
| uv (Rust) | spell | warm | 16.9 | 17.1 | 17.2 | 17.2 |
| uv (Rust) | spell | one changed file | 17.6 | 18.4 | 18.0 | 18.2 |

One run of five differs by up to 10 percent and more from the next, so this table shows the large changes only: lint of Active Record takes a third less. The instruction counts above decide about single percents.

bench.py race, median of 30 runs in milliseconds:

| Project | Command | 0.1.9 | 0.1.10 | Base | This branch |
|---|---|---:|---:|---:|---:|
| bench.py project | rasp grep | 4.8 | 5.1 | 4.9 | 5.0 |
| bench.py project | rasp files | 5.9 | 7.1 | 6.8 | 6.1 |
| bench.py project | rasp loc | 7.0 | 7.6 | 7.1 | 7.1 |
| bench.py project | start | 2.9 | 3.1 | 2.8 | 2.9 |
| bench.py project | cold, no cache | 11.2 | 11.4 | 11.2 | 11.2 |
| bench.py project | cold, fills the cache | 12.3 | 12.6 | 13.0 | 12.8 |
| bench.py project | repeated | 9.5 | 9.3 | 9.3 | 9.4 |
| gitea | rasp grep | 16.8 | 16.3 | 16.4 | 17.3 |
| gitea | rasp files | 12.8 | 10.7 | 12.6 | 12.7 |
| gitea | rasp loc | 45.0 | 45.4 | 46.4 | 45.6 |
| gitea | start | 2.8 | 2.8 | 3.1 | 2.9 |
| gitea | cold, no cache | 46.0 | 45.7 | 49.1 | 45.6 |
| gitea | cold, fills the cache | 52.6 | 51.5 | 56.1 | 51.8 |
| gitea | repeated | 21.0 | 20.8 | 22.7 | 21.7 |

## The release programs themselves

| Command | Published musl program of 0.1.9 to this branch | Base to base without unwind tables and equal functions, lto = "fat" |
|---|---:|---:|
| start | +1.3% | -0.2% |
| check cold | -9.3% | -0.0% |
| check warm | +0.4% | -0.0% |
| fmt cold | -1.6% | -0.0% |
| fmt warm | -4.0% | -0.0% |
| fmt rust | +0.9% | +0.0% |
| lint cold | +0.7% | +0.0% |
| lint warm | +0.4% | -0.0% |
| spell cold | -0.9% | -0.0% |
| spell warm | -1.1% | -0.0% |
| grep | +0.4% | -0.0% |
| files | -0.1% | +0.1% |
| loc | +0.1% | -0.0% |
| lint | +0.8% | -0.0% |
| lint one | -7.2% | -0.1% |
| long line | +0.4% | -0.0% |
| python lint cold | +0.5% | -0.0% |
| python lint warm | -0.5% | -0.0% |
| python fmt cold | +1.5% | -0.4% |
| python fmt warm | -0.9% | -0.0% |
| schema tables | -15.9% | -0.0% |
| deadcode js | +0.9% | -0.0% |
| deadcode python | +0.4% | -0.0% |
| audit web | -0.9% | -0.1% |
| i18n check | +0.2% | -0.0% |
| schema check | -18.2% | -0.0% |
| run warm | -5.5% | -0.0% |
| plan | +0.2% | -0.0% |
| ci import | -31.0% | -0.0% |
| doctor | -2.6% | +0.0% |
| watch | -0.0% | +0.5% |
| binary bytes | +0.8% | -7.8% |

start is 11,000 instructions more in the musl column: every function of rasp itself costs the same there to the instruction, the difference sits in the C code of jemalloc, which the GCC of this container compiles in another way than the one of CI. The same holds for a part of python fmt cold, which is 0.5 percent above 0.1.9 when both programs come from one machine.

rasp lint on Gitea needs 13 percent more CPU time than 0.1.9 (3.87 s, now 4.36 s). That is no loss of speed: since "Read scripts without an extension by their first line" the base lints 482 files there instead of 384, most of the new ones Git hooks. File by file of the same kind the two take the same time.

## Size, measured on the release program of the base for glibc

| Link | Bytes |
|---|---:|
| as it was | 135,766,744 |
| without unwind tables | 128,602,224 |
| and one of each equal function | 125,204,464 |

The published program for x86_64 musl, this branch: 128,929,600 bytes with the linker of the system, 125,922,480 bytes with one of each equal function.

## The last step of the release build

Measured on the base for x86_64 glibc, only the step of rasp-cli itself, 4 cores, 16 GB.

| Setting | Peak memory | Wall time | CPU time | Program | Speed |
|---|---:|---:|---:|---:|---|
| lto = "fat", one unit (as now) | 10.0 GB | 47 min | 39 min | 135,766,744 | |
| lto = "thin", one unit | 7.3 GB | 26 min | 46 min | 141,090,520 (+3.9%) | 9 commands more than 1% slower: fmt warm +1.8%, fmt rust +2.1%, spell warm +1.7%, files +1.3%, loc +1.3%, long line +1.1%, schema tables +2.1%, schema check +1.5%, doctor +1.5% |
| lto = "fat" through the linker, the eight largest crates kept out | 9.2 GB | 38 min | 37 min | 140,333,672 (+3.4%) | 23 of 31 commands more than 1% slower, up to 2.6% (python lint cold) |

Wall time was taken while other work ran beside the builds, so compare the CPU time.

The profile stays as it is: neither of the others is within 1 percent of speed and 2 percent of size.

The third row cannot be written into Cargo.toml: the compiler needs the bitcode of every crate for its own "fat". It was measured with -C linker-plugin-lto and rust-lld; oxc_linter, ruff_linter, sqruff_lib_dialects, biome_rule_options, rasp_biome_rules, gen_lsp_types, biome_css_syntax and oxc_react_compiler were compiled to machine code first. It would not help much either: compiling rasp-cli to bitcode, before any LTO, already takes 7.7 GB, because the generic code of all the crates is made there. Who wants the macOS build below 7 GB has to split rasp-cli, or use a larger machine.

## Tests

- cargo test --workspace --no-fail-fast: 937 test programs pass. Comparison tests that need an outside tool failed at first because this container lacked the tool or had another version; with the versions of scripts/install-parity-tools.sh they pass, apart from help and help_short of oxlint_parity: the oxlint of npm leaves out its own name in the line of usage, the one that CI downloads does not. Comparisons with docker, links, Swift, Kotlin, Java, protobuf and tflint tools were not run against the real tools here.
- As a user that is not root: honest_files (30 of 30) and 32 more test programs that take permissions away, all passed.
- cargo fmt --all --check, cargo clippy --all-targets -- -D warnings and cargo check --all-targets --target x86_64-pc-windows-msvc: clean. For the last one the C compiler and assembler of Microsoft were replaced by empty stand-ins, so it proves the Rust code only.
- scripts/bench.py count --limit 3 against the base: passes. The ignored tests of hard_inputs with RASP_LINEAR_TIME: pass.
- Each commit was built with clippy on its own before the last corrections to texts and one comment.
- Not run: anything on macOS, Windows or aarch64.

## Is the output the same

Output of check, lint, fmt --check, spell, files, loc, deadcode and doctor, text and JSON, cold and warm, on twelve public projects: the same bytes as the base, apart from the measured times, and apart from the order of rasp files, which changes from run to run in the base too. The files that fmt, lint --fix, check --fix and ci import write are the same. Both comparisons were run twice: between two programs built as in CI, and between the release program of the base (glibc) and the release program of this branch (musl, equal functions folded).

## The three largest costs in check, lint and fmt

- check: reading files (zeroed buffers), rule levels in an ordered map, JSON parsed twice. What is left is spread over searches through the text; no single function of rasp is above 10 percent.
- lint: the patterns of Ruby rules built for each file, a slow hasher in the Ruby rules, the arguments of the JavaScript linter parsed twice.
- fmt: a slow hasher for paths, the nesting of scripts measured token by token, comments of Go files searched twice.

## Still open

- rasp-cli alone needs 7.7 GB to compile, whatever the kind of LTO. Only splitting it or a larger machine helps the macOS builds.
- The aarch64 musl release links with rust-lld and folding for the first time; it was not built here. If the folder gcc-ld is missing from a toolchain, build.rs leaves the linker as it was.
- ld on macOS was left alone; whether it can fold more functions there was not tried.
- cargo clippy --workspace --all-targets fails in crates/rasp-oxc-formatter-markdown/src/print/tag_data.rs (map_with_unused_argument_over_ranges). The base has the same fault and CI does not run that command.
- Not taken out, because it is code of other projects or costs speed: the settings of ruff are read by three copies of generated code, the explanations of its rules take 1.2 MB, and every rasp spell reads the whole dictionary.
- mimalloc reads its settings from the environment at each start, about 0.7 million instructions; rasp needs one of them.

## For the release notes

- rasp lint is about a third faster on large Ruby projects.
- rasp check needs up to 9 percent less work in a fresh checkout, rasp fmt 9 percent less when little changed, rasp ci import 22 percent less.
- The programs for Linux are smaller: 3.0 MB less for the published ones than without this change, 10.6 MB less for a build with cargo install.

READY 642f01f02e2e84dd1936b00afb54930e85009431
