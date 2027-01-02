# Smaller gaps, with the repairs for what a reader found

This branch holds the six commits of `smaller-gaps-2` on the newest `wip-settings-with-all-reviews` (`943f87ce`), and nine commits that repair what an independent reader and a second look found in them. The first part of this report is about the nine repairs. The second part is the report of `smaller-gaps-2`, unchanged except for its last line.

## Part 1: the repairs

### What was wrong and what changed

Each fault was first shown with a program, on the state before the repair. All points about this branch (1, 2, 3, 9, 10, 11) turned out right.

| Commit                                                                    | Point | Before                                                                                                                  | Now                                                                                                                                                                                |
| ------------------------------------------------------------------------- | ----- | ----------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Read the rules that a folder turns on before the linter starts            | 2     | `"oxlint/import/no-cycle" = "error"` in the `rasp.toml` of a folder: no cycle found, exit 0                             | both files of the cycle reported, exit 1. The same for rules that need types                                                                                                       |
| Name a rule that needs types when `rasp.toml` turns it on without them    | 1     | `"oxlint/typescript/no-floating-promises" = "error"` without `type_aware`: the rule never ran, no word about it, exit 0 | the rule is named as left out, with the setting that is missing, exit 2. It costs nothing when no file that could need it is checked                                               |
| Leave code alone that the settings of ruff keep from a fix                | 3     | `unfixable = ["F401"]` in `ruff.toml` and `"ruff/F401" = "error"` in `rasp.toml`: `--fix` removed the import            | the import stays and is reported. `fixable`, `extend-fixable`, `--unfixable`, `[lint.python]` and the settings inside a script count too, also in the cache and for standard input |
| Report no key that every local Supabase starts with                       | 9     | the public `service_role` token of `supabase-demo` was an error in the default preset                                   | no finding. It is still masked in output, and the key of a real project is still found                                                                                             |
| Read the imports of a Python file in one pass                             | 10    | 60,000 lines `import a.b` with `--fix --unsafe-fixes`: 43.8 s                                                           | 0.35 s (both debug builds)                                                                                                                                                         |
| Lint the users of a module again when `rasp.toml` turns on an import rule | new   | `rasp lint --watch` showed an old answer for the files that import the changed one                                      | they are linted again                                                                                                                                                              |
| Keep the levels of ruff in `rasp.toml` out of `rasp doctor`               | new   | the score of a project rose from 74 to 100 when `rasp.toml` turned two rules off                                        | the score follows the rules of its pack alone                                                                                                                                      |
| Take no oxlint level from above a folder with `root = true`               | new   | a level of the folder above still held                                                                                  | the folder starts afresh, as documented                                                                                                                                            |
| Say in every guide that `rasp.toml` sets the rules of ruff and oxlint     | 11    | the lint guide said the opposite of the configuration page                                                              | four pages agree and link to the table of the rules                                                                                                                                |

### Decisions

- A web token that is made up but looks private stays an error, in test files too: rasp cannot know that it is made up. `rasp-ignore secrets` or an entry in `[[overrides]]` is the documented way out.
- With `--format default` and `--format agent` a run with a left out rule ends with 1 and not 2. That is how these two formats already treat every incomplete run.
- `READ-FIRST.md` is deleted.

### What proves it

The new tests ran against the program before the repairs too:

| Test file                                  | Before the repairs | Now     |
| ------------------------------------------ | ------------------ | ------- |
| `tests/rules_of_engines.rs`                | 6 of 19 fail       | 19 pass |
| `tests/strict_examples.rs`                 | 1 of 10 fails      | 10 pass |
| `tests/doctor_cli.rs`                      | 1 of 30 fails      | 30 pass |
| `tests/python_imports_other_files_take.rs` | 6 pass             | 6 pass  |
| `tests/oxlint_incomplete.rs`               | 8 pass             | 8 pass  |

The unit tests of `importers.rs` hold every way to write an import, and 200,000 imports in four shapes. The unit test of `src/watch/depends.rs` holds the files that `--watch` checks again; these two ran only with the repairs.

