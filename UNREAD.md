# Files that cannot be read for a moment (tag FO)

Branch `unread-configs`: `few-open-files` f42e6d137 as one commit on main 027838e, and the fixes on top. It was built as a merge of f42e6d137 into 7db605702 and then moved to main, which differs from that base only in `tests/watch/unix.rs`.

## The rule

Every read of a project file, a config or a folder now has one of three ends:

1. The file does not exist: that is an answer, as before.
2. No file number is free (EMFILE, ENFILE), or the file was replaced at that moment (ESTALE): rasp waits and reads again.
3. The file exists and still cannot be read (no permission, an I/O error, the wait was in vain): rasp says `cannot read <file>: <why>; make it readable, or exclude it` and ends with exit code 2. A formatter leaves the files that the config decides about as they are.

The code for it is `crates/rasp-write/src/unread.rs` (`own_file`, `own_text`, `own_utf8`, `own_folder`, `folder_if_allowed`, `named`, `is_there`); walks wait in `crates/rasp-grep/src/ignore/unread.rs`. `src/skipped.rs` keeps the names for the summary.

## What was measured

Exit codes of the release build of the base and of this branch, on a small project for each file. "Closed" is `chmod 000` as a user that is not root. "I/O error" is `strace -e inject=openat:error=EIO` on that one file. "Full" is the same with `EMFILE` for the first opens, so the right answer is the one of the undisturbed run, in the column "Right".

