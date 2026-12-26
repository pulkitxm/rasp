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
- `rasp lint` asked the file system up to three times on one thread for each file it had just seen in
  its walk, and looked up every folder above each file: about 10,000 calls on pydantic.
- With `fix = true` in the config or `--fix`, `rasp lint` parses each clean file twice while the
  cache is on. That is about a fifth of the engine time there. A run without fixes first would
  repeat or lose warnings and slow down files with fixes, so this stays.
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
- Ruff takes its file list from the walk of rasp. It walks itself when the paths on the command line
  are not one folder spelled as ruff spells it, when the walk is older than 200 ms, with
  `respect-gitignore = false`, and when it would enter a folder that rasp left out. Nested configs
  are found in parallel and read one after the other, so their warnings have a fixed
  order. When ruff walks itself, the order depends on its threads as before.
- The file kinds of the walk are used again in `rasp lint`.
- The arguments of `fmt` and `lint` go to ruff without the command line parser of rasp.
- The nesting depth is counted in the tokens of the parse that `fmt` does anyway. The exact
  scan is left for files with more than 500 levels, more than 3,000 signs that can nest or more than
  1 MiB, for files that do not parse, for notebooks and for `--range`.
- `rasp fmt` parses its output again for every notebook it would change, and for every Python file it
  would change that holds a `#`, a `*`, a `:=`, an f-string or a t-string. Before, it did so only for
  files with a `*`. Ruff 0.17.7 moves a comment out of parentheses that it removes, and valid code
  such as a statement `a() if (  # why` became a syntax error. For Python 3.14 it removes the
  parentheses of `except (A := B, C):`, which needs them. The second parse makes up about an eighth
  of the instructions of a first `fmt` of files that are not formatted yet, too much to do it for
  every file. The list of signs comes from tests, not from a proof: 67,000 generated files without a
  `#`, a `*`, an f-string or a t-string were formatted with two to six configs each, and only the
  `except` with `:=` did not parse.

### Measured

First runs with an empty cache in ms, release build with fat LTO for musl, ruff 0.17.7, hyperfine,
median of 5, 4 cores. Each folder holds the Python files, notebooks and configs of the project.

| project    | lint main | lint now |  ruff | fmt main | fmt now |   ruff |
| ---------- | --------: | -------: | ----: | -------: | ------: | -----: |
| aiohttp    |      87.1 |     70.0 |  85.9 |     99.5 |    84.5 |   62.7 |
| attrs      |      32.2 |     23.1 |  24.2 |     30.7 |    25.3 |   21.3 |
| black      |     293.7 |    197.4 | 632.0 |    476.8 |   369.0 |  332.9 |
| celery     |     113.9 |    100.4 | 141.1 |    438.6 |   452.7 |  320.8 |
| click      |      43.3 |     30.1 |  28.1 |     46.3 |    29.8 |   24.5 |
| django     |     361.8 |    323.4 | 409.1 |    327.0 |   301.6 |  207.2 |
| fastapi    |      94.4 |     79.2 |  72.1 |    109.9 |   104.8 |   67.4 |
| flask      |      39.0 |     25.7 |  21.2 |     37.2 |    30.5 |   25.6 |
| httpx      |      27.0 |     19.9 |  17.8 |     27.2 |    22.5 |   20.5 |
| pandas     |     432.3 |    371.0 | 341.6 |    457.0 |   438.9 |  355.8 |
| poetry     |      79.0 |     74.2 |  60.7 |     88.3 |    78.0 |   50.2 |
| pydantic   |     122.6 |     98.2 |  86.1 |    152.0 |   120.2 |   89.5 |
| pytest     |      99.3 |     78.6 |  67.2 |     90.5 |    86.3 |   60.1 |
| requests   |      31.1 |     19.5 |  19.6 |     31.8 |    27.4 |   23.8 |
| rich       |      51.8 |     37.2 |  42.0 |     50.3 |    43.1 |   30.4 |
| scrapy     |     109.2 |    100.0 | 101.3 |     90.1 |    87.1 |   71.4 |
| sqlalchemy |     437.3 |    378.0 | 725.2 |    700.6 |   688.3 |  519.2 |
| starlette  |      31.4 |     26.2 |  24.1 |     33.2 |    30.9 |   22.0 |
| sympy      |     308.9 |    315.1 | 282.7 |   2783.6 |  2873.6 | 2262.1 |
| typer      |      51.1 |     35.1 |  29.3 |     48.5 |    39.1 |   29.2 |

The geometric mean of `rasp` to ruff went from 1.18 to 0.93 for `lint` and from 1.49 to 1.31 for
`fmt --check`. A first run of `lint` is still slower than ruff on 11 of the 20 projects, one of
`fmt --check` on all 20. Repeated runs take 0.16 and 0.32 times as long as ruff. One of 40 is slower:
`fmt --check` on black, which is never remembered because of a notebook that is no JSON.

What is left of a first run of `fmt` is the engine itself. On one thread and on pydantic the ruff
engine built for musl takes 210 ms to format, the release of ruff for glibc 184 ms and the release of
ruff for musl 218 ms.

### Known

- When rasp is killed or aborts, warnings about files behind an unfinished file are lost.
- `lint` says no warning about a config when the root config has `respect-gitignore = false` or an
  `extend` key: the walk that asks ruff for ignored files reads it first and says nothing.
- On Windows the walk of rasp and ruff most likely spell the folder in two ways. Ruff then walks
  itself as before. This was read in the code, not measured.
- A Python block in Markdown gets the layout of ruff even when that no longer parses.
- Ruff 0.17.7 changes the meaning of some rare code while it still parses, and `rasp fmt` does the
  same, as before this branch. `with ((a, b)):` becomes `with (a, b):`, `with ((a := b),):` loses the
  comma that makes it a tuple, `"\1" "1"` becomes `"\11"`, and a comment `# coding: latin-1` below
  three empty lines moves to the first line, where Python obeys it. In a notebook, the empty lines
  between `!ls \` and the next statement go away one per run, until the statement is part of the
  command. A comparison of the syntax trees before writing would find most of these.
- Older than this branch: a named pipe `p.py` stops `rasp lint`. `fmt --check m.pyx` ignores
  `extend-include`. `lint` of a link to a folder with a broken config exits with 0.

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
