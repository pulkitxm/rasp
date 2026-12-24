# Notes: the smoke test of every command

Choices made where the brief left one open:

- A file that hit a time or memory limit, or that a linter could not read, fails the run with exit 2 and is named. A language whose SDK is not installed only warns when rasp found its files by itself, and the report says `incomplete`. It fails with exit 2 when the file was named on the command line. Without this, every mixed repository would fail on a machine that lacks one SDK.
- `go vet` and `cargo clippy` need a project that builds. When it does not, a run over the whole project warns and says `incomplete`, and a named file fails. `cargo clippy` goes on past a crate that does not build, so rasp names each crate that it did not reach.
- A protobuf file that needs a broken file cannot be linted, so it is always named, also when the broken file is reported next to it. In a project whose build adds imports, only a missing import and a name that is not found are left to the build. Every other error in such a file is a finding.
- A link that leads nowhere is skipped when it is named beside files that exist, and is an error when it is all that was named. Before, rasp then linted, and with `--fix` changed, the whole folder.
- A Vue or Astro script or style that does not parse stays as written with a warning, as Svelte components already did, and the rest of the file is formatted.
- `==` alone on a line marks a section in every HTML file except `.vue` and `.astro`, whatever parser the settings name. Text in an Astro or Vue file can wrap to such a line. In an HTML page a layout that would create one is not used, and the page stays as it was.
- The smoke test runs on Linux and Windows with the whole suite in ci.yml, and on macOS in smoke.yml, with the tests for stopped tools, because ci.yml tests macOS only after a merge.
- Swift formatting is not compared on Windows, where CI has no swift-format.

Found on the way and not changed:

- The nightly fuzz run also stops at `@import/**/url()` in SCSS. The branch `fuzz-comments-1` fixes it.
- A broken Go file outside every module is not vetted, and `rasp lint` does not say so.
- `[limits] timeout` does not stop `go vet`.
- A broken script or style in an HTML page stays as written without a warning, because templates put their own tags there.
- `rasp fmt -q` does not print the warning about a missing formatter. The exit code is the same.
- `buf format` accepts most files with a syntax error, so `rasp fmt` formats them as it does. `rasp lint` reports the error.
- A missing JavaScript file named with `rasp lint` prints the text of oxlint, also with `--output-format json`.