The repair of point 3 was compared with the original ruff on random values of `select`, `fixable`, `unfixable` and `extend-fixable`, in one or two files and on the command line, the rule once named in `ruff.toml` and once in `rasp.toml`. In 547 cases both left the same code. The program before the repair left other code in 47 of 111.

With the real `oxlint-tsgolint`, a rule that needs types and is set in `rasp.toml` was seen to run from the root, from a folder, from a folder alone and with `typeAware` in `.oxlintrc.json`; `off` turned it off.

Checks:

- `cargo fmt --all --check` passes.
- `cargo clippy --all-targets -- -D warnings` finds nothing in this work. It fails on the base with 6 findings in `src/fmt/biome/kept.rs`, `src/workspaces/far/manifests.rs` and `tests/pipeline_far.rs`, and so it fails here.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`, with the stand-in C compiler of `scripts/clippy-elsewhere.py`, finds nothing in this work. **It fails on the base**: `has_told_that_it_waits` in `src/skipped.rs` is never used on Windows, and that is an error. `wip-links-and-php-repaired-9` and `wip-rows-finished-a-10` repair it, and `wip-upgrade-to-0-2-0-5-done` follows clippy, so neither is repaired here a second time.
- The whole workspace: 952 test programs, three at a time, with 12,860 tests passed and 4 failed at first. Two of the four fail with a program built from the base alone as well: `a_comment_and_a_reference_in_the_style_of_a_drawing_are_those_of_xml` in `tests/html_and_json_rules.rs`, and `every_test_program_that_sends_a_signal_can_do_so_in_the_background` in `tests/signals_heard.rs`, which names `tests/config_migrate.rs`. One was a wrong expectation in the new unit test of `importers.rs`; it is corrected and passes. One needs dnf, which was installed wrongly here; with a working dnf it passes. The doc tests pass. The program also compiles with `--no-default-features`.
- The original tools for the comparisons were set for tokei, rustfmt, ripgrep, ruff, knip, vulture, Prettier, oxlint, shfmt, ShellCheck, hadolint, pip, dnf, typos and actionlint. They were missing for sqruff, Go, SwiftLint, swift-format and ktlint, so those comparisons did not run.
- Every test program that takes a permission away, 47 with the tests of this area, ran again as a user that is not root, and all pass. Among them are `tests/honest_files.rs` and `tests/never_falsely_clean.rs`.
- The website builds from the final program with 346 pages. Its tooling tests pass with Chromium; WebKit and Firefox are not available here.
- After these runs two things changed: the test of `importers.rs` above, and `src/rules/chosen.rs`, which now looks at no table of rules when no rule is set (see the count). The 94 test programs about lint, the editor, the daemon, `--watch`, fixes and doctor ran again with the final program and pass, and so do the unit tests of both places.
- Every rule by its name: each rule of oxlint that needs no types (805 of 827; the other 22 had no example that could be read) and each rule of ruff that still exists (956) was set to `"error"` in `rasp.toml`, and alone in the config of the original program. Both report the same places. For ruff both also leave the same text after `--fix --unsafe-fixes`, in 1,082 files that ruff fixed. The code was the failing examples of each rule. 45 rules of oxlint and 58 of ruff report nothing on theirs, mostly because they need options.
- `tests/hard_inputs.rs` with a release build: 9 of 9.
- `python3 scripts/bench.py count --limit 3`, built as in the job "No command gets slower", against the base: no command needs more than 2.1% more instructions. The first count showed +18.2% for `lint one`, because the repair of point 2 walked through every rule of oxlint although none was set. That is corrected.

| Command             | Change against the base |
| ------------------- | ----------------------- |
| check cold          | +2.1%                   |
| python lint cold    | +1.9%                   |
| lint cold           | +1.3%                   |
| check warm          | +1.2%                   |
| lint                | +1.1%                   |
| fmt rust            | +1.0%                   |
| doctor              | +0.8%                   |
| watch               | +0.7%                   |
| lint warm           | +0.6%                   |
| lint one            | +0.4%                   |
| every other command | +0.5% or less           |
| size of the program | +0.2%                   |

### What is still open

- The language server does not say that a rule that needs types is left out.
- The tests did not run on macOS or Windows.
- The base itself fails clippy and the check for Windows, and two of its tests fail. See the checks above for the places and for the branches that repair them.
- `wip-` branches could not be deleted from an earlier session (HTTP 403). If `wip-smaller-gaps-repaired-10` is still there, it holds nothing that this branch lacks.

### What the release notes must say

- A rule of oxlint that needs types and is set in `rasp.toml` without `type_aware = true` ends the run with exit code 2 and is named, instead of being passed over.
- `"ruff/<rule>" = "error"` in `rasp.toml` respects `unfixable` and `fixable` of ruff.
- `secrets` leaves the public demo keys of Supabase alone.
- A level of ruff in `rasp.toml` does not change the score of `rasp doctor`.

## Part 2: the report of smaller-gaps-2

Six commits on top of `one-settings-file-and-more-rules` (`5a9b02bf`), one for each gap.

### What was wrong and what changed

1. **Rules of built-in linters in `rasp.toml`.** `"oxlint/unicorn/no-useless-spread" = "off"` ended with "is not set by rasp.toml". Every rule of ruff and oxlint now takes `error`, `warn` and `off` by the name that rasp prints, in `[rules]`, `[[overrides]]` and the `rasp.toml` of a folder. An unknown name is an error with the closest known name.
2. **`unicorn/no-useless-spread`.** `for (const x of [...list]) list.remove(x)` was reported, though the copy is needed. The base had repaired part of it: there was no automatic fix, but still a finding. Now there is no finding when the body can change the list.
3. **Python imports that another file takes.** `--fix --unsafe-fixes` removed them. They stay, and the finding says "kept: c.py imports `f` from this file". The project is only searched when F401 is about to remove an import with unsafe fixes on.
4. **The strict rules.** See the table.
5. **`.yarn/releases`** is vendored for fmt, lint, spell and check. Only `secrets` still reads it. The configuration and `.raspignore` pages say so.
6. **Options on the website** no longer break inside themselves. The build wraps each option of inline code, and the layout audit has a new kind of fault, "option split".

### The examples of item 4

Each was checked with `preset = "strict"` and with `--rule`; both gave the same answer.

| Example                                                     | Before     | Now                              |
| ----------------------------------------------------------- | ---------- | -------------------------------- |
| comment in `.dev.vars.example`, `.dev.vars`, `.env.example` | missed     | found                            |
| comment in `.gitignore`                                     | missed     | found                            |
| comment in `.svg`, markup and `<style>`                     | found      | found                            |
| comment in a `run:` block (shell, Python, PowerShell)       | missed     | found                            |
| comment in a `script:` block of `actions/github-script`     | missed     | found                            |
| text between JSX tags that looks like `//`                  | no finding | no finding                       |
| `SELECT 1;--> statement-breakpoint`                         | reported   | no finding, no fix               |
| em dash in five kinds of lockfile                           | missed     | found, never changed             |
| em dash in a `.dat` text file                               | missed     | found, never changed             |
| em dash in the target of a symbolic link                    | missed     | found under the name of the link |
| the same three named in `[files] exclude`                   | no finding | no finding                       |
| private key block                                           | found      | found                            |
| generic secret in an `.env` file                            | missed     | found                            |
| JSON web token                                              | missed     | found                            |
| Cloudflare token                                            | missed     | found                            |

