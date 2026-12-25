# Notes for the review of this branch

Decisions made on the way, each with its reason.

- **SQL findings that only 0.1.6 has.** Since #886 rasp reads a file that `ansi` cannot read in the dialect of its project.
  0.1.6 read such a file as `ansi`, lost its place and then asked for other indentation, spaces and case. Those findings are listed as known in `eval/wide.toml` with a count, so one more lost finding still fails the sweep.
- **Rules that read one column.** `AL02`, `AL09`, `CV03` and `ST08` now judge the columns of a templated file that hold no template part. They only report: a fix would rest on a stand-in for the template. A column is left alone when an earlier template part of its select may hide `FROM`, since it may then be a table. One case stays: a part right after an operator that holds both a value and `FROM`, as in `SELECT b + {{ c_and_from }}, t u`, is taken for a value.
- **`LT05` in `SET` statements and hints.** A line that is too long is reported again. In a hint, and in the `SET` statements of Spark, Databricks, Hive and Impala, rasp still changes nothing, since a break or a space there is part of the value.
- **`eval/gate.toml`** is that of main. The entries for #788 went away with #886.
- **`count` in `[[known]]`** counts lost findings per repo. A repo that was not compared keeps its entries and its counts.
- **Overlap.** The checks for private keys and links are also in #876. This branch holds the same commits and a few more.
- **clang-tidy findings that only 0.1.6 has.** They are the entries of #794 in `eval/wide.toml`, which came with #929. That change reads headers through the files that include them, so the entries and the header rule that this branch had for #784 are gone. The entries that came with #929 have no count. The 15 that this branch adds have one.
- **Keys apart from their header.** An OpenSSH key with a passphrase has a second line of almost only `A`. One such line in a row is now passed over when it is as wide as the first. More than one is not, since a redacted sample looks like that and the time for a file full of key starts would grow 40 times.
- **A repo where 0.1.6 gives no report** fails the sweep unless it has an entry. ghidra, metasploit-framework and swift have one, since `lint` of 0.1.6 can need more than the 600 seconds there.
- **Keys that are encrypted, or of PGP, apart from their header.** Their body is known by the `DEK-Info` line above it, or by the start of a PGP secret key packet. An encrypted body in a constant of its own is not found when it is more than 600 bytes from its `DEK-Info`, or when a `-----BEGIN` or `...` stands between them, since such a text looks like any other base64.
- **Seen on the way, not changed here.** `no-em-dash` reads the whole line again for each dash, so a line of 130 KB full of them takes seconds. The lines of a key below its first one are not masked when another rule or `rasp fmt --diff` shows them, as in 0.1.6.
