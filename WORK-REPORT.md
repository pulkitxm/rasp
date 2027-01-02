# check-the-new-base (WK3)

**State: work in progress.** Base: `origin/settings-with-all-reviews` (8274f3c7). Each number is written here as soon as it exists. What the base itself changed stands in its own report: `git show 8274f3c7:WORK-REPORT.md`.

## The numbers of the checks

| Check                                                                                  | State    | Result                           |
| -------------------------------------------------------------------------------------- | -------- | -------------------------------- |
| `cargo fmt --all -- --check`                                                           | 8274f3c7 | clean                            |
| `python3 -m unittest discover -s eval`                                                 | 8274f3c7 | 299 passed                       |
| test_test_parts, test_clippy_elsewhere, test_publish_crates, test_kotlin_sources       | 8274f3c7 | 9, 3, 5 and 4 passed             |
| `scripts/check-version.sh`                                                             | 8274f3c7 | passed                           |
| `node --test .github/actions/app-token/*.test.cjs`                                     | 8274f3c7 | 31 passed                        |
| Every tool of `.github/actions/parity-tools`                                           |          | installed, Swift and Go included |
