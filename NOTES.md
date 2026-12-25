# Notes for the review of this branch

Decisions made on the way, each with its reason.

- **SQL findings that only 0.1.6 has.** Since #886 rasp reads a file that `ansi` cannot read in the dialect of its project.
  0.1.6 read such a file as `ansi`, lost its place and then asked for other indentation, spaces and case. Those findings are listed as known in `eval/wide.toml` with a count, so one more lost finding still fails the sweep.
- **Rules that read one column.** `AL02`, `AL09`, `CV03` and `ST08` now judge the columns of a templated file that hold no template part. They only report: a fix would rest on a stand-in for the template. A column is left alone when an earlier template part of its select may hide `FROM`, since it may then be a table. One case stays: a part right after an operator that holds both a value and `FROM`, as in `SELECT b + {{ c_and_from }}, t u`, is taken for a value.
- **`LT05` in `SET` statements and hints.** A line that is too long is reported again. In a hint, and in the `SET` statements of Spark, Databricks, Hive and Impala, rasp still changes nothing, since a break or a space there is part of the value.
- **`eval/gate.toml`** is that of main. The entries for #788 went away with #886.
- **`count` in `[[known]]`** counts lost findings per repo. A repo that was not compared keeps its entries and its counts.
- **Overlap.** An earlier state of this branch landed with #928 as #876. Its files were taken from this branch in the merge. The entry of #928 for repos whose `lint` exits with 2 stays as it is.
- **The 684 repos that #928 added to `eval/repos.toml`** were compared with `check`, `spell` and `lint` on the whole repo. The entries say for each rule why the findings are lost. For this every lost finding of buf was held against protoc, those of ShellCheck against `shellcheck -x` and those of SQL against sqruff in the dialect that rasp chooses. For clang-tidy the lost findings were sorted by the errors 0.1.6 gave in the same file, and those of rules that can be true on their own were read one by one.
- **clang-tidy findings that only 0.1.6 has.** They are the entries of #794 in `eval/wide.toml`. The first ones came with #929, which reads headers through the files that include them, so the entries and the header rule that this branch had for #784 are gone. The entries that came with #929 have no count, those that this branch adds have one. Five of the lost findings are true: two in `RealmTests.mm` of realm-swift, and three in headers of iTerm2 that are read as Objective-C++ now. clang-tidy itself does not give them as long as the headers of Apple are missing.
- **Keys apart from their header.** An OpenSSH key with a passphrase has a second line of almost only `A`. One such line in a row is now passed over when it is as wide as the first. More than one is not, since a redacted sample looks like that and the time for a file full of key starts would grow 40 times.
- **A repo where 0.1.6 gives no report** fails the sweep unless it has an entry. ghidra, metasploit-framework and swift have one, since `lint` of 0.1.6 can need more than the 600 seconds there. Droid-ify has one for `spell`, and QloApps one for `lint`, where 0.1.6 needs more than 13 GB of memory.
- **Folders that are vendored now.** Since #881 every spelling of `third_party` and `3rdparty` is skipped like `vendor`, secrets in it too. This is documented, so findings lost there are listed by folder name for each command, and a loss outside of these folders still counts. Whether `secrets` should look into vendored folders is a decision for the owner.
- **Keys that are encrypted, or of PGP, apart from their header.** Their body is known by the `DEK-Info` line above it, or by the start of a PGP secret key packet. An encrypted body in a constant of its own is not found when it is more than 600 bytes from its `DEK-Info`, or when a `...` or the `-----BEGIN` of something else than a private key stands between them, since such a text looks like any other base64.
- **Seen on the way, not changed here.** `no-em-dash` reads the whole line again for each dash, so a line of 130 KB full of them takes seconds. The lines of a key below its first one are not masked when another rule or `rasp fmt --diff` shows them, as in 0.1.6.
- **Large Java files.** Since #928 checkstyle and PMD run with the quick compiler of Java only. For a generated file of 372 KB that is three times slower, and on a busy machine the file ran into the time limit and lost its findings. A run that holds a file over 128 KB, which has a run of its own, now uses the full compiler. All other runs keep the quick one.
- **Scripts that read a script too large for ShellCheck.** In clashctl most scripts read `install.sh`, whose data flow needs more than the memory limit. rasp then leaves out the rules that need it in all of them and names each script. 0.1.6 did not follow `install.sh` and gave them. A second run without following would bring them back, but would also bring back the false ones, so this stays as it is.
- **C code in a shell file.** A quote that a line before the first `#include` or `#define` leaves open now marks a script, whatever command or assignment holds it. Such a file without a `#!` line was taken for a shader and left out without a word.
- **Shaders named `.sh` that `rasp fmt` changed.** A shift such as `1u << 3; // x` or a block comment with a line that ends in a quote, before the first directive, made rasp read the shader as a script and move or drop parts of it, as 0.1.6 did. A `<<` now counts as a here-document only when its end word follows as a line, and comments are left out before quotes are looked for.
- **Certificates near an encryption field.** The start of an X.509 certificate of version 3 is read as public text only near a `DEK-Info` line that stands apart from its header.
- **Entries of the known list for every repo** are reported as gone when only repos with a known failure were not compared.
- **Known gaps that main has too.** A shell file without a `#!` line is still taken for a shader when an open quote follows a letter directly, as in `cc -D'A`, or when it starts with `//usr/bin/env`. `AL02` takes an operator before a template part for an alias, as in `SELECT a IN {{ x }} FROM t`. A run of 40 characters of base64 or hex right behind a key header, such as a digest, is reported as a key. A shader named `.sh` without any directive, such as `fcull.sh` and `isubd.sh` of bgfx, is still read as a script and reported as one that cannot be parsed. rasp leaves the file as it is.

