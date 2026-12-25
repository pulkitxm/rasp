# Notes for the review of this branch

Decisions made on the way, each with its reason.

- **SQL findings that only 0.1.6 has.** Since #886 rasp reads a file that `ansi` cannot read in the dialect of its project.
  0.1.6 read such a file as `ansi`, lost its place and then asked for other indentation, spaces and case. Those findings are listed as known in `eval/wide.toml` with a count, so one more lost finding still fails the sweep.
- **Rules that read one column.** `AL02`, `AL09`, `CV03` and `ST08` now judge the columns of a templated file that hold no template part. They only report: a fix would rest on a stand-in for the template. A column is left alone when an earlier template part of its select may hide `FROM`, since it may then be a table. One case stays: a part right after an operator that holds both a value and `FROM`, as in `SELECT b + {{ c_and_from }}, t u`, is taken for a value.
- **`LT05` in `SET` statements and hints.** A line that is too long is reported again. In a hint, and in the `SET` statements of Spark, Databricks, Hive and Impala, rasp still changes nothing, since a break or a space there is part of the value.
- **`eval/gate.toml`** is that of main. The entries for #788 went away with #886.
- **`count` in `[[known]]`** counts lost findings per repo. A repo that was not compared keeps its entries and its counts.
- **Overlap.** An earlier state of this branch landed with #928 as #876. Its files were taken from this branch in the merge. The entry of #928 for repos whose `lint` exits with 2 stays as it is.
- **The 684 repos that #928 added to `eval/repos.toml`** were compared with `check` and with all of `lint`. The entries for their lost findings are from there.
- **clang-tidy findings that only 0.1.6 has.** They are the entries of #794 in `eval/wide.toml`, which came with #929. That change reads headers through the files that include them, so the entries and the header rule that this branch had for #784 are gone. The entries that came with #929 have no count. The 15 that this branch adds have one.
- **Keys apart from their header.** An OpenSSH key with a passphrase has a second line of almost only `A`. One such line in a row is now passed over when it is as wide as the first. More than one is not, since a redacted sample looks like that and the time for a file full of key starts would grow 40 times.
- **A repo where 0.1.6 gives no report** fails the sweep unless it has an entry. ghidra, metasploit-framework and swift have one, since `lint` of 0.1.6 can need more than the 600 seconds there. Droid-ify has one for `spell`.
- **Folders that are vendored now.** Since #881 every spelling of `third_party` and `3rdparty` is skipped like `vendor`, secrets in it too. This is documented, so findings lost there are listed by folder name for each command, and a loss outside of these folders still counts. Whether `secrets` should look into vendored folders is a decision for the owner.
- **Keys that are encrypted, or of PGP, apart from their header.** Their body is known by the `DEK-Info` line above it, or by the start of a PGP secret key packet. An encrypted body in a constant of its own is not found when it is more than 600 bytes from its `DEK-Info`, or when a `...` or the `-----BEGIN` of something else than a private key stands between them, since such a text looks like any other base64.
- **Seen on the way, not changed here.** `no-em-dash` reads the whole line again for each dash, so a line of 130 KB full of them takes seconds. The lines of a key below its first one are not masked when another rule or `rasp fmt --diff` shows them, as in 0.1.6.
- **Large Java files.** Checkstyle and PMD start with the quick compiler of Java, which is slower for a generated file of several hundred KB, up to the time limit. A run that holds a file of more than 128 KB gets the full compiler.
- **C code in a shell file.** A quote that a line before the first `#include` or `#define` leaves open now marks a script, whatever command or assignment holds it. Such a file without a `#!` line was taken for a shader and left out without a word.
- **Certificates near an encryption field.** The start of an X.509 certificate of version 3 is read as public text, like that of a public key.
- **`CP03` in a ClickHouse query that Spark reads too.** `sparksql` is tried first, so such a query gets the finding on `uniqExact` again, as 0.1.6 gave it. No fix changes the name.
- **Entries of the known list for every repo** are reported as gone when only repos with a known failure were not compared.