| File | Command | Right | Before: closed | Before: I/O error | Before: full | After: closed and I/O error | After: full |
|---|---|---|---|---|---|---|---|
| `.clang-format` | `rasp fmt --check` (clang-format) | 1 | 2, named | 2, named | 2, named | 2, named | 1 |
| `.clang-format-ignore` | `rasp fmt --check` (clang-format-ignore) | 0 | 1, silent | 1, silent | 1, silent | 2, named | 0 |
| `.swift-format` | `rasp fmt --check` (swift-format) | 0 | 1, silent | 1, silent | 1, silent | 2, named | 0 |
| `.swift-format-ignore` | `rasp fmt --check` (swift-format-ignore) | 0 | 1, silent | 1, silent | 1, silent | 2, named | 0 |
| `.swiftlint.yml` | `rasp lint` (swiftlint) | 1 | 2, named | 2, named | 2, named | 2, named | 1 |
| `.swift-version` | `rasp lint` (swift-version) | 0 | 0, silent | 0, silent | 0 | 2, named | 0 |
| `.rubocop.yml` | `rasp lint` (rubocop) | 0 | 2, named | 2, named | 2, named | 2, named | 0 |
| `.ruby-version` | `rasp lint` (ruby-version) | 0 | 0, silent | 0, silent | 0 | 2, named | 0 |
| `Gemfile.lock` | `rasp lint` (gemfile-lock) | 0 | 0, silent | 0, silent | 0 | 2, named | 0 |
| `analysis_options.yaml` | `rasp fmt --check` (dart-options) | 0 | 2, named | 2, named | 2, named | 2, named | 0 |
| `pubspec.yaml` | `rasp fmt --check` (dart-pubspec) | 0 | 2, named | 2, named | 2, named | 2, named | 0 |
| `Cargo.toml` | `rasp fmt --check src` (rust-edition) | 0 | 2, named | 2, named | 2, named | 2, named | 0 |
| `rust-toolchain` | `rasp fmt --check src` (rust-toolchain) | 0 | 0, silent | 0, silent | 0 | 2, named | 0 |
| `rustfmt.toml` | `rasp fmt --check src` (rustfmt-toml) | 0 | 2, named | 2, named | 2, named | 2, named | 0 |
| `.tflint.hcl` | `rasp lint` (tflint) | 0 | 2, named | 2, named | 2, named | 2, named | 0 |
| `a.json` | `rasp lint` (tflint-file) | 0 | 1, named | 1, named | 1, named | 2, named | 0 |
| `mkdocs.yml` | `rasp fmt --check` (mkdocs) | 0 | 2, named | 2, named | 0 | 2, named | 0 |
| `package.json` | `rasp fmt --check a.astro` (astro) | 0 | 2, named | 2, named | 2, named | 2, named | 0 |
| `.github/workflows/b.yml` | `rasp lint .github/workflows/a.yml` (workflow) | 0 | 1, named | 1, named | 1, named | 2, named | 0 |
| `act/action.yml` | `rasp lint .github/workflows/a.yml` (action) | 1 | 0, silent | 0, silent | 0, silent | 2, named | 1 |
| `.github/actionlint.yaml` | `rasp lint` (actionlint) | 0 | 2, named | 2, named | 2, named | 2, named | 0 |
| `.hadolint.yaml` | `rasp lint` (hadolint) | 1 | 2, named | 2, named | 2, named | 2, named | 1 |
| `buf.yaml` | `rasp lint` (buf) | 0 | 2, named | 2, named | 2, named | 2, named | 0 |
| `.sqruff` | `rasp lint` (sqruff) | 0 | 2, named | 2, named | 2, named | 2, named | 0 |
| `package.json` | `rasp lint a.sql` (sql-manifest) | 0 | 2, silent | 2, silent | 2, silent | 2, named | 0 |
| `.oxlintrc.json` | `rasp lint` (oxlint) | 1 | 2, named | 2, named | 1 | 2, named | 1 |
| `oxlint-suppressions.json` | `rasp lint` (oxlint-suppressions) | 1 | 1, silent | 1, silent | 1 | 2, named | 1 |
| `b/.oxlintrc.json` | `rasp lint` (oxlint-nested) | 1 | 2, named | 2, named | 1 | 2, named | 1 |
| `pyproject.toml` | `rasp lint` (ruff) | 0 | 2, named | 2, named | 2, named | 2, named | 0 |
| `ruff.toml` | `rasp fmt --check` (ruff-toml) | 1 | 2, named | 2, named | 2, named | 2, named | 1 |
| `a/.gitignore` | `rasp lint a b` (gitignore-ruff) | 0 | 1, silent | 1, silent | 1, silent | 2, named | 0 |
| `a/.gitignore` | `rasp deadcode` (gitignore-dead) | 0 | 1, silent | 1, silent | 1, silent | 2, named | 0 |
| `.gitignore` | `rasp lint` (gitignore) | 0 | 1, silent | 1, silent | 1, silent | 2, named | 0 |
| `.raspignore` | `rasp lint` (raspignore) | 0 | 1, silent | 1, silent | 0 | 2, named | 0 |
| `rasp.toml` | `rasp lint` (rasp-toml) | 0 | 2, named | 2, named | 2, named | 2, named | 0 |
| `.editorconfig` | `rasp fmt --check` (editorconfig-sh) | 0 | 2, named | 2, named | 2, named | 2, named | 2, named |
| `.editorconfig` | `rasp fmt --check` (editorconfig-js) | 0 | 1, silent | 1, silent | 1, silent | 2, named | 0 |
| `.oxfmtrc.json` | `rasp fmt --check` (oxfmtrc) | 1 | 2, named | 2, named | 2, named | 2, named | 1 |
| `.prettierrc` | `rasp fmt --check` (prettierrc) | 1 | 2, named | 2, named | 2, named | 2, named | 1 |
| `.prettierignore` | `rasp fmt --check` (prettierignore) | 0 | 2, named | 2, named | 2, named | 2, named | 0 |
| `pom.xml` | `rasp fmt --check` (java-pom) | 0 | 1, silent | 1, silent | 1, silent | 2, named | 0 |
| `build.gradle.kts` | `rasp fmt --check A.kt` (kotlin-gradle) | 0 | 0, silent | 0, silent | 0, silent | 2, named | 0 |
| `composer.json` | `rasp fmt --check a.php` (php) | 0 | 0, silent | 0, silent | 0 | 2, named | 0 |
| `.shellcheckrc` | `rasp lint` (shellcheckrc) | 0 | 2, named | 0, silent | 0 | 2, named | 0 |
| `b.sh` | `rasp lint` (shell-source) | 1 | 2, named | 2, named | 1 | 2, named | 1 |
| `go.mod` | `rasp lint` (gomod) | 0 | 2, named | 2, named | 2, named | 2, named | 2, named |
| `index.html` | `rasp deadcode` (dead-html) | 0 | 2, named | 2, named | 0 | 2, named | 0 |
| `package.json` | `rasp deadcode` (dead-manifest) | 1 | 2, named | 2, named | 2, named | 2, named | 1 |
| `tsconfig.json` | `rasp deadcode` (dead-tsconfig) | 0 | 2, named | 2, named | 2, named | 2, named | 0 |
| `.github/workflows/a.yml` | `rasp deadcode` (dead-workflow) | 0 | 2, named | 2, named | 2, named | 2, named | 0 |
| `.husky` | `rasp deadcode` (dead-husky) | 0 | 2, named | 2, named | 2, named | 2, named | 0 |
| `src/main.rs` | `rasp deadcode` (dead-cargo) | 1 | 2, named | 2, named | 2, named | 2, named | 1 |
| `pyproject.toml` | `rasp deadcode` (dead-py) | 1 | 2, named | 2, named | 2, named | 2, named | 1 |
| `typos.toml` | `rasp spell` (typos) | 0 | 2, named | 2, named | 2, named | 2, named | 0 |

