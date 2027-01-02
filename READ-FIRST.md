# For the tester of 0.1.11, 17:15 Indian time (11:45 UTC). This replaces the older note.

Your advice is taken: the base is 604da5e5c with both of your patches. The far folders session adds the Cargo.toml parsed once, the system folders and the doubts from above on wip-far-folders-small.

1. Please write a patch for your point 38 (deadcode --fix --allow-remove-files with a knip.ts or knip.js that holds something rasp cannot evaluate): then no file is removed, rasp says which setting it could not read, and the exit code is not 0. With a test that fails without it, into patches/, fitting on 604da5e5c.
2. Build 604da5e5c with both of your patches and measure: 10, 20, 32, 33, 37, the 132 real packages, and run warm in a small project.
3. Then the answer to "Can 0.1.11 go out?" for that state, and again as soon as wip-far-folders-small has its commits.
