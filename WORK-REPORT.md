NOT SAFE yet: the last runs of the review still go on. `land-65` is right only together with the repairs below, which belong on top.

# Review of land-65 (RV65)

Base: `wip-land-65` 02cf89da0 on `main` 6d9502287 (`land-65` did not exist while this was written). The review began at 9661a00fe on `main` ca7944cbe and followed every later state.

## Repairs, one commit each, each with a test that fails without it

1. **Leave C and Swift files alone while their ignore list cannot be read.** With a closed `.clang-format-ignore` or `.swift-format-ignore`, `rasp fmt` named the list, ended with 2, and had rewritten the listed files. The batch promises that no file is rewritten meanwhile, but its test left these two out.
2. **Change no file while an ignore file that may list it cannot be read.** The same with `.gitignore`, `.ignore`, `.raspignore`, `.git/info/exclude`, the excludes file and the config of git: `fmt`, `lint --fix` and `check --fix` changed the listed files. They are left alone now, only below the folder of the list, and named in the note about files that were not changed.
3. **Merge translations below an ignore file with a line that is no pattern.** New in this batch: `rasp i18n merge` ended with 2 when any `.gitignore` above held a line such as `[z-a]`, which git passes over.
4. **Find how many threads fit without trying every number.** With a limit on the address space, a huge `-j` was counted down one by one: `rasp files -j 4000000000` stood still.
5. **Leave SQL files alone while a list that may name them cannot be read.** A closed `.sqruffignore` was dropped without a word: `lint --fix` and `fmt` changed the listed file and ended with 0. A closed `.sqlfluffignore` was named, but the file was changed.
6. **Promise no change from the cache while a list cannot be read.** After repair 2, a kept result of `fmt` still said "would reformat" where a fresh run says "not fixed".
7. **Test refused threads with the same answers in CI**, and **in GitHub Actions**. A test of this batch failed in every run with `CI=true`, because `rasp doctor` asks for its lock file there. Since #1034 the variable `GITHUB_ACTIONS` counts as well, so the tests take both away. This would have failed in CI.
8. **Open no file outside of the project that a proto file imports.** `import "/etc/shadow"` was looked up as a root for other imports, and since this batch the failed read ended the run with 2 and asked to make `/etc/shadow` readable. On `main` such a file was read in silence.
9. **Ask nobody to open a workflow outside of the project.** The same for `uses: ./../../x.yml` in a workflow. The finding of actionlint about it stays.
10. **Name no unreadable config that a nearer one replaces.** A closed `.shellcheckrc`, or with a cache a closed `.clang-format`, ended the run with 2 although a nearer file of that name decides and the tool never opens the outer one.
11. **Keep the answers for Python files of the run that makes the cache folder.** With the cache inside the project (`RASP_CACHE_DIR=.cache`, or `cache-dir` in the config), rasp took its own new folder for a change by somebody else and threw the answers of the first run away. The result was right, the second run did all work again. Release builds, 24 projects each: see "Numbers". It also made the test `an_unchanged_file_is_checked_only_once` of `main` fail now and then.

One more fault was found here and by the session of `land-65` at the same time, which repaired it in the same way (02cf89da0): the new test `an_answer_comes_once_its_thread_has_ended` parked a thread inside of the panic hook, and the harness of the tests then waited for that hook for good. It hung with and without `--nocapture`, so CI would have ended after 20 minutes with a timeout. No command of rasp can hang this way: ruff sets its hook before the first file is formatted (tried with `fmt`, `check`, `watch --fix --fmt` and the language server on a file that crashes the MDX parser).

## How the review went

- Every changed line of the difference to `main` was read once, then the resolution of the merge with #1034 (1,567 lines) against both sides, and every later commit. The merge is right: no side lost a repair, and the code that came with #1034 follows the rules of this batch for reads, folders and threads.
- `REPORT.md` of `wip-land-65` stands in the place of the public report. **Whoever lands the batch has to run `git checkout origin/main -- REPORT.md`.** This branch does not touch it.
- A trial merge with `wip-joined-65` (9bda459af, with #1046) has no conflict in a file of these repairs. The four conflicts are between the two states of land-65.

## Tried in order to break it

- 43 kinds of closed config, with and without a cache: each is named and ends with 2.
- Every ignore list closed, 21 kinds of files, with a warm cache: no file changed by `fmt`, `lint --fix`, `check --fix`, `spell --fix`, `deadcode --fix`.
- About 2,000 random edits (content, times, permissions, renames), each compared between a run with the cache and one without: see "Limits".
- Limits on open files, address space and processes in steps: right answers, or the limit is named with exit code 2.
- 5,600 new random schedules of late, merged and lost file events, 6,000 random scripts for the wake-ups: no work left behind.
- Paths that point outside of the project in 29 kinds of config: repairs 8 and 9 came from this.
- Closed outer configs behind nearer ones, 37 cases: repair 10 came from this.
- `main` against the batch on the whole rasp repository: the same answers from check, spell, fmt, lint, deadcode, i18n, loc, files, workspaces, schema, grep and env.

## Limits that stay

- An **empty** config that cannot be read is answered from the cache without being named: its length tells its content, so the answer is right. A fresh run names it.
- `.ruby-version`, `Gemfile.lock` and `.editorconfig` in the folder where rasp runs are named when closed, also when a nearer one exists: rasp does read them for the working folder.
- `rasp lint --threads 4000000000` stands still, on `main` as well.
- `rasp deadcode` does not follow `.raspignore`, on `main` as well.
- The number of repeated `io:` lines of ruff about a bad pattern differs between a cached and a fresh run, on `main` as well.

@NUMBERS@
