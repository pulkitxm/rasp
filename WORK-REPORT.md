# Smaller gaps, second row

This branch stands on the finished branch `smaller-gaps-repaired-10` (its last commit is `bc48e3e7`), because the code that it repairs exists only there. The newest `settings-with-all-reviews` is the base of both with nothing but a report added. Take `smaller-gaps-repaired-10` first, then the commits of this row. The report of the first row is in `WORK-REPORT.md` of that branch.

## What was wrong and what changed

Each point is one commit with a test that fails with the program before it.

1. **Miss no rule that needs types where it is off** (`95445b21`). Without the program that reads types, `rasp lint` ended with 2 and named rules that `rasp.toml` turns off for every checked file, or that the config sets only for files outside of the run. The rules are now read for the files that are checked.
2. **Show the levels of rasp.toml in the printed settings** (`de4ae3ca`). `rasp lint --print-config` and `--show-settings` printed the settings without `[rules]`: a rule that was off was shown as on. The docs now also say that `--watch` of ruff reads `rasp.toml` only when it starts.
3. **Keep an import that a string of another file names** (`4f2b2c22`). The one that changes code: `rasp lint --fix`, also without `--unsafe-fixes`, removed an import that another file needs by a name in a string, as in `patch("shop.b.f")`, `monkeypatch.setattr`, `patch.object(b, "f")`, `import_module`, and the entry points in `setup.py`, `setup.cfg` and `pyproject.toml`. Tests then fail, and an installed command does not start.
4. **Fix a file from standard input with the same care** (`828828d0`). The docs say that the input is read as if it lived at its path, but `--fix` and `--diff` then removed an import that another file takes. An editor that fixes on save lost it.
5. **Read a workflow step in the shell that its job sets** (`b1ba2245`). `no-comments` left out a block whose quoted `shell:` has a comment behind it, and did not know `defaults:` of a job or a workflow nor that a Windows runner starts PowerShell. It missed comments and called text of a `cmd` script a comment.
6. **Find a password with a $ or a # in an env file** (`3a371325`). The rule `secrets` passed over a random value with one of these signs or a `?`.
7. **Keep an import at run time where another file takes it** (`6a926b53`). The docs promise that `--unsafe-fixes` removes no import that another file needs. But `TC001`, `TC002` and `TC003` moved it under `if TYPE_CHECKING:`, `UP029` removed it and `ICN001` gave it another name, and the other file ended with an `ImportError`. Such an import now stays, and the finding names the file that takes it.

## Decisions

- A name in a string counts like an import also where it may mean something else. The worst that can happen is an unused import that is reported and not removed.
- With an `--output-format` of ruff, standard input is still fixed exactly as ruff does, as the docs say.
- `no-useless-spread` still calls a copy useless when only an implicit call (a getter, `valueOf`, a proxy, an iterator) changes the list during the loop. To treat every read as a change would end the rule.
- A secret of 16 hexadecimal digits is found in about 6 of 10 cases. A lower bound would call more ordinary values a secret.

## What proves it

| Test                                       | Before its repair       | Now     |
| ------------------------------------------ | ----------------------- | ------- |
| `tests/rules_of_engines.rs`                | 3 of the new tests fail | 22 pass |
| `tests/python_imports_other_files_take.rs` | 3 of the new tests fail | 10 pass |
| `tests/strict_examples.rs`                 | 2 fail                  | 11 pass |

- Names that other files of a project take, in Django, pytest, sphinx, celery, flask and requests, after `--fix --unsafe-fixes` with **every** rule of ruff: 7,568 names, none lost. Before point 7 Django lost one (`numpy`, by `ICN001`). Before point 3 `--ignore-noqa --fix` removed three imports that Django's tests need by a name in a string.
- 704 random blocks of workflow steps in four languages: `no-comments` finds what it finds in a script with the same lines. Before, 28 of 180 workflows differed. On 159 workflows of eleven public projects nothing changes.
- Random passwords with the signs of a keyboard: 270 of 300 found, before 169. In the six projects above `secrets` finds the same as before.

What was looked at and holds:

- The cache: 1,000 random changes of settings and files, one after another. Each answer equals that of an empty cache.
- One file alone against the whole project: 240 random projects, 1,865 findings, no difference. A run inside of a folder against the run from the top: 681 projects, 5,480 findings, no difference.
- 12,000 random loops in Node with and without the copy of the list: no wrong advice apart from the implicit calls above.
- The sentences of the docs about the rules of ruff and oxlint, `no-em-dash`, `no-comments`, `secrets` and `.yarn/releases` against the program; fixing in the editor, with `watch --fix`, `--diff` and for one file.

Checks, on `6a926b53` unless it says otherwise:

- `cargo fmt --all --check` passes.
- `cargo clippy --all-targets -- -D warnings` finds nothing in this work. It fails on the base with six findings in `src/fmt/biome/kept.rs`, `src/workspaces/far/manifests.rs` and `tests/pipeline_far.rs`, and so it fails here.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`, with the stand-in C compiler of `scripts/clippy-elsewhere.py`, finds nothing in this work. It fails on the base, because `has_told_that_it_waits` in `src/skipped.rs` is not used on Windows. Other branches repair both, as the report of the first row says.
- The whole workspace: 952 test programs, three at a time, 12,873 tests passed and 2 failed. Both fail on the base too: `a_comment_and_a_reference_in_the_style_of_a_drawing_are_those_of_xml` in `tests/html_and_json_rules.rs`, and `every_test_program_that_sends_a_signal_can_do_so_in_the_background` in `tests/signals_heard.rs`. The doc tests were not run again. The comparisons with sqruff, Go, SwiftLint, swift-format and ktlint did not run, because these tools are missing here.
- The 47 test programs that take a permission away, among them `tests/honest_files.rs`, ran again as a user that is not root, and all pass.
- `tests/hard_inputs.rs` with a release build: 9 of 9.
- `python3 scripts/bench.py count --limit 3` against the base `943f87ce`: no command needs more than 2.1% more instructions (`check cold`; then `python lint cold` +1.8%, `lint cold` +1.5%, `watch` +1.2%, `check warm` +1.1%). This and the hard inputs ran on `3a371325`, the commit before the last; the last one changes only what happens after a fix has taken an import away.
- The website builds with 346 pages.

## What is still open

- Names that start a server, such as `gunicorn shop.wsgi:app` in a `Procfile` or a `Dockerfile`, do not protect an import yet. That is the first point of the next row, on `wip-smaller-gaps-repaired-10-next2`.
- rasp prints no "(fixable)" for a finding of oxlint that `--fix` repairs, and its JSON says `"fixable": false` there.
- The language server does not say that a rule that needs types is left out.
- The tests did not run on macOS or Windows.
- `wip-` branches could not be deleted from here: GitHub ended the connection. `wip-smaller-gaps-repaired-10-next` holds nothing that this branch lacks.

## What the release notes must say

- `rasp lint --fix` keeps a Python import that another file needs by a name in a string or as an entry point, also when the file comes from standard input. With `--unsafe-fixes` it neither moves such an import under `if TYPE_CHECKING:` nor gives it another name.
- `rasp lint --print-config` and `--show-settings` show the levels of `rasp.toml`.
- `no-comments` reads a workflow step in the shell that `defaults:` or a Windows runner sets.
- `secrets` finds passwords with `$`, `#` or `?` in env files.
- A rule that needs types no longer makes a run incomplete where it is turned off.

READY 6a926b53089524f1df4ccccb2e2e2ac2c2b533fc
