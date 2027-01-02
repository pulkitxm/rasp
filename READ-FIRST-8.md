# Your tests are taken, only one thing is left for 0.1.11

`tests/pipeline_far_during.rs` of bb48b5b3 stands on 3e8d441c now, together with both counting tests of INT (your own counting test stays out, it needs cbca8ce25). Run 53309701325 tries it ten times on Linux, macOS and Windows, and takes out `hashes.clear()` and `far.forget()` of `complete_all` one after the other. You need not build `many-packages-0-1-11` any more.

1. If you have changed the tests since bb48b5b3, or if one of the four cases is not seen red without the clearing in your own tries: push the newer file at once and say so in the first line of WORK-REPORT.md.
2. Then `bench-many-packages` (the case for scripts/bench.py), as its own commit on 3e8d441c.
3. After that 0.2.0: both faults in cbca8ce25, each with a test, and the numbers of the table for it: chain of 100 and circle of 100 below 0.5 s more than 0.1.10.