## Python speed

Repeated runs already beat ruff. These notes are about first runs, measured on Linux with four
cores.

### What a first run spends beyond ruff

- `may_list_ignored` searched the text of `pyproject.toml` for the word `extend`. A project
  with `extend = true` in a table of another tool paid a second complete ruff walk.
- `engine_args` built the oxlint command line parser up to three times for each flag.
- Nested ruff configs are resolved once by rasp and once more by ruff.
- The survey walk, the ruff walk and the format walk run one after the other.
- `rasp fmt` scans each Python file for its nesting depth before it formats it.
- musl's `memcpy` for x86_64 starts a string instruction for every copy. In `rasp fmt` most
  copies are one to eight bytes long. In `perf record` of eight format runs of the ruff engine
  alone, built for musl, 12.7% of the samples were in `memcpy`, against 2% in the glibc build of
  ruff. With one thread on scrapy that engine took 1.25 times as long as ruff to format.

### Done

- No second walk for an `extend` key of another tool, one oxlint command line parser per flag.
- Largest file first, warnings in the order of the files. The warnings of a file are held until
  every file before it is checked.
- Own file search that reads the root config once and uses one thread below 1000 files.
- The record of a run is prepared beside the output and written after it, `rasp fmt --check`
  chooses other files beside the Python check.

### Measured

First runs with an empty cache in ms, release build with fat LTO for musl, ruff 0.17.7, hyperfine,
median of 5, 4 cores. Each folder holds the Python files, notebooks and configs of the project.

| project    | lint main | lint now |  ruff | fmt main | fmt now |   ruff |
| ---------- | --------: | -------: | ----: | -------: | ------: | -----: |
| aiohttp    |     102.1 |     85.9 |  90.3 |     98.7 |    99.2 |   70.8 |
| attrs      |      34.4 |     32.1 |  26.7 |     28.3 |    23.4 |   19.3 |
| black      |     284.7 |    186.9 | 602.5 |    428.9 |   334.8 |  258.6 |
| celery     |     100.5 |     97.0 | 125.7 |    415.1 |   405.3 |  298.0 |
| click      |      39.8 |     27.5 |  21.6 |     39.4 |    33.2 |   22.4 |
| django     |     342.5 |    331.9 | 371.0 |    319.4 |   339.0 |  242.2 |
| fastapi    |      82.0 |     90.9 |  69.4 |    116.2 |    98.3 |   57.6 |
| flask      |      34.5 |     29.6 |  21.6 |     35.4 |    33.2 |   21.5 |
| httpx      |      25.7 |     21.8 |  18.1 |     31.8 |    26.0 |   18.9 |
| pandas     |     424.6 |    350.8 | 317.9 |    391.2 |   375.7 |  295.8 |
| poetry     |      73.4 |     72.4 |  52.8 |     79.4 |    78.3 |   48.8 |
| pydantic   |     134.6 |    114.2 |  72.7 |    136.5 |   112.2 |   71.6 |
| pytest     |      77.9 |     74.9 |  63.5 |     83.7 |    87.2 |   52.3 |
| requests   |      23.0 |     18.4 |  17.0 |     29.7 |    24.9 |   19.8 |
| rich       |      42.1 |     35.6 |  38.2 |     43.9 |    45.1 |   27.6 |
| scrapy     |      95.0 |     89.7 |  85.0 |     78.2 |    81.4 |   54.2 |
| sqlalchemy |     349.2 |    321.2 | 648.1 |    645.6 |   678.6 |  499.0 |
| starlette  |      26.7 |     21.9 |  18.0 |     31.2 |    30.0 |   20.0 |
| sympy      |     321.0 |    298.2 | 253.8 |   2821.4 |  2777.8 | 2203.6 |
| typer      |      50.7 |     48.6 |  35.3 |     49.3 |    45.7 |   30.3 |

The geometric mean of `rasp` to ruff went from 1.18 to 1.03 for `lint` and from 1.54 to 1.44 for
`fmt --check`. Repeated runs take 0.21 and 0.37 times as long as ruff. One of 40 is slower than
ruff: `fmt --check` on black, which is never remembered because of a notebook that is no JSON.

### Known

- When rasp is killed or aborts, warnings about files behind an unfinished file are lost.
- `lint` says no warning about a config when the root config has `respect-gitignore = false` or an
  `extend` key: the walk that asks ruff for ignored files reads it first and says nothing.
- A faster version of the depth scan with a table of words brought nothing: 0.3 GB/s for both.

### Next

- Resolving the ruff config and searching for Python files beside the survey was built and
  dropped. It saved 1.4 to 9.5 ms of 38 to 163 ms on attrs, flask and scrapy. Ruff says each
  warning about a config once per process, whichever config is read first, so an early search
  changed the warnings of projects with nested configs, and changed them from run to run. It
  needs a fixed rule first for which config warnings `rasp` prints.
- `rasp` reads nested ruff configs once before the run without saying their warnings. A
  deprecated setting in a nested config is therefore not reported, while ruff reports it.
- Faster memory functions for the musl build. A pure Rust crate (`radixox-mem` 0.7.0) brought the
  engine from 1.25 to 0.92 times the time of ruff, but it is days old and hardly used. It is not
  part of this branch.