### Decisions

- A rule named on the command line beats `[rules]`. A whole family (`ruff`, `oxlint`, `ruff/F`) under `[rules]` is an error.
- For linters that rasp does not run inside itself, the part after the slash is still not checked against a list.
- Lockfiles, `.dat` files and link targets are read for em dashes only when the rule is asked for: preset strict, a level in `rasp.toml`, or `--rule`. Links to folders are not followed. A target that is checked anyway is not reported twice, and a target in an excluded folder is left out.
- A web token with the role `anon` and the public demo token are no secrets.
- Comments of `.env` files that start with `#/` or `# @` are read by loaders and stay. Comments in `.editorconfig` and `.ini` files are still not reported.
- A daemon does not reuse its answer when a link or `.yarn/releases` was read, since it does not watch them.
- `tests/comments_of_other_languages.rs` expected no finding in `.gitignore`. Item 4 asks for the opposite, so that one expectation changed; `.editorconfig` takes its place among the files without findings.

### What proves it

The new tests ran against the program of the base as well. Each commit has tests that fail there and pass now:

| Test file                                                                 | Fail on the base | Pass now |
| ------------------------------------------------------------------------- | ---------------- | -------- |
| `tests/rules_of_engines.rs`                                               | 12 of 12         | 12       |
| `tests/js_copy_in_a_loop.rs` (19 loops that need the copy, 6 that do not) | 1 of 2           | 2        |
| `tests/python_imports_other_files_take.rs`                                | 5 of 6           | 6        |
| `tests/strict_examples.rs`                                                | 6 of 9           | 9        |
| `tests/yarn_releases.rs`                                                  | 2 of 3           | 3        |
| `site/integrations/enhance.test.mjs`                                      | 3 of 15          | 15       |

