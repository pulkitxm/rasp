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
- The files around a file do not speak against a setting or a name. They do go before a driver, because in a repository with several packages the driver is often that of another package. They also do not keep the parser from trying other databases: files with `::` look like Postgres in a DuckDB project. So a broken file that only its neighbours show as Postgres can pass as another dialect, when it is valid there and has a keyword of a database.
- A project with drivers of several databases gets only their dialects and close relatives from the parser.
- `settings` alone is no sign of `clickhouse`, because many projects have a table with that name. `SETTINGS name =` is one.
