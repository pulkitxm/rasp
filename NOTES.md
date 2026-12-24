# Choices made for the SQL dialects

- A file that `ansi` can read keeps the findings and the formatting of `ansi`, also in a project that shows another database. Reading every file of a Postgres project as `postgres` would change the findings of files that are checked today. The cost: `ansi` reads some broken Postgres as valid, for example `SELECT b FROM FROM u;`. Setting `dialect` closes that gap.
- In such a project, `rasp lint --fix` changes only blanks and the case of keywords in that file, because `ansi` adds words that other databases cannot read.
- The parser alone never decides for a database that a setting or a name contradicts. A broken file of a MySQL project stays unread instead of passing as `clickhouse`.
- The three lints that clippy gained in Rust 1.101 are allowed in the vendored oxc crates, which keep the code of their upstream.
- `rasp fmt --check` ends with 0 for a file that is not UTF-8, and `rasp lint` ends with 0 for a SQL file over `large_file_skip_byte_limit`. Both name the file. This was so before.
- A file that both Postgres and MySQL can read, with a `#>` or `#-` in a statement, stays unread when nothing in the project says which one it is. A guess would either miss code or change a comment.
- `SELECT a # b` counts as an operator only where a setting or a name shows Postgres. Comments with `#` are far more common, so a driver alone is not enough. In that case no fix moves text over the `#`.
