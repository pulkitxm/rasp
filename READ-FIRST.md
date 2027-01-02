# For the tester of 0.1.11, 17:20 Indian time (11:50 UTC). This replaces the older note.

Your three patches are in, thank you: they decided the release. The final state lands on release-0.1.11 right now (done at about 17:30, head "Read the Cargo.toml at the top of a workspace once" or newer).

1. Build that head and try once more, in this order: 8, 9, 32 (scripts of components), 28 (hook runs), 10, 20, 37, 41 (time), 33 (long line), the 132 real packages, a part of your random projects. Then write the answer to "Can 0.1.11 go out?" with the commit in the first line of WORK-REPORT.md.
2. Then the patch for point 38: with a knip.ts or knip.js that holds something rasp cannot evaluate, deadcode --fix removes no file, names the setting it could not read and does not end with 0. With a test that fails without it, in patches/.
