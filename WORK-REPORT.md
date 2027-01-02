# Work report: a green wide sweep for 0.2.0

Work in progress. Base: one-settings-file-and-more-rules at 5a9b02bf.

## Faults of rasp that are repaired

1. **oxlint stopped for a whole repository** (polarsource/polar, lightdash/lightdash, astral-sh/ruff). `clients/.oxlintrc.json` sets `typeAware`, no config lies above it, and oxlint refused the run: no script was checked. rasp now leaves out the options of a whole run that stand in the topmost configs, names them and checks the files. An option that would have made the run stricter (`typeAware: true`, `denyWarnings: true`, `maxWarnings`, `respectEslintDisableDirectives: false` and so on) leaves the run incomplete, exit 2; a value that changes nothing is a warning. Below another config the options stay an error. Section in DIVERGENCES.md. Tests: `tests/oxlint_incomplete.rs`. Measured with lightdash: in its 9 packages rasp reports 173 findings, the official oxlint started in each folder (with `typeAware` off, as the package for it is not installed) the same 173.
2. **`rasp deadcode` did not read Flow** (react/react, facebook/react, react/create-react-app). A script that is no JavaScript is read once more with types, also where `--fix` decides about `export {};` and where aliases of a config are read. In react/react 153 of the 267 files that were not read are read now. Another 53 were never reached before and are named now, so 167 stay unread. The files called unused went from 851 to 584. In create-react-app 13 became 5, two dependencies are no longer called unused by mistake (settle-promise, source-map), and the 8 new findings were each looked up and are right. Tests: `tests/deadcode_flow.rs`.
3. **Errors of a Go dependency came in another order every time** (milvus-io/milvus). go vet builds packages side by side, and rasp passed the errors on as they arrived, up to three times each. They are sorted now and told once. Test: `tests/go_tidy_order.rs`.
4. **A Dockerfile with a Python first line was read as Python** (GoogleCloudPlatform/kubernetes-engine-samples). New in 0.2.0, which reads files without an extension by their first line: four findings of hadolint were lost and the file was called unreadable. Dockerfile, Containerfile, Makefile, GNUmakefile and Justfile now go by their name alone. Tests: `tests/scripts_without_an_extension.rs` and `crates/rasp-write/src/script.rs`. The project has no failure any more.
5. **The reason of a failed CMake build was hidden** (ente/ente). rasp showed the command of more than a thousand characters in place of `Could NOT find Vulkan`. Test in `src/tools/rust/trouble.rs`.

Each repair has a test that fails with the program from before it.

## The manifest

- **calogica/dbt-expectations is gone.** metaplane/dbt-expectations serves the same commit.
- **Files that no tool can read** are named, each with its true reason.
- **Swift**: 0.2.0 gives up six rules for code that rasp fmt writes (commit "Accept in rasp lint what rasp fmt writes for Swift"). The new entries hold the exact numbers of each project; every line was compared with that layout.
- **ente/ente** gives another error in a second run because the build script of llama-cpp-sys-2 does: cargo without rasp, started twice, shows the same.

## The notes of the independent reader (READ-FIRST.md)

1. Nested oxlint options: right, repaired as in point 1 above.
2. `deadcode --fix` and Flow: right, repaired as in point 2 above.
3. swift-algorithm-club, `opening_brace`: not split. The reason with SlowSort.swift was true against 0.1.6. Against 0.1.10 none of the 45 lost lines is in SlowSort.swift, and all 45 have the layout that the entry names.
4. Moving onto wip-settings-with-all-reviews: not done. The task names one-settings-file-and-more-rules or main as the base. `git merge-tree` with 7547e0f3 shows no conflict.

## What 0.2.0 reports newly

- Most new findings are those of scripts without an extension. In 12 projects with 495 such shell scripts rasp reports 2063 findings and ShellCheck 0.12.0 the same 2063.
- microsoft/mssql-docker: two `#!/bin/sh` scripts with `&>` are named by `rasp fmt --check`; `&>` is no part of sh, so this is right. pyenv/pyenv: python-build reads its own lines and is left alone on purpose. github-linguist/linguist: samples in Python 2.
- The new findings of repeated keys in JSON in jasontaylordev/CleanArchitecture and discourse/discourse were looked up and are right.

## Proof

- `scripts/bench.py count` against the base, both built as in CI: between -0.1% and +1.0% for all 31 commands (watch +1.0%, deadcode js +0.3%), size -0.0%.
- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: ok.
