# Smaller gaps, second part

Six commits on top of `one-settings-file-and-more-rules` (`5a9b02bf`), one for each gap.

## What was wrong and what changed

1. **Rules of built-in linters in `rasp.toml`.** `"oxlint/unicorn/no-useless-spread" = "off"` ended with "is not set by rasp.toml". Every rule of ruff and oxlint now takes `error`, `warn` and `off` by the name that rasp prints, in `[rules]`, `[[overrides]]` and the `rasp.toml` of a folder. An unknown name is an error with the closest known name.
2. **`unicorn/no-useless-spread`.** `for (const x of [...list]) list.remove(x)` was reported, though the copy is needed. The base had repaired part of it: there was no automatic fix, but still a finding. Now there is no finding when the body can change the list.
3. **Python imports that another file takes.** `--fix --unsafe-fixes` removed them. They stay, and the finding says "kept: c.py imports `f` from this file". The project is only searched when F401 is about to remove an import with unsafe fixes on.
4. **The strict rules.** See the table.
5. **`.yarn/releases`** is vendored for fmt, lint, spell and check. Only `secrets` still reads it. The configuration and `.raspignore` pages say so.
6. **Options on the website** no longer break inside themselves. The build wraps each option of inline code, and the layout audit has a new kind of fault, "option split".

## The examples of item 4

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

## Decisions

- A rule named on the command line beats `[rules]`. A whole family (`ruff`, `oxlint`, `ruff/F`) under `[rules]` is an error.
- For linters that rasp does not run inside itself, the part after the slash is still not checked against a list.
- Lockfiles, `.dat` files and link targets are read for em dashes only when the rule is asked for: preset strict, a level in `rasp.toml`, or `--rule`. Links to folders are not followed. A target that is checked anyway is not reported twice, and a target in an excluded folder is left out.
- A web token with the role `anon` and the public demo token are no secrets.
- Comments of `.env` files that start with `#/` or `# @` are read by loaders and stay. Comments in `.editorconfig` and `.ini` files are still not reported.
- A daemon does not reuse its answer when a link or `.yarn/releases` was read, since it does not watch them.
- `tests/comments_of_other_languages.rs` expected no finding in `.gitignore`. Item 4 asks for the opposite, so that one expectation changed; `.editorconfig` takes its place among the files without findings.

## What proves it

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

## What is still open

- `wip-smaller-gaps-2` is still on GitHub: the server refused to delete a branch from here (HTTP 403). It holds nothing that this branch lacks and can be deleted.
- WebKit and Firefox did not run the layout audit.
- The tests did not run on macOS or Windows.
- A script that is not in a `run:` or `script:` block, such as one in a GitLab pipeline, is not read by `no-comments`.

## What the release notes must say

- Every rule of ruff and oxlint can be set in `rasp.toml` by the name that rasp prints, such as `"oxlint/unicorn/no-useless-spread" = "off"`. An unknown name is an error.
- `no-comments` now reads `.gitignore`, `.env` and `.dev.vars` files and the `run:` and `script:` blocks of workflows, so a project with the strict preset can get new findings. The `--> statement-breakpoint` line of drizzle is left alone.
- `no-em-dash` now reads lockfiles, `.dat` text files and the targets of symbolic links when the preset is strict or the rule is set. `[files] exclude` leaves them out.
- `secrets` finds JSON web tokens, Cloudflare tokens and random values under secret names in `.env` files.
- `.yarn/releases` counts as vendored. A project that checked it on purpose sets `[files] vendored = true`.
- `--fix --unsafe-fixes` keeps a Python import that another file of the project takes.
- `unicorn/no-useless-spread` no longer reports a copy that a loop needs.

READY 900d59f96d943f8ad3af99db8928a0b243b4566b
