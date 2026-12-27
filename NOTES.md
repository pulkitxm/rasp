# Notes on merging main into linear-time-2

Choices made where both sides had changed the same code.

- **Python files.** Main's session, surveys and whole-run memory stay. The hand-over of found files that this branch had built is gone, because the session does the same work. Lint and format keep separate cache files, so a whole run and a run on one named file share what `rasp fmt` knows, and the two commands never write the same file.
- **Markdown named as Python.** `rasp fmt --extension md:python page.md` formats the page as Python, and only as Python, and reports a page that is not valid Python. Main's session had left it out, and this branch had formatted it a second time as Markdown.
- **Notebooks nested too deep.** `rasp fmt` refuses them like Python files, with the same limits, because this branch no longer fails the whole run when large stacks do not fit under a memory limit.
- **A folder named like a Markdown file.** Main's rule stays: the files in it are formatted, with its own settings, and a folder that cannot be read is named and makes the run fail.
- **Whole-run memory under a memory limit.** When there is no room for the smallest thread stack, a run is not remembered, so a file refused there is named every time. An answer from a run without the limit is still used, because that run read every file.
- **Cached formatters.** Results of the built-in gofmt and SQL formatters are cached by content and settings. Rust keeps the cache that main gave it. Terraform and Buf are not cached, because main formats them inside the process. The tests that ran an outside `terraform` are gone with it.
- **Files that need formatting are cached.** A second `rasp fmt --check` counts them without formatting again, and formats again only to show or write a change.
- **Counts of changed lines.** One counter, `rasp-diff`, serves the summary and the diff. It gives the same counts as the `similar` crate.
- **Names that are not valid UTF-8.** An outside tool that cannot take such a name gets the other files, and the file is named. Terraform, Protobuf, Swift, Docker and workflow files are linted inside the process, whatever their name. Checkstyle and PMD keep main's stricter report, which is a failure.
- **License notices.** The vendored Markdown parser and the port of `similar` are now components of their own in `packaging/licenses/components.toml`, and each crate holds the notice it needs.

## The second merge

- The formatter for Rust, new on main, starts a thread for each file. It now takes the stack that a memory limit leaves, one thread at a time under such a limit. When no thread can start, `rasp fmt` stops with an error. Before, it took this as "no module is skipped" and formatted files that `#[rustfmt::skip] mod` leaves out.
- The settings of a Swift file are looked up under its real folder name, also when that name is not UTF-8.
- Not done: under a tight limit (`ulimit -v`), a run over many files can still run out of memory and abort. The exit code is not 0, each file is either untouched or fully formatted, and a `.rasp-*.tmp` file can stay behind.

## The third merge

- The port of RuboCop, new on main, allows 1000 levels of nesting on the stack of its caller, then starts a larger one. When a memory limit makes that stack smaller, the 1000 levels shrink with it, as for scripts and Python.
- Ruby files whose names are not UTF-8 are linted, because main reads them inside the process.
- Under a memory limit rasp now uses one heap of the C library instead of two. The second one took 64 MiB as soon as they were free, so a run could fail under a limit a little above one that was enough.

## The fourth merge

Main brought the daemon, `rasp watch`, `rasp lsp`, the Dart port, `audit --fix` and SQL in a process of its own. Main removes its own `NOTES.md` once a branch has landed, so only the notes of this branch are left here.

- **Settings of SQL files in the cache key.** This branch read them inside rasp, where a config that makes sqruff panic would now end the whole run. The process for SQL reads them and answers with their hash. It also says whether a file asked the project for its dialect, since such a result is not kept.
- **Threads of the process for SQL under a memory limit.** This branch lets glibc use one heap there, so the stacks alone could fill the address space and leave nothing for the work. A further thread, for a file or for a piece of one, now starts only when a stack and 64 MiB for each running thread still fit.
- **Files that rasp leaves out by design.** When rasp cannot tell under a memory limit whether a Rust file is left out, the file is not excused and stays named.
- **Nesting limit of `audit --fix`.** It uses the limit of `rasp fmt`, which gets lower with the stack.
- **Stacks of `rasp lsp`.** Main starts the shared threads while it prepares the command line, with small stacks. The nesting limits of this branch count on large ones, so that work now runs on large stacks and an editor gets the same findings for a deeply nested script as `rasp lint`.

## The fifth merge

Main brought `rasp ci`, files whose content or layout is kept, its own linear lexer, JSON reports and line rules, and a check that threads could start.

- **How threads start.** `rasp_write::start_workers` of main starts the shared threads of oxlint, ruff and the walk, now with the large stacks of this branch. They and the threads of the formatter share the rule for how many to start, and both start fewer under a memory limit. A test of main expected `rasp fmt` to stop where 64 large stacks do not fit. It gives way to the tests of this branch, where rasp goes on with fewer.
- **Python files that are nested too deep.** Main has its own list of files that ruff could not check. The refused files of this branch now go through it, so they are named in every output format. The exit code is 2 for `--diff`, `--fix-only` and `--add-noqa`, and 1 elsewhere, where the file has a finding.
- **Rules, reports and comments.** Where main had made the same code linear, its version stays. The tests that compared this branch with the code before it are gone for `src/comments.rs` and `src/rules.rs`, since main changed what those find. The macOS job of this branch is gone too: main runs every test on macOS. `tests/hard_inputs` still measures both. In the new lexer of main, runs of quotes, `#` and `$` took quadratic time, which is fixed here. Template literals in comments are still read without a limit on their depth.
- **Names that are not UTF-8.** This branch checks such files where the tool can take them, so main no longer refuses them all. The others are named, and the exit code is now 2 as on main.
- **Results of linters in the cache.** The key of a file holds what main put in it and the hash of its sqruff settings.
- **`rasp deadcode`.** A script or a Python file that is nested too deep still stops the analysis before anything is removed. For a script in a `.vue`, `.svelte`, `.astro` or `.mdx` file the lower limit of main comes first: rasp names the file, goes on, and removes nothing.