"named" means that some line of the output names the file as a problem, "silent" that none does. A JSON or YAML config that `fmt` also formats was named before for that reason alone: the files it decides about were still formatted without it. An exit code of 1 with "named" was a finding, not the word that the run is incomplete.

The two rows that still end with 2 in the last column are files that `shfmt` and `go` open themselves.

## Every place

"Dropped" means that the failure was ignored and the file counted as absent. "No wait" means that the failure was reported, but at the first refusal, so a moment without a free file number ended the run with exit code 2.

### Shared

| Place | What is read | Before | After |
|---|---|---|---|
| `src/config.rs` | which `rasp.toml` counts | a file that cannot be looked at counted as absent | it counts as there, and the read names it |
| `src/survey.rs` | `.gitignore`, `.ignore`, `.raspignore` in the walk of `check`, `lint` and `fmt` | dropped: ignored files were linted | waits, names the file, exit 2 |
| `src/engine/walk.rs` | ignore files above a path, `lib` of a virtualenv | dropped | waits, names the file |
| `src/engine/tracked.rs` | `.git` link and index, which decide whether a vendored folder is left out | dropped | waits, names the file |
| `src/engine.rs`, `src/jvm_package.rs` | folders with a vendored name | dropped | waits, names I/O errors; a folder that this user may not open is passed over |
| `src/skipped.rs`, `src/engine.rs::is_ignored_below` | `.raspignore`, `.ignore`, `.gitignore` for a single file | dropped without a word | waits, names the file |
| `src/keep.rs` | the folder beside a file with more than one name | dropped | waits, names the folder |
| `src/tools/mod.rs` | the walk behind each tool's own search, files read again after a fix | errors named, no wait | waits, names the file |
| `crates/rasp-grep/src/ignore` | ignore files and the ignore settings of git | dropped outside `rasp grep` | waits, names the file; `rasp grep` still prints what `rg` prints |
| `src/spell.rs` | `typos.toml` and the other configs of typos | no wait, no reason given | waits, gives the reason |
| `src/python.rs` | ruff configs above a path that turn `respect-gitignore` off | dropped | waits, names the file |

### Formatters

