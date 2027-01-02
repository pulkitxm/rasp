# Work report: a green wide sweep for 0.2.0

Work in progress. Base: one-settings-file-and-more-rules at 5a9b02bf.

## What was wrong and what changed

1. **oxlint stopped for a whole repository** (polarsource/polar). `clients/.oxlintrc.json` sets `typeAware`, there is no config above it, and oxlint refused the run: no script was checked. rasp now leaves the options of a whole run out of the topmost configs when nothing lies at the top, names them in a warning and checks the files. Below another config they stay an error. Test: `tests/oxlint_incomplete.rs`, 1 of its 2 new tests fails with the old program.
2. **`rasp deadcode` did not read Flow** (react/react, facebook/react, react/create-react-app). A script that is no JavaScript is now read once more with types. In react/react 153 of the 267 files that were not read are read now. Another 53 were never reached before and are named now, so 167 stay unread. The files called unused went from 851 to 584. In create-react-app 13 became 5, two dependencies are no longer called unused by mistake (settle-promise, source-map), and the 8 new findings were each looked up and are right. Test: `tests/deadcode_flow.rs`.
3. **Errors of a Go dependency came in another order every time** (milvus-io/milvus). go vet builds packages side by side, and rasp passed the errors on as they arrived, up to three times each. They are sorted now and told once. Test: `tests/go_tidy_order.rs`, fails with the old program.
4. **calogica/dbt-expectations is gone.** metaplane/dbt-expectations serves the same commit.
5. **Files that no tool can read** are in the manifest, each with its true reason.
6. **Swift**: 0.2.0 gives up six rules for code that rasp fmt writes (commit "Accept in rasp lint what rasp fmt writes for Swift"). 59 new entries hold the exact numbers of 48 projects.

## Proof

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`: ok.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`: ok. This container has no C compiler for Windows, so the C parts of dependencies were replaced by empty objects; the Rust code is checked in full.
- All 941 test programs of `cargo test --workspace`, four at a time: 925 passed, 16 failed because knip, prettier and other programs to compare with were missing. With the versions that CI installs, these 16 and 61 others that compare with programs or touch this area passed: 77 of 77.
- As a user that is not root: `tests/honest_files.rs` 30 of 30, and 36 other files that take a permission away. One test of them failed, `rustup_installs_no_toolchain_unless_asked`, because the Rust of this container lies in the closed home folder of root.
- `scripts/bench.py count` against the base, built as in CI: between -0.4% and +0.3% for all 31 commands (deadcode js +0.3%), size -0.0%.

## Still open

- Flow syntax that TypeScript does not have (`import typeof`, `opaque type`, `?() => void`, casts such as `(x: any)`) is still not read. Such files are named and the command ends with exit 2, as before.
- The report of sweep 52614222761 could not be read: its host is blocked in this container. Only the public annotation was. All failures were reproduced here.
