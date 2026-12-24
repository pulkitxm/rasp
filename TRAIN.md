#886 CLOSE superseded by 145a8ba3c, which is #886 itself, squashed into main while this train was built
#887 IN
#884 IN

Head shas merged: #887 5b277c9ee, #884 00ad8eab9, main 93ea6f24c. A later push to either branch is not in the train.

Choices:
- #884 and #886 disagreed on the exit code of `rasp lint` for a SQL file that could not be checked. The train keeps 2 from #884, also with `--exit-zero`, because an unchecked file must not look like a clean run. Two tests of #886 that expected 1 and 0 now expect 2.
- #886 kept the chosen SQL dialects in the memory of rasp, and #884 runs sqruff in another process. The train sends the dialect of rasp.toml with each request and the chosen dialect back with each reply.
- The newest commit of #887 did not build without the `sql` feature. The train fixes that.
- #904 holds the commits of #886 and more, and will conflict with this train in src/tools/sql.

TRAIN READY e854cfcda16b8327935f2dcb0e2c88a404c3a511
On e854cfcda, Rust 1.101.0: `cargo fmt --all --check` ok; `cargo clippy --workspace --all-targets --locked --exclude 'rasp-oxc-*' --exclude rasp-oxlint -- -D warnings` ok; `cargo test --locked --no-default-features --bin rasp` 607 passed; `cargo test --locked --bin rasp --test watch --test sql_crash --test sql_dialects` ok; `rasp --deny-warnings` and `rasp fmt --check` ok. On 0af61299f, the commit before it, which differs only in code for builds without the `sql` feature: `cargo clippy --locked -p 'rasp-oxc-*' -p rasp-oxlint -- -D warnings` ok; the binaries of `cargo test --workspace --locked --exclude 'rasp-oxc-*' --exclude rasp-oxlint` with the parity tools of CI: 497 of 498 pass, and the one failing test, every_command_warns_about_unreadable_paths in hostile_trees, fails only because this container runs as root and passes as an ordinary user; `python3 -m unittest discover -s eval` ok; typos ok; `npm run build` in site/ ok (`npm ci` ran on 3c3538afd). Not run here: Windows, macOS, coverage, `cargo package`, the license check and the speed comparison.