| Place | What is read | Before | After |
|---|---|---|---|
| `src/fmt/editorconfig.rs`, `src/fmt/discover.rs` | `.editorconfig` | dropped: files were rewritten with the default style | waits; else the files below it stay as they are, exit 2 |
| `src/fmt/discover.rs` | `.prettierignore` | no wait | waits |
| `src/fmt/discover.rs` | `mkdocs.yml`, `zensical.toml` | dropped: Markdown got the other list style | waits; else the pages stay as they are, exit 2 |
| `src/fmt/astro.rs` | `astro.config.*`, `package.json`, `pnpm-workspace.yaml` | dropped: `compressHTML` was guessed | waits; else the `.astro` files stay as they are, exit 2 |
| `src/tools/project_formatter.rs` | `pom.xml`, Gradle scripts, `.editorconfig` for Java and Kotlin | dropped: another formatter was chosen | waits; else the files stay as they are, exit 2 |
| `src/tools/rustfmt.rs` | `rust-toolchain`, the settings of rustup, the edition | toolchain dropped, edition without a wait | waits; else the files stay as they are, exit 2 |
| `src/tools/php_format.rs` | `composer.json`, the configs of mago | version dropped, configs without a wait | waits; else the files stay as they are, exit 2 |
| `src/tools/mirror.rs`, `src/tools/shell.rs` | `.editorconfig` and scripts that are copied for a program | no wait | waits |
| `crates/rasp-cfamily` | `.clang-format`, `.clang-format-ignore` | the ignore file dropped, the config without a wait | waits, names the file |
| `crates/rasp-swift/src/format` | `.swift-format`, `.swift-format-ignore` | the ignore file dropped, a config that cannot be read counted as absent | waits, names the file |
| `crates/rasp-dart` | `analysis_options.yaml`, `pubspec.yaml` | no wait | waits, names the file |

### Linters

| Place | What is read | Before | After |
|---|---|---|---|
| `src/tools/cfamily.rs`, `tidy_commands.rs`, `tidy_sources.rs` | `compile_commands.json`, `.clang-tidy`, build folders | dropped | waits, names the file |
| `src/tools/checkstyle_config.rs`, `checkstyle_compat.rs`, `java.rs`, `java_inputs.rs` | `pom.xml`, rule sets, suppressions, sources, folders with jars | dropped | waits, names the file |
| `src/tools/kotlin.rs`, `managed.rs` | sources and reports | dropped | waits, names the file |
| `src/tools/dart.rs`, `dart_fix.rs`, `dart_packages.rs` | `pubspec.yaml`, `analysis_options.yaml`, `package_config.json` | dropped | waits, names the file |
| `src/tools/docker.rs`, `crates/rasp-ci/src/docker` | Dockerfiles, `.hadolint.yaml` | no wait | waits |
| `crates/rasp-ci/src/actions` | reusable workflows and local actions | dropped: findings appeared or vanished | waits, names the file |
| `src/tools/golang.rs`, `golang/module.rs` | `go.mod`, folders of a package, use of cgo | dropped | waits, names the file |
| `src/tools/php.rs` | `composer.json`, `mago.toml`, first bytes of a file | dropped | waits, names the file |
| `src/tools/proto.rs`, `proto_roots.rs`, `crates/rasp-infra/src/buf` | `buf.yaml`, `buf.work.yaml`, imported files | dropped or no wait | waits, names the file |
| `src/tools/rubocop.rs`, `rubocop/partial.rs`, `ruby.rs`, `ruby_follow.rs`, `crates/rasp-ruby/src/config` | `.rubocop`, `.rubocop.yml`, `.ruby-version`, `.tool-versions`, `Gemfile.lock`, gemspecs, `.standard.yml`, `.erb_lint.yml`, inherited configs | mostly dropped: another Ruby version, another set of rules | waits, names the file |
| `src/tools/rust.rs`, `rust/*`, `rust_modules.rs`, `rust_scope.rs` | `Cargo.toml`, `.cargo/config.toml`, sources | dropped | waits, names the file; the search for sources passes over folders that cannot be entered |
| `src/tools/shell_places.rs`, `shell_sources.rs`, `shell_stage.rs` | `.shellcheckrc`, sourced scripts | dropped or no wait | waits, names the file |
| `src/tools/sql/config.rs`, `sql/dialect.rs`, `sql/dialect/project.rs`, `sql/limits.rs`, `sql/apart.rs` | `.sqruff`, `.sqlfluff`, manifests and neighbours that decide the dialect | the config without a wait, the rest dropped: another dialect was guessed | waits, names the file, also from the helper process |
| `src/tools/swift.rs`, `crates/rasp-swift/src/lint` | `.swiftlint.yml`, child configs, `.swift-version`, `Package.swift`, baselines | version dropped, configs without a wait | waits, names the file |
| `src/tools/terraform.rs`, `crates/rasp-infra/src/tflint` | `.tflint.hcl`, modules, files that `file()` and `templatefile()` open | the config without a wait, the rest dropped | waits, names the file |
| `src/tools/links.rs`, `lint_cache.rs`, `tool_key.rs` | linked pages, inputs of a cache key | dropped: a result could be stored for the wrong inputs | waits, names the file, does not store |
| `crates/rasp-ruff/src/discover.rs`, `commands/show_settings.rs` | `pyproject.toml`, `ruff.toml` in the walk | the whole walk was started again | also waits at the file itself |
| `crates/rasp-ruff/src/discover.rs` | `.gitignore` in ruff's own walk (two folders as arguments, or a list of files older than 200 ms) | dropped without a word: `rasp lint a b` reported ignored files | waits at the file, names it |
| `crates/rasp-oxlint/src/walk.rs`, `lint.rs`, `crates/rasp-oxc-config/src/walk.rs` | `.gitignore`, `.eslintignore` | dropped without a word | waits at the file, names it |
| `src/tools/sql.rs` | `.sqlfluffignore` | no wait | waits, names the file |
| `crates/rasp-oxlint/src/config_loader.rs`, `walk.rs` | nested oxlint configs | a folder that cannot be opened was skipped | waits, names the folder |
| `crates/rasp-oxc-config/src/discovery.rs` | the folder that may hold a config | a folder that cannot be listed had no config | the names are looked up one by one |
| `crates/rasp-oxc-linter` | `oxlint-suppressions.json` | dropped: findings appeared and vanished | waits, names the file |
| `crates/rasp-oxc-linter` | sources, inputs of type-aware rules | no wait | waits, names the file |