The others hold what was right before and must stay so. Secret values are put together at run time.

Website: of 819 options in inline code with more than one word on 154 pages, 44 broke at a width of 390 and 43 at 1440. Now none does, and none of these pages scrolls sideways. The layout audit of `site/tooling` found 0 faults on all 346 pages at 1440 and 390, dark and light, in Chromium. WebKit and Firefox were not available here.

Checks:

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings` pass.
- `cargo check --all-targets --target x86_64-pc-windows-msvc` passes, with the stand-in C compiler of `scripts/clippy-elsewhere.py`, since there is no Windows compiler here.
- The whole workspace was tested with `cargo test --no-fail-fast`, split into 18 parts that ran side by side: all 817 test programs of `rasp-cli`, its unit tests and all other crates. 12 tests failed at first. All 12 compare rasp with knip, ripgrep or Prettier, which were missing here or had another version. With the versions of `scripts/install-parity-tools.sh` they pass.
- The tests that take a permission away ran again as a user that is not root, all of them, and pass: `tests/honest_files.rs` with 30 of 30, `tests/never_falsely_clean.rs` with 17 of 17.
- `python3 scripts/bench.py count --limit 3`, built as in the job "No command gets slower": no command needs more than 2.4% more instructions.

| Command                    | Change        |
| -------------------------- | ------------- |
| python lint cold           | +2.4%         |
| check cold                 | +2.1%         |
| lint cold                  | +1.5%         |
| check warm, lint, lint one | +1.1%         |
| doctor, lint warm, watch   | +0.7%         |
| fmt cold                   | +0.5%         |
| every other command        | +0.3% or less |
| size of the program        | +0.2%         |

The first count showed +3.8% for `doctor`, because each line that is shown was searched for a secret with a regular expression. Now the name before `=` and the length of the value are looked at first.

After that count only `src/rules/assigned.rs` changed. Its tests, all unit tests, `tests/strict_examples.rs`, `tests/yarn_releases.rs`, clippy, the check for Windows and the count ran again; the rest of the workspace did not.

### What is still open

- `wip-smaller-gaps-2` is still on GitHub: the server refused to delete a branch from here (HTTP 403). It holds nothing that this branch lacks and can be deleted.
- WebKit and Firefox did not run the layout audit.
- The tests did not run on macOS or Windows.
- A script that is not in a `run:` or `script:` block, such as one in a GitLab pipeline, is not read by `no-comments`.

### What the release notes must say

- Every rule of ruff and oxlint can be set in `rasp.toml` by the name that rasp prints, such as `"oxlint/unicorn/no-useless-spread" = "off"`. An unknown name is an error.
- `no-comments` now reads `.gitignore`, `.env` and `.dev.vars` files and the `run:` and `script:` blocks of workflows, so a project with the strict preset can get new findings. The `--> statement-breakpoint` line of drizzle is left alone.
- `no-em-dash` now reads lockfiles, `.dat` text files and the targets of symbolic links when the preset is strict or the rule is set. `[files] exclude` leaves them out.
- `secrets` finds JSON web tokens, Cloudflare tokens and random values under secret names in `.env` files.
- `.yarn/releases` counts as vendored. A project that checked it on purpose sets `[files] vendored = true`.
- `--fix --unsafe-fixes` keeps a Python import that another file of the project takes.
- `unicorn/no-useless-spread` no longer reports a copy that a loop needs.

READY 125645ee52f2156cd392e8ccfccf534a967fd4f2
