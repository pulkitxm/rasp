# Steady type checks, part 5 (TYP5)

NOT FINISHED. The session was asked to end (WRAP-UP.md). Another session continues from here. There is no READY line.

- Branch: wip-steady-type-checks-5. `steady-type-checks-5` itself was never pushed.
- Base: one-settings-file-and-more-rules at 5a9b02bf. 16 repairs, each one commit, lie on top.
- **Nothing in READ-FIRST.md is done.** It reached the branch at 10:43 UTC and I saw it only at 11:04, when I was told to end. All its points are open, so the file stays.

## What went wrong in this session

My script for the safety copies pushed with force without looking at what it replaced. It pushed over two commits of somebody else: 82a123f9 (READ-FIRST.md, at 10:44 UTC) and e63b1f4a (WRAP-UP.md, at 11:04 UTC). The rule was never to do that. Both commits are parents of this branch again and both files are back unchanged. All pushes since then are plain ones.

A helper's `cargo fetch` in a project that asks for `rust-src` moved the shared stable toolchain of this container from 1.100 to 1.101.0. Everything after 08:22 UTC was built with 1.101.0.

## What is compared

rasp has no type checker of its own. Type errors reach the user through `rasp lint` (cargo clippy, go vet, dart analyze, clang-tidy, oxlint with oxlint-tsgolint) and through cached `run` tasks (tsc, mypy, pyright, javac, kotlinc, mvn and others).

## The repairs (done, each with a test that fails without it)

| Commit | What was wrong |
|---|---|
| 083fdf76 | Go: only the first type error of a package was told |
| 82a9ff03, 5f723340 | C and C++: errors after the 20th in a source or a header were dropped without a word |
| c90613b9 | Rust: a change in one crate that breaks another crate gave a note and exit 0 with a path, `--changed` and `--staged` (READ-FIRST 4 says it now goes too far) |
| 9d87c592 | Rust: a clippy.toml added after the first run was never read |
| dd1df5f6 | `rasp watch` missed errors in dependent files when rasp.toml asks for types |
| f777365c | A `lint` step that reads types stayed a cached pass after installed types changed |
| 78ac9142 | oxlint-tsgolint that stops in the middle of its report gave "no problems" |
| 34315f2d | `tsc` stayed a cached pass after other npm packages were installed |
| be5db202 | `tsc` stayed a cached pass after a tsconfig outside of the folder changed (READ-FIRST 8: the new base has its own follower, keep only that one) |
| 66c2bf1c, 7e95dc1c | Packages of a virtual environment that is not on the PATH, and packages built again with the same version, did not count |
| 3d416f17 | `CLASSPATH`, `JDK_JAVAC_OPTIONS`, `PYRIGHT_PYTHON_FORCE_VERSION` and others did not count |
| 6976a149 | Configs in the folders above a task, such as mypy.ini, did not count |
| ac4d1022 | The versions of mypy, pyright and kotlinc and the settings at home did not count |
| dde8a0fd | Files that pyrightconfig.json extends did not count |

The tests of 083fdf76 need `RASP_PARITY_GO`; without it they pass without checking anything. Here they ran with it.
For the last six rows the tests were seen to fail with the base, not with the commit just before them.

## The comparison: 117 projects, not all of them complete

| Part | Projects | Comparisons | Planted errors | Binary | Result |
|---|---|---|---|---|---|
| Rust, clippy | 28 | 788 | 230, all as clippy has them (15 behind cfg(windows), told by neither) | base | 10 differing lines, judged no fault or listed as open |
| Go, go vet | 26 | 12 steps each | 232; go vet reaches 87, the compiler 127, rasp told 125 | repaired | none missing by file and line; the 2 missing in the count are believed to be one error with two columns, not looked up |
| C and C++, clang-tidy | 5 | 11 steps each | 30 errors in one file | base | same except for the error limit; not repeated with the repair |
| TypeScript, oxlint with types | 24 | 532 | 202 in oxlint, 202 in rasp | base and repaired mixed | no fault; part of the interceptors differences is not checked one by one |
| TypeScript, tsc tasks | 11 of the same | 134 | part of the steps | repaired | no wrong exit code or error |
| Dart, dart analyze | 20 | | 320, all found | base, two with 0.1.10 | no fault |
| Python, mypy tasks | 11 | | changes in 4 projects only | first form of the repairs | one open point (below) |
| Java and Kotlin tasks | 3 | | source changes | first form of the repairs | same |