### Language server

| Place | What is read | Before | After |
|---|---|---|---|
| `crates/rasp-oxlint/src/lsp/server_linter.rs` | the walk for nested configs | a folder that cannot be opened was skipped | waits, then shows an error message that names the folder |
| `src/lsp/worker.rs`, `src/engine.rs::is_left_out` | the ignore files above an open file | dropped without a word: an ignored file got findings | waits at the file, names it |
| `src/lsp/worker.rs` | the saved file, to compare it with the open text | unreadable counted as "differs" | waits, and says that it cannot be read on disk |

### Deadcode

| Place | What is read | Before | After |
|---|---|---|---|
| `src/deadcode/discover.rs` | folders of a project | dropped | waits, names the folder |
| every walk of `src/deadcode` | `.gitignore`, `.ignore`, `.raspignore` | dropped without a word: `rasp deadcode` reported ignored files | waits at the file, names it |
| `src/deadcode/js/*` | `package.json`, `tsconfig.json`, HTML and PHP pages, workflows, `.husky`, `node_modules/.bin`, walks for sources | folders dropped, files named without a wait | waits, names the file |
| `src/deadcode/js/fix.rs` | files that a fix changes | an unreadable file counted as empty | waits, else it is an error and nothing is changed |
| `src/deadcode/python/*` | `pyproject.toml`, folders of an environment, metadata of packages | folders dropped, files named without a wait | waits, names the file |
| `src/deadcode/rust.rs` | manifests, members of a workspace, sources | dropped or no wait; `--fix` could remove a file it had not read | waits, names the file; a file that cannot be read is not removed |

## Decisions

