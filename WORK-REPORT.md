# STR2: strict means strict, and rasp lints itself

Work in progress. Base: one-settings-file-and-more-rules at 5a9b02bf.

Done so far:

- The 10 commits of strict-means-strict-3 and rasp-lint-clean-3 are on top of the base, kept apart.
- Two clippy errors of the first commit (disable_directives.rs:351 and tests/biome_ignores.rs) are repaired in that commit. A trial switch from the environment (RASP_TRIAL_WITHOUT_SHIPPED) is gone from the second commit, not only from the fourth.
- Strict also turns on the 38 HTML rules that Biome 2.6.4 has on by default.
- A test shows that strict reads tracked secrets behind .gitignore and that [files] exclude wins. The base finds none of them.
- The guide of rasp lint names the 46 rules that only Biome has on by default, and a test compares the list with the table.
- Ruby tests: 357 of 357 pass with RuboCop 1.93.0.
- Site tests: 197 pass with Chromium. WebKit cannot be downloaded here.
- scripts/verify-install.sh 0.1.10 prints the same before and after, with and without bsdtar.

Open: full test run, clippy of each commit, counts, comparison with Biome, check against the YAML and Markdown branch.