The tables for each project are in patches/rust-result.md, go-result.md, ts-result.md, dart-result.md and pyjvm-result.md. Move what is wanted into this report before patches/ is deleted.

Many projects have fewer than ten planted errors, as small ones or ones with few kinds of code took no more.

## Checks on this branch

- `cargo fmt --all --check`: clean.
- `cargo clippy --all-targets -- -D warnings`: clean on the combined branch.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`: FAILED in the dependency psm, whose assembler file the `cc` of this container cannot read. It never reached the code of rasp, so nothing is known about Windows.
- **No test was run on the combined branch.** Each part ran the tests of its area in its own tree:
  - Rust: rust_unchecked 90, honest_lint_real 65, rust_parity 56, result_cache 27, rust_killed_fix 7, lint_rust_workspaces 3, lint_cache 1, all passed.
  - Go, C and C++: 218 in 10 files passed.
  - TypeScript: pipeline_around 7, pipeline_upstream 13, pipelines 28, pipeline_outputs 3, workspaces 16, workspace_graph 7, watch 94, lint_watch 3, oxlint_incomplete 9, oxlint_js_config 10, oxlint_js_plugins 7, oxlint_named_files 2 passed; oxlint_parity 61 of 63 (`help` and `help_short` fail with the base too, as the npm start script of oxlint was used).
  - Python and JVM, on top of the TypeScript commits: pipeline_inputs 56, pipeline_around 7, pipeline_outputs 3, pipeline_upstream 13, pipelines 28, workspaces 17, workspace_graph 7, docs_match 3, 74 unit tests passed.

## Not done

1. Every point of READ-FIRST.md, and the move onto wip-settings-with-all-reviews.
2. `cargo test --workspace --no-fail-fast`, and the tests that take a permission away as a user that is not root.
3. `scripts/bench.py count`. The release builds were stopped. One debug measurement of a warm `rasp run` gave +0.2% for the last six commits alone, which says nothing about the limit of 3%.
4. tsgo, vue-tsc, swiftc and Gradle with public projects; pyright only with made-up ones.
5. macOS, Windows, the daemon.
6. patches/ holds the older safety copies of the helpers. All their code is in the commits above.

## Open points besides READ-FIRST.md

- Rust: a source file replaced by one with an older time (`cp -p`, unpacking) is called clean, as by cargo itself. Lint a crate, write an error into src/lib.rs, `touch -d '1 hour ago' src/lib.rs`, lint again.
- Rust: a denied lint in code generated into OUT_DIR gives a note and exit 0, where clippy fails.
- Rust: a run on one file asks only the workspace of that file.
- Go: with a missing `go:embed` file or module rasp gives a note and exit 0, go vet exits 1, and type errors in that package are not told.
- Dart: a fake dart that prints only "Unhandled exception" on stderr and exits 0 gives "clean". Not seen with the real one.
- Python: a package changed by hand with the same version and without direct_url.json does not count, nor does a file in a folder outside that MYPYPATH or mypy_path names.
- TypeScript: in the language server an open b.ts keeps its old type findings after a.ts is saved, until b.ts is edited. `tsc -b` with `outputs` that leave out *.tsbuildinfo can leave an old .d.ts.
- micromark: rasp ran `tsc --build` again where a cached result was expected. The answers were right; the reason is not known.
- `--changed`, `--staged` and a path show only the given files for TypeScript and C. Errors that the change causes elsewhere are not shown; this should stand in the docs.

## For the release notes, once it is finished

rasp now tells every type error of a Go package and of a C or C++ file, names the crates that a changed crate breaks, reads a clippy.toml that was added later, and runs a cached type check task again when packages, compiler variables or configs outside of the folder of the task change.