- **A home folder that this user cannot enter holds no config.** With `HOME=/root` in a run as another user, every config of the user level fails with "permission denied". That is the same as no config. The same holds for `XDG_CONFIG_HOME`, `RUSTUP_HOME` and `CARGO_HOME`.
- **Programs are still looked for with a plain "is it a file".** A folder on `PATH` that cannot be entered holds no program for this user.
- **Folders above the project, and folders with a vendored name, are passed over without permission.** They are optional places, and to name them would make every run in such a place fail. Other errors in them are named.
- **Walks use the copy of the `ignore` crate in `rasp-grep`.** The crate itself drops every I/O error of an ignore file on purpose, so no caller can know that one was lost. The copy waits at the file and names it. `rasp-ruff`, `rasp-oxlint` and `rasp-oxc-config` now depend on `rasp-grep` (without PCRE2) and no longer on `ignore`. The tests of `rasp-ruff` compare its walk with the one of ruff, which still uses the crate.
- **`rasp grep` stays like `rg`.** It waits, but it does not end with 2 because of an ignore file.
- **A config that is not valid UTF-8** is read with replacement characters where the tool did so before, and is an error where it was one.
- **The cache of ruff** may fail to be read without a word: the only effect is that the file is checked again.
- **External programs** (go, shfmt, shellcheck, clang-tidy) open their configs themselves. rasp cannot wait for them, but it reports their error and ends with 2.
- **A config inside a folder that cannot be entered** is not guessed at. The walk names that folder, so the run ends with 2 for it; when git ignores the folder, nothing is said. A build folder that cannot be entered is passed over in the search for `compile_commands.json`.

## Checks

- `tests/unreadable_configs.rs`: 43 cases from the table above, each with `chmod 000`, with EIO, with EMFILE for the first two opens, and without the file; formatters do not rewrite a file while its config cannot be read; closed folders that git ignores, on `PATH` and as home change nothing.
- `tests/few_open_files.rs`: no config is lost with `ulimit -n`.
- `cargo test --workspace --no-fail-fast`, in four parts at once, without `rasp-oxc-*` and `rasp-oxlint` as in CI, on the tree before the move to main: integration tests 6019 passed, 7 failed, 12 ignored (they are ignored in the repository); 2878 unit tests and the doc tests passed. All 7 failures passed when run again on the final commit. Six of them send SIGINT, which a background shell ignores, and passed in the foreground. The seventh is `a_file_that_a_run_saw_in_between_two_equal_saves_is_checked_again`, which main has rewritten since. A fix to `rust_scope.rs` came while the first run was going, so that run did not cover it; the tests below ran with it.
- On the final commit, as root: `unreadable_configs`, `few_open_files`, `honest_files`, `file_changed_while_running`, `audit_fix`, `killed_runs`, `watch`, `go_parity`, `macro_shapes`, `fmt_unchecked`, all test programs for Rust (`fmt_rust_comments`, `lint_rust_workspaces`, `rust_fmt`, `rust_parity`, `rust_unchecked`, `rustfmt_origins`, `rustfmt_parity`), and `cargo test --no-default-features --bin rasp` pass.
- As a user that is not root: 34 test programs that take a permission away. On the final commit 33 pass. In `rust_unchecked` 69 of 70 pass; `rustup_installs_no_toolchain_unless_asked` starts the cargo whose path was compiled in, which is in the home of root here, so another user cannot start it. It passes as root.
- A comparison of the base with this branch, as a user that is not root, over 19 kinds of project with a closed `data` (ignored by git), `node_modules`, `vendor`, `target`, `.venv` and `.hidden` folder: only `deadcode` with a closed `.venv` says more than before, because the packages in it decide findings.
- `cargo fmt --all --check`, both clippy jobs of CI, and `cargo check --all-targets --target x86_64-pc-windows-msvc` pass. The Windows check used a stand-in for the C compiler, because this container has none for Windows.
- `scripts/bench.py count --limit 3`: the largest change is +0.6% (`lint cold`). This count and the measured table used a release build from just before the last fix, which only makes the search for Rust sources pass over closed folders.
- The tests of `rasp-oxc-config` are off in the repository. With them turned on for one run, all 38 pass. Those of the other `rasp-oxc-*` crates and `rasp-oxlint` do not compile, at the base either, and CI leaves them out.

Not checked: macOS and Windows at run time, and `swift-format` against the official one, because its image could not be downloaded here.

FIX READY 8c77a897bad55e09751d72f6363c8f792e02d6dc