## The sixth merge

Main brought its work on `rasp watch`, on process numbers and on runs with few open files. Six files conflicted. Three only name what each side exports, and three are pages of the site. The pages name the results that this branch keeps, for SQL findings and Go and SQL formatting, next to those that main added, for clang-tidy, C, C++, PHP and Swift.

## The seventh merge

Main brought honest counts of fixes, safe recovery of a killed Rust fix, and settings that are followed everywhere. One list of exported names conflicted. `rasp check` and `rasp spell` now start their threads with the same function as the other commands, so they get the large stacks of this branch as well. Main tested a refused thread with a `RUST_MIN_STACK` larger than the memory. These threads choose their own stacks here, so that setting no longer stops the two commands and they give the right answer. The test for a refusal now uses a tight `ulimit -v`, where both still name the threads and exit with 2.

## The eighth merge

Main repaired faults it found on public projects. Two places conflicted. In `rasp deadcode`, a notebook is now read as main reads it, with the lines of IPython, after the check of this branch for code that is nested too deep. In templates, the comments in a script that main follows are counted next to the backslashes that this branch counts, one character at a time.

## The ninth merge

Main made rasp safe against hostile projects, repaired Windows paths and counts fixes truthfully. Eleven files conflicted.

- **`rasp-ignore` comments.** What main now accepts stays: a colon after the marker, the end of a comment or a closing quote next to a rule, and reasons after `--`. Main reads the rest of the line again for every marker on it, which takes quadratic time. This branch reads each line once. `src/engine/before.rs` compares it with the code of main on random texts. One difference stays: the name of a `custom/` rule of more than 128 bytes that has `rasp-ignore` in it is not read when it touches the marker.
- **Scripts that are nested too deep for `rasp lint`.** Main added a check of its own with the same limit and the same words. The check of this branch stays, because it looks at each script of a file and follows a memory limit. It used to pass over the end of a file, and let more than 20,000 levels of short words like `await` through there. The estimate of main now decides how long that end may be, so the limit is exact. Such a file has a finding, so every report shows it, and it now also counts as unchecked, so the exit code is 2 as on main. The same now holds for a script with too many cases in `switch` statements. A script that is only imported by a linted file, and not linted itself, changes nothing.
- **JSON5 files that are nested too deep.** The check of main stays, with the limit that this branch lowers together with the stack.
- **Stacks of the shared threads.** Main raised them to 64 MiB. This branch already starts them with that much or more, and with less only when a memory limit is tight, where its nesting limits go down too.

## The tenth merge

Main says what the environment, schema, translation, audit and unused code checks could not read, and repairs Markdown. Four files of the Markdown formatter conflicted.

- **Labels behind `$$`.** The parse of main that hides them now also runs when this branch folds many tag lines at once, so both ways read the same text.
- **Data between tags.** Main looks for nested data from each `{% tag %}` to its end, which takes quadratic time when many tags share one end. This branch finds all nested lines of a file once and looks them up. A test compares both on random texts.

## The eleventh merge

Main keeps the meaning of code in every fix and names what it could not read. Six files conflicted.

- **Types of scripts whose names are not UTF-8.** Both branches had added the same helper. The one of main stays.
- **Stacks of the shared threads.** Main now uses large stacks only when they take a quarter of a memory limit at most. This branch already keeps to that share, so its code stays.
- **Notebooks in `rasp deadcode`.** Main names a notebook that does not parse. The check of this branch for code that is nested too deep comes before that.
- **Comments inside a fix.** Main compares each comment with all others. This branch first looks for them in their order, in one pass, which is enough for almost every fix that keeps them.

## The twelfth merge

Main formats shell scripts inside rasp, lints the scripts in other files, and compares Protocol Buffers files with an older state. Seven files conflicted, four of them documents and settings.

- **Shell scripts that are nested deep.** Main reads a script with more than 48 levels on a thread with a stack of 1 GiB. Under a tight memory limit that thread does not start, and a script with 91 levels was named as deeper than 10,000. Under any memory limit the thread now takes 64 MiB, or less when that does not fit, as elsewhere in this branch, so 625 levels or fewer are read. Main reads up to 10,000 where 1 GiB fits. A script beyond the limit is named with the limit that was used, and the exit code is 2. A thread that cannot start at all is an error of the run, so it is never kept in the cache. A small stack for one script does not lower the limits of the other files.
- **`rasp-ignore` in Terraform files.** The rules of rasp for Terraform ask the parser of this branch, which reads each line once.
- **Scripts in other files, below a folder whose name is not UTF-8.** Only the text of such a script goes to shellcheck, so these files are linted like others.
- **Unused Terraform locals.** `rasp lint --fix` of main lints a folder again for each link of a chain of locals that only use each other, which takes quadratic time. It stays: 1,000 links take 11 s with a debug build, and real chains are short.
- **Downloads ahead of formatting.** Main dropped them together with shfmt, so the version of this branch, which read each file only once for them, is gone too.
- **Scripts with thousands of findings on one line.** The place of each finding is counted from the start of its line, which takes quadratic time in rasp. It stays, because shellcheck itself is slower on such a line: for 4,000 findings it takes 7.6 s, and a debug build of rasp 1.9 s.
