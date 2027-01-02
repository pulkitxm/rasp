# Steady type checks, part 5 (TYP5)

Work in progress. Base: branch one-settings-file-and-more-rules at 5a9b02bf.

## What is compared

rasp has no type checker of its own. Type errors reach the user in these ways, and each is compared with the tool run by hand:

- `rasp lint` runs `cargo clippy --workspace --all-targets --keep-going`
- `rasp lint` runs `go vet -json ./...` and has an untyped fallback
- `rasp lint` runs `dart analyze`
- `rasp lint` runs clang-tidy, which reports compile errors
- `rasp lint` with `type_aware` or `type_check` runs the project's `oxlint-tsgolint`
- tasks in rasp.toml run tsc, tsgo, vue-tsc, mypy, pyright, javac, kotlinc and swiftc behind a result cache

## Results

Being collected by four helpers (rust, go and C++, typescript, dart with python and the JVM).

Found so far, being repaired:

1. A cached `run` task never sees the packages in a virtual environment that is not on PATH (`.venv/bin/mypy`, `uv run`, pyright's `venv`). After a stub package changes, the task is still "passed" while mypy fails.
2. Variables that type checkers read are not in the key of a cached task, such as `CLASSPATH` and `JDK_JAVAC_OPTIONS`.
3. A configuration above the folder of a task with `cwd` does not count for a `run` task.
4. `go vet` names only the first type error of a package, and so did rasp. The compiler knows all of them.
5. Rust: a change in one crate that breaks a crate depending on it gave only a warning and exit 0 with `rasp lint a`, `--changed` and `--staged`. Go reports the same case as an error.
6. C and C++: clang-tidy stops after 20 compile errors in a file.
