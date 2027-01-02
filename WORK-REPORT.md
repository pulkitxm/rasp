# Own commands start nothing (OWN5)

Work in progress. Design: src/pipeline/own.rs reads the command of a task strictly; when it holds only rasp commands (and git ls-files piped into xargs), the key counts what the built-in step counts, otherwise everything as before.
