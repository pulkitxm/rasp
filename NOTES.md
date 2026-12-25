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

## Notes on merging main into linear-time-2

Choices made where both sides had changed the same code.

- **Python files.** Main's session, surveys and whole-run memory stay. The hand-over of found files that this branch had built is gone, because the session does the same work. Lint and format keep separate cache files, so a whole run and a run on one named file share what `rasp fmt` knows, and the two commands never write the same file.
- **Markdown named as Python.** `rasp fmt --extension md:python page.md` formats the page as Python, and only as Python, and reports a page that is not valid Python. Main's session had left it out, and this branch had formatted it a second time as Markdown.
- **Notebooks nested too deep.** `rasp fmt` refuses them like Python files, with the same limits, because this branch no longer fails the whole run when large stacks do not fit under a memory limit.
- **A folder named like a Markdown file.** Main's rule stays: the files in it are formatted, with its own settings, and a folder that cannot be read is named and makes the run fail.
- **Whole-run memory under a memory limit.** When there is no room for the smallest thread stack, a run is not remembered, so a file refused there is named every time. An answer from a run without the limit is still used, because that run read every file.
- **Cached formatters.** Results of the built-in gofmt and SQL formatters are cached by content and settings. Rust keeps the cache that main gave it. Terraform and Buf are not cached, because main formats them inside the process. The tests that ran an outside `terraform` are gone with it.
- **Files that need formatting are cached.** A second `rasp fmt --check` counts them without formatting again, and formats again only to show or write a change.
- **Counts of changed lines.** One counter, `rasp-diff`, serves the summary and the diff. It gives the same counts as the `similar` crate.
- **Names that are not valid UTF-8.** An outside tool that cannot take such a name gets the other files, and the file is named. Terraform, Protobuf, Swift, Docker and workflow files are linted inside the process, whatever their name. Checkstyle and PMD keep main's stricter report, which is a failure.
- **License notices.** The vendored Markdown parser and the port of `similar` are now components of their own in `packaging/licenses/components.toml`, and each crate holds the notice it needs.

### The second merge

- The formatter for Rust, new on main, starts a thread for each file. It now takes the stack that a memory limit leaves, one thread at a time under such a limit. When no thread can start, `rasp fmt` stops with an error. Before, it took this as "no module is skipped" and formatted files that `#[rustfmt::skip] mod` leaves out.
- The settings of a Swift file are looked up under its real folder name, also when that name is not UTF-8.
- Not done: under a tight limit (`ulimit -v`), a run over many files can still run out of memory and abort. The exit code is not 0, each file is either untouched or fully formatted, and a `.rasp-*.tmp` file can stay behind.

### The third merge

- The port of RuboCop, new on main, allows 1000 levels of nesting on the stack of its caller, then starts a larger one. When a memory limit makes that stack smaller, the 1000 levels shrink with it, as for scripts and Python.
- Ruby files whose names are not UTF-8 are linted, because main reads them inside the process.
- Under a memory limit rasp now uses one heap of the C library instead of two. The second one took 64 MiB as soon as they were free, so a run could fail under a limit a little above one that was enough.
