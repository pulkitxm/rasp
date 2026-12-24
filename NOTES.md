# Choices made for the SQL dialects

- A file that `ansi` can read keeps the findings and the formatting of `ansi`, also in a project that shows another database. Reading every file of a Postgres project as `postgres` would change the findings of files that are checked today. The cost: `ansi` reads some broken Postgres as valid, for example `SELECT b FROM FROM u;`. Setting `dialect` closes that gap.
- In such a project, `rasp lint --fix` changes only blanks and the case of keywords in that file, because `ansi` adds words that other databases cannot read.
- The parser alone never decides for a database that a setting, a name, the files around a file or the driver of the project contradicts, and neither does a weak sign in the SQL. A broken file of a MySQL project stays unread instead of passing as `clickhouse`.
- The three lints that clippy gained in Rust 1.101 are allowed in the vendored oxc crates, which keep the code of their upstream.
- `rasp fmt --check` ends with 0 for a file that is not UTF-8, and `rasp lint` ends with 0 for a SQL file over `large_file_skip_byte_limit`. Both name the file. This was so before.
- Two sessions worked on this lane at the same time. This branch holds both: the choice of a dialect by proof and the rules for `#`, and the care for strings with escaped quotes, the types of ClickHouse and the calls in `ORDER BY` of SQLite. Where both sides changed `rasp lint --fix` for a file that `ansi` can read, one place now decides, in `without_a_dialect`.
- When a sign points to `clickhouse`, `rasp lint --fix` changes the case of no type and no function, whichever dialect reads the file in the end.
