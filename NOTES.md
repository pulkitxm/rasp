# Choices made for the SQL dialects

- A file that `ansi` can read keeps the findings and the formatting of `ansi`, also in a project that shows another database. Reading every file of a Postgres project as `postgres` would change the findings of files that are checked today. The cost: `ansi` reads some broken Postgres as valid, for example `SELECT b FROM FROM u;`. Setting `dialect` closes that gap.
- In such a project, `rasp lint --fix` changes only blanks and the case of keywords in that file, because `ansi` adds words that other databases cannot read.
- The parser alone never decides for a database that a setting, a name or the driver of the project contradicts. A sign in the SQL does so only when the SQL points there more than to that database. A broken file of a MySQL project stays unread instead of passing as `clickhouse`.
- The three lints that clippy gained in Rust 1.101 are allowed in the vendored oxc crates, which keep the code of their upstream.
- `rasp fmt --check` ends with 0 for a file that is not UTF-8, and `rasp lint` ends with 0 for a SQL file over `large_file_skip_byte_limit`. Both name the file. This was so before.
- Several sessions worked on this lane at the same time. This branch holds both: the choice of a dialect by proof and the rules for `#`, and the care for strings with escaped quotes, the types of ClickHouse and the calls in `ORDER BY` of SQLite. Where both sides changed `rasp lint --fix` for a file that `ansi` can read, one place now decides, in `without_a_dialect`.
- When a sign points to `clickhouse`, `rasp lint --fix` changes the case of no type and no function, whichever dialect reads the file in the end.
- A file that both Postgres and MySQL can read, with a `#>` or `#-` in a statement, stays unread when nothing in the project says which one it is. A guess would either miss code or change a comment.
- `SELECT a # b` counts as an operator only where a setting or a name shows Postgres. Comments with `#` are far more common, so a driver alone is not enough. In that case no fix moves text over the `#`.
- The files around a file do not speak against a setting, a name or a driver. When nothing else shows the database, they stand for it: a file that this database cannot read then stays unread. A project with two drivers gets only their dialects and close relatives from the parser. This leaves a few more files unread, but no broken file passes as SQL of a database that the project does not use.
- `settings` alone is no sign of `clickhouse`, because many projects have a table with that name. `SETTINGS name =` is one.
