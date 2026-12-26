NOT SAFE yet: the review of land-65 still runs. No fault found so far stops it for good; the repairs below belong on top.

# Review of land-65 (RV65)

Base: `wip-land-65` 9661a00fe on `main` ca7944cbe (`land-65` did not exist yet).

## Repairs, one commit each

1. **Leave C and Swift files alone while their ignore list cannot be read.** With a closed `.clang-format-ignore` or `.swift-format-ignore`, `rasp fmt` named the list, ended with 2, and had rewritten the listed files. The batch promises that no file is rewritten meanwhile, but its test left these two out.
2. **Change no file while an ignore file that may list it cannot be read.** The same with `.gitignore`, `.ignore`, `.raspignore`, `.git/info/exclude`, the excludes file and the config of git: `fmt`, `lint --fix` and `check --fix` changed the listed files. They are left alone now, only below the folder of the list, and named in the note about files that were not changed.
3. **Merge translations below an ignore file with a line that is no pattern.** New in this batch: `rasp i18n merge` ended with 2 when any `.gitignore` above held a line such as `[z-a]`, which git passes over.
4. **Find how many threads fit without trying every number.** With a limit on the address space, a huge `-j` was counted down one by one: `rasp files -j 4000000000` stood still.
5. **Leave SQL files alone while a list that may name them cannot be read.** A closed `.sqruffignore` was dropped without a word: `lint --fix` and `fmt` changed the listed file and ended with 0. A closed `.sqlfluffignore` was named, but the file was changed.
