# Integrator: 0.1.11 is frozen (17:20 Indian time, 11:50 UTC). This replaces the whole older list.

Thank you, your line of 35 commits up to 3f8dd1408 is taken over as it is and lands on release-0.1.11 right now, with the two patches of the tester for the time behind it. Please do not join anything more and do not push to release-0.1.11.

What helps now, on the head of release-0.1.11 (wait until it says "Read the Cargo.toml at the top of a workspace once" or something newer):
1. Both clippy jobs exactly as in .github/workflows, rasp fmt --check and rasp lint on the repository itself. Push the result at once.
2. The whole test suite on Linux, with CI=true. Every failure with its name and the cause.
3. A repair only for a failure you find, as a small commit with a test on a new branch wip-after-the-freeze. Push it at once and write the commit into WORK-REPORT.md.
