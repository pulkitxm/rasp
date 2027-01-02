# pyjvm (and dart) - in progress
General pipeline faults found (first seen with 0.1.10 on made-up projects; being repaired by this helper in branch part-dart, tree /home/user/work/dart/tree; do not repair twice):
1. A cached run task never sees packages installed in a virtual environment that is not on PATH (.venv/bin/mypy, activate, uv run --no-sync, python_executable, pyright venv, Makefile/script): stale "passed". (src/pipeline/programs.rs, machine.rs)
2. Variables that tools read and the key does not hold: CLASSPATH, JDK_JAVAC_OPTIONS, _JAVA_OPTIONS, JAVA_OPTS, MAVEN_ARGS, GRADLE_USER_HOME, PYRIGHT_PYTHON_FORCE_VERSION ... (machine.rs READ_BY_TOOLS)
3. A config above the folder of a task with `cwd` (mypy.ini, pyproject.toml, tsconfig.base.json in the root) does not count for a run task. (mod.rs shared_by_packages / workspaces GLOBAL_FILES)
4. mypy's config in the home folder, kotlinc's build.txt, type checkers named only in a Makefile.
