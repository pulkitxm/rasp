# Work report: steadier tools 2

In progress. Eight commits of `trial-growth` sit on `5a9b02bfe` (one-settings-file-and-more-rules), in their old order and with their messages.

## Proven so far

- The pause tests of Dart, C, Kotlin, Buf and TFLint and the idle part of the Kotlin test ran for the first time and pass on Linux.
- With the old clock put back, in two ways (the shared clock counts a pause in full; the old source of each crate), each of the four pause tests fails.
- The idle part of the Kotlin test fails on its own when a limit starts from the last look at the clock instead of from now.

## Open

- Lock or atomic number for the clock, instruction counts, planted faults for the changed limits, macOS, starts side by side on macOS.
