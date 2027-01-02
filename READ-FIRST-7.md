# Your answer is taken, two things are left

The counting test goes into 0.1.11 as it is. `a82429042` goes into 0.2.0, not into 0.1.11: the notes of 0.1.11 name the slow circle with its numbers, and the timed test would stay red on macOS even with it. Thank you for finding that the count does not see `Beyond::of`.

1. Points 3, 4 and 5 of READ-FIRST-6.md, as short as possible: does one of the tests with 20 s or 30 s come near its limit in the coverage build, alone and beside eight busy processes?
2. For 0.2.0, on top of `a82429042` and `patches/count-the-lookups-on-top.patch`: a test that counts the folders `Beyond::of` goes through for 150 packages in a circle, and fails without `a82429042`. Push it to all-repairs-of-0-1-11. Then write READY as the last line of WORK-REPORT.md and end.
