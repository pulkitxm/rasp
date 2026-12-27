NOT SAFE to release without this branch: train-69 is already in main (6d95022, #1034), and there `lint --fix` and `fmt` still change what some code does (repairs 1 to 7, 10 and 13 below) and names of rules reach the terminal raw (8). With this branch on top of main everything found is repaired and tested, and the branch itself is safe to merge.

# Review of train-69 (RV69)

Base of the difference: `origin/train-67-2` (02b0571). Reviewed: `origin/train-69`, first at ed69aeb and then, because the branch moved during the review, also the two commits after it up to 5ee8a9d.

While the last tests ran, the batch went to main as one commit, 6d95022, with exactly the files of 5ee8a9d. So the 13 repairs were put on top of main. The files after that are the same, byte for byte, as those that were tested on top of 5ee8a9d.

## Repairs on this branch, one commit each

Every test named here was run against the binary of train-69 without the repairs and failed there, and passes here.

| # | Fault in train-69 | Repair | Test |
| --- | --- | --- | --- |
| 1 | `unicorn/no-useless-spread` wrote `returnObject.keys(x)` for `return[...Object.keys(x)]`, and removed copies that fill holes or read a getter | A blank before the value; such copies stay | js_fix_keeps_meaning: a_repair_keeps_the_word_before_it_apart, a_copy_that_fills_holes_or_reads_getters_stays |
| 2 | `unicorn/prefer-single-call` joined `push` calls on a destructured part of an array, such as a router | Only a variable that holds the array itself counts | calls_of_push_on_a_part_of_an_array_stay_apart |
| 3 | `unicorn/prefer-class-fields` gave the value of `this.#bar` to the public `bar`, and wrote a second member beside `accessor bar` | Private and public names are two; no repair beside an accessor | a_private_field_and_a_public_one_of_the_same_name_are_two |
| 4 | `unicorn/prefer-dom-node-dataset` wrote `dataset.a1` for `data-a-1`, another attribute | Only a dash before a letter is removed, as browsers do | a_dash_before_a_digit_or_a_dash_stays_in_the_name |
| 5 | `unicorn/prefer-query-selector` changed names with an escape and split a class at a no-break space | Such names stay as they are | a_name_is_put_in_a_selector_as_it_is |
| 6 | `unicorn/require-module-specifiers` dropped the `;` of `export {};` that the next line needs | The `;` stays | the_end_of_the_statement_before_an_empty_export_stays |
| 7 | `unicorn/prefer-at` wrote `new a.at(-1)()`, a TypeError, and `at` for `charAt`, which gives `undefined` for an empty text | No repair behind `new`; `charAt` is only a suggestion, as in the plugin for ESLint | at_is_not_written_where_it_does_another_thing |
| 8 | The new warning about `jsPlugins` printed names of rules raw, so a project could send escape sequences to the terminal | Control characters are shown as text | oxlint_js_plugins: the_name_of_a_rule_reaches_the_terminal_as_text |
| 9 | Whether a nested `.oxlintrc.json` that uses a plugin of a folder above it is an error depended on a hash of the paths | The configs are read in the order of their paths | the_place_of_a_project_does_not_decide_what_a_plugin_of_a_parent_does |
| 10 | The new guard for PHP did not follow a backslash: `rasp fmt` still turned the variable in `"\"$é"` into text | The guard follows backslashes | fmt_php: a_variable_behind_a_backslash_stays_in_its_string_too |
| 11 | Docstring code with tabs settled in one run in files, but not in the cells of a notebook | The cells settle too | fmt_python_docstring_tabs: code_in_a_docstring_of_a_notebook_settles_in_one_run |
| 12 | A repair that went further than its fault: the new guard for comments also left out repairs that only indent a block comment again | Indentation does not count | a_comment_that_only_moves_to_another_column_does_not_stop_a_repair |
| 13 | `rasp fmt` wrote `tabindex` for `tabIndex` in templates of `htm` when the file loads it with `require` or `import()` | Both are recognized | fmt_js_layout: an_htm_template_keeps_the_case_of_its_properties, made longer |

DIVERGENCES.md names 1, 3, 4, 7 and 13.

## How the finish line was reached

- Every changed line of the difference was read, also those of the two late commits (`rasp watch`, clippy that compiled nothing, the fuzz test).
- Repairs of JavaScript: 315 small programs were run in node before and after `lint --fix`, in two groups. Different results fell from 18 and 22 to 1 and 14. Those left are my own mocks or the cases listed below.
- Layout of JavaScript: 5937 generated files that Prettier can format were compared with it. Files that differ, base and this branch: 783 and 127, 407 and 64, 404 and 67.
- `rasp fmt` of Astro was compared with @astrojs/compiler 2.13.1 on about 90 statements, PHP strings with php, docstrings in files, on stdin, in Markdown and in notebooks.
- `rasp watch` was tried by hand with links, dead links, ignored files and a link out of the project: the same output as before the late commits.

## Tests and checks

| What | Result |
| --- | --- |
| Whole workspace as CI runs it (3 parts, parity tools, `CI=true`, `GITHUB_ACTIONS=true`) | 9312 passed, 0 failed |
| The same mode once more after the late commits: watch, clippy, fuzz, honest and hostile tests, rasp itself | 1916 passed, 0 failed |
| `cargo test --workspace --no-fail-fast` without `CI` and `GITHUB_ACTIONS` | all 735 test programs and the doc tests passed, in two pieces, see below |
| Not as root: honest_files 26, honest_options 25, hostile_project 16, watch 84 | passed on the last build |
| Not as root: the other tests that take a permission away, the unit tests of rasp, daemon | passed, on the build before repair 13 and the late commits, one exception below |
| New tests 30 times on idle cores | 90 tests, 30 of 30 |
| New tests 30 times on busy cores | 82 tests and the 8 late ones, 30 of 30 |
| Fuzz test with 400 cases; build without default features | 22 and 1132 passed |
| fmt, clippy (this machine, and scripts/clippy-elsewhere.py for Windows and macOS), check for x86_64-pc-windows-msvc | clean |
| typos, licenses, version check, script and eval tests, site build, `rasp fmt --check` on this repository | clean |

Two things about the coverage. Part 1 of the CI mode ran before repair 13; its files ran again later in the other rows. The machine restarted near the end of `cargo test`: 687 programs had passed, and the 48 that had not were run after the restart.

The checks for Windows and macOS used the compiler stub of scripts/clippy-elsewhere.py for C code, as this container has no compiler for those systems.

### Every test that failed, and why

- `cargo_ends_with_rasp_and_leaves_no_lockfile` failed in the run without CI. I had started that run with `nohup`, so SIGHUP was ignored in every child and the test waited for nothing. Started normally it passed 5 of 5 times and in the run after the restart; with `nohup` it fails every time.
- `rustup_installs_no_toolchain_unless_asked` failed for the other user: it uses the path of cargo at build time, which lies in the home of root. It passes as root.
- `daemon`, 32 tests, failed once for the other user, as target/tmp could not be written by it. With that right they passed.
- `the_installed_programs_name_the_same_options` failed once: this container has Python 3.11 and dnf needs 3.12. It passes with 3.12.
- Four tests of `watch` were cut off in my first run on the untouched batch, which reached the limit of 60 minutes because builds ran beside it. They pass in every later run.

### Instructions, base 02b0571 against the last state

No command changed by more than 0.2%, with and without `GITHUB_ACTIONS=true`. Some of them, in millions:

| Command | Base | Now | Base, no CI | Now, no CI |
| --- | --- | --- | --- | --- |
| check cold | 38.81 | 38.82 | 36.13 | 36.12 |
| fmt cold | 359.15 | 358.98 | 359.19 | 359.04 |
| lint cold | 175.39 | 175.45 | 173.51 | 173.57 |
| lint warm | 59.96 | 60.01 | 58.08 | 58.15 |
| python lint cold | 595.68 | 596.05 | 574.42 | 574.66 |
| program, bytes | 163.93 | 164.04 | | |

An earlier count showed +1.2% for `lint cold` and +1.3% for `lint warm`. Counted again with the same two programs it was 0.0% and -1.1%, so this is the spread between runs and no cost of the change.

## Left as it is

- Rules of `jsPlugins` that rasp cannot load are named on stderr only. The JSON report says `"complete": true` and the MCP answer has no hint. The batch documents exit code 0 as its choice, and another report format goes beyond a review. This is the point I would look at first after the release.
- Repairs that can still change code in rare cases: `a[a.length - 1]()` loses its `this`, `f.push(g())` where `g` reads `f`, a class field that another field reads before it, a `let` array that is assigned again, `new Uint8Array([...'123'])`, `-0`, `slice(-2)[0]` of a shorter array.
- Six generated files matched Prettier in the base and do not now. All are curried arrow functions around a template with invalid CSS or GraphQL. Plain arrow functions do the same in the base, and a second run changes nothing.
- The check for cut Astro statements differs from the compiler in three rare forms, none of which loses code.
- The late commit 5ee8a9d replaces the limit of 6 or 9 runs of `rasp watch` with at most five more once the files are written. That is a weaker limit on the number of runs, but an endless loop still fails the test. I kept it, as its message gives the reason.
- The unit tests inside the crates `rasp-oxc-*` and `rasp-oxlint` run nowhere: `test = false` and missing dev-dependencies. In a scratch copy 1334 passed and 35 failed, for missing fixture files or because they expect what this batch changed on purpose. One of them led to repair 12.

## Could not be tried

macOS and Windows: only read, and compiled or linted for them. The Go steps used one version of Go (1.27.5). The cache and action steps of CI were not run.

The branch wip-review-69-fixes could not be deleted: the remote refused it with HTTP 403. It points at the last commit of this branch and holds nothing else, so it can be deleted.

FIX READY ed4a7b80e6d0f160b08be24aa51665e26b3bf69e
