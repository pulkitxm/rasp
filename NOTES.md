# Notes: the smoke test of every command

Choices made where the brief left one open:

- A file that hit a time or memory limit, or that a linter could not read, fails the run with exit 2 and is named. A SQL file that rasp found by itself gives exit 1, as before, and `--exit-zero` forgives it. A language whose SDK is not installed only warns when rasp found its files by itself, and the report says `incomplete`. It fails with exit 2 when the file was named on the command line. Without this, every mixed repository would fail on a machine that lacks one SDK.
- `go vet` and `cargo clippy` need a project that builds. When it does not, a run over the whole project warns and says `incomplete`, and a named file fails. `cargo clippy` goes on past a crate that does not build, so rasp names each library, program or test that it did not reach, also when only the unit tests of a library were not built.
- A protobuf file that needs a broken file cannot be linted, so it is always named, also when the broken file is reported next to it. In a project whose build adds imports, only a missing import, and the errors about names and types that it can cause, are left to the build. Every other error in such a file is a finding.
- When none of the named files exists, `rasp lint` fails and touches nothing else. Before, it linted, and with `--fix` changed, the whole folder. A link that leads nowhere is still skipped beside JavaScript files that exist.
- A link whose target has another file type, such as `Dockerfile -> notes.txt`, is linted under its own name. The tools that rasp runs next to Ruff and oxlint never change a file through such a link.
- A Vue or Astro script or style that does not parse stays as written with a warning, as Svelte components already did, and the rest of the file is formatted.
- `==` alone on a line marks a section in every HTML file except `.vue`, `.astro` and `.component.html`, whatever parser the settings name. Text in an Astro or Vue file can wrap to such a line. In an HTML page a layout that would create one is not used, and the page stays as it was.
- The smoke test runs on Linux and Windows with the whole suite in ci.yml, and on macOS in smoke.yml, with the tests for stopped tools, because ci.yml tests macOS only after a merge.
- Swift formatting is not compared on Windows, where CI has no swift-format.

Found on the way and not changed:

- `rasp lint --staged` in a subfolder gives Ruff and oxlint every staged file of the repository, and the other linters only those of the subfolder. The report counts only the second group.
- When clippy builds only a part of a workspace, the unit tests of a library with `test = false` are called not built, also when its `bench` is off too and cargo never builds them. Code behind `any(test, feature = "x")` counts as code for tests, also when another crate turns the feature on.
- When both the code and the unit tests of a crate fail to build, and at least one denied lint was found, `rasp lint` runs clippy a second time without the tests, to know if the code was linted. It asks for the examples too, because cargo then turns on the features that dev-dependencies ask for, as in the first run.
- When clippy builds only a part of a crate, a file whose module a macro declares is called not linted if any program or library in its folder was not built.
- `rasp lint -- -a.py`, with `--` before every other argument, reads `-a.py` as an option. `rasp lint ./-a.py` works.
- A script that does not parse in an Astro component is moved to the right with the rest, so the text inside its template literals changes. The warning says that it stays as written.
- An example or program whose `required-features` are off is not linted, and `rasp lint` does not say so.
- In a file with a missing import that the build adds, a wrong type of an option is left to the build too, because buf words it like one that the import causes.
- The nightly fuzz run also stops at `@import/**/url()` in SCSS. The branch `fuzz-comments-1` fixes it.
- A broken Go file outside every module is not vetted, and `rasp lint` does not say so.
- `[limits] timeout` does not stop `go vet`.
- A broken script or style in an HTML page stays as written without a warning, because templates put their own tags there.
- `rasp fmt -q` does not print the warning about a missing formatter. The exit code is the same.
- `buf format` accepts most files with a syntax error, so `rasp fmt` formats them as it does. `rasp lint` reports the error.
- `rasp lint --fix` changes the target of a link to the same file type, also when it is outside the folder that was named.
- A Rust file that no crate uses, and a file whose name is not UTF-8 when rasp finds it by itself, are not linted, and `rasp lint` does not say so.
- `rasp lint lost.js a.py`, where `lost.js` is a link that leads nowhere, prints the raw reports of oxlint and Ruff.
- A missing JavaScript file named with `rasp lint` prints the text of oxlint, also with `--output-format json`.
