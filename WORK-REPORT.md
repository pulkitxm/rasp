# Fuzzing the programs of rasp (FZ2)

Everything was fuzzed except the formatters, which another session covers: rasp.toml and all config readers, every
file that `rasp config migrate` reads, lockfiles, the workflows of `rasp ci` and `rasp ci import`, the language server,
the MCP server, the daemon, the task cache and the result cache, `rasp deploy` and the git hooks.

Fuzzing ran from 07:19 to 13:14 UTC on 2 January 2027 with new seeds for every slice: about 256,000 rounds of made-up
projects, messages and interruptions in 15 machine hours, in two to four lanes. It found 30 faults, among them lost
files, commands without an end and wrong "cached" answers. All are repaired in 30 commits.

## What was wrong and is repaired

Each has its own commit, with a test that fails before it and passes with it.

| Fault | Small input |
| --- | --- |
| `rasp config migrate --remove-sources` deleted other sections of setup.cfg | `[flake8]` followed by `[metadata] # mine` |
| A migration that could not write or remove a file left rasp.toml changed | config in a folder without write permission |
| A migration stopped before its proof left the old config deleted | SIGTERM 36 to 90 ms after the start, 9 of 54 runs; 0 of 835 now |
| Migrations of one project at the same time could lose a config | two or three `rasp config migrate --remove-sources` at once |
| An undone migration left a copy in place of a linked config | `.prettierrc` as a link, with a proof that fails |
| A move of Biome rules that was stopped after it turned rules off left unproven settings | SIGTERM while `rasp lint` runs for the second time |
| `rasp lint` and `rasp doctor` never ended when folders link to each other, and reported every finding in a linked folder twice | 14 folders with a link to each other one; `against` in `[lint.protobuf]` from 8 folders on |
| A commit took edits that were never staged, when a second `rasp hooks run pre-commit` looked at the files while the first had them set aside | two runs at the same time, one file staged in part |
| `rasp run` called a cut off or changed output cached | `hello` cut to `he` in `.rasp/cache` |
| Two `rasp run` of one task at once stored a half written output, and later runs called it cached | 30 of 40 tries with three runs |
| A cache hit wrote over the outputs of a run that was going on, which then stored them as its own | `pass_env = ["MODE"]`, `MODE=a rasp run build` and beside it `MODE=b` from the cache |
| After a SIGKILL of `rasp run`, as from an agent whose time is up, the command went on and a second run cached the mixed output | kill -9 in the middle of a task, then `rasp run` |
| A `rasp.toml` that is a link to a missing file was passed over: "no problems", exit code 0 | `ln -s ../shared/rasp.toml rasp.toml` without the shared folder |
| `rasp fmt` rewrote files with other settings when `.prettierrc`, `.editorconfig` or `biome.json` is a link to a missing file | `ln -s ../shared/x .prettierrc; rasp fmt` |
| `rasp lint` and `rasp fmt` passed over `ruff.toml`, `.oxlintrc.json`, `.raspignore`, `.rubocop.yml`, `.sqruff` and 15 more configs that are a link to a missing file, and `fmt` rewrote Python with other settings | `ln -s ../shared/x pkg/ruff.toml; rasp fmt` |
| `rasp fmt`, `spell`, `doctor`, `config migrate` and `ci import` waited without end for a settings file that is a named pipe | `mkfifo .editorconfig`, `_typos.toml`, `pyproject.toml`, `.flake8`, `.github/workflows/ci.yml` |
| `config migrate`, `hooks`, `watch` and `workspaces` said only "No such file or directory" in a folder that was removed | `mkdir x; cd x; rmdir ../x; rasp watch` |
| `rasp lsp` waited without end, or ended without a word | `Content-Length: 2\n\n{}`, empty stdin |
| One message ended the language server | `{"id":1,"method":5}` |
| A second `rasp deploy` ran beside the command of one that was ended with SIGKILL | kill -9 in the middle of a deployment, then `rasp deploy` |
| `rasp deploy --status --json` printed a line behind its JSON | any deploy target |
| The run counter of a deploy record overflowed | `"runs": 18446744073709551615` |
| A `post-index-change` hook with `stage_fixed` started itself without end | 1,750 processes after one `git add` |
| Several hook runs at once lost the unstaged edits | 36 of 40 tries with three `rasp hooks run pre-commit` |
| Links were not checked again after a change of lychee settings in a manifest | `"lychee": {"exclude": ["y.md"]}` in package.json |
| `rasp schema validate` was clean when it could not read a document | a document without read permission |
| `rasp lint`, `fmt --check` and `ci` crashed when the clock stands before 1970, and lost the Python cache when it went back | `faketime 1965-01-01 rasp lint` |
| `rasp loc` crashed or took gigabytes with a very large width | `--columns 9223372036854775807`, now at most 10,000 |
| A second `rasp config migrate` wrote the same ESLint overrides into .oxlintrc.json again | `overrides` in .eslintrc.json |
| `rasp lint` and `ci` crashed on SQL with an empty `HOME` | `HOME= rasp ci` with one .sql file |

## Proof

- Every repair has a test that failed on the version before it and passes now.
- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and
  `cargo check --all-targets --target x86_64-pc-windows-msvc`: clean.
- `cargo test --workspace --no-fail-fast`: 956 test programs, 12,487 tests passed, 97 failed. 96 of those need knip,
  vulture, oxlint or the versions of ripgrep and ruff that CI installs. With those from
  `scripts/install-parity-tools.sh` all of them pass. The last one,
  `only_a_blank_line_after_a_node_stays_a_blank_line` in tests/fmt_js_unformatted.rs, fails on the base in the same
  way. It is about the JavaScript formatter and is left to the session for the formatters.
- That whole run was made before the last commit, "Name a config of lint that is a link to a missing file". After it
  the 297 test programs about lint, configs, ignore files, hooks, pipelines, watch, daemon and editors ran again: 3,768
  tests passed, and the 71 that failed need the same programs and pass with them. CI runs the whole again.
- 40 test programs that take permissions away or touch this area ran again as a user that is not root, among them
  honest_files (37), unreadable_configs (14), config_migrate (43), daemon (32), deploy and hooks_unstaged (21). What
  failed there needs cargo, which that user does not have: 79 in rust_unchecked, 6 in watch, 2 in
  pipelines and 1 in ci_import.
- Instructions (`scripts/bench.py count --limit 3` against the base): no command over the limit. The largest are
  `lint warm` +2.1%, `run warm` +1.9% and `lint cold` +0.8%. A first version of the check for named pipes cost
  `loc` +3.0% and was made cheaper (+0.8%). The program is 0.0% larger.
- Stopped migrations that lost a config: 9 of 824 before the last repair, 0 of 1,353 with the final build.
- Folders with random links: in 1,645 projects the final build read exactly the files that the base read, each once.

## Decisions

- On Windows a stopped migration still ends at once, without putting files back. Migrations at the same time, and two
  hook runs, take turns on Linux and macOS only, because the lock is on a folder and Windows cannot lock a folder.
- A task that an earlier version cached runs once more, because its entry has no checksums of its outputs.
- A second `rasp hooks run` that would hide unstaged edits while another one holds them stops with a message
  that asks to commit again, and does not wait.
- `git add` inside a user's own `post-index-change` command still starts the hook again, as with plain git.
- `rasp mcp` ignores a message that is a number or a text, and `rasp lsp` ends at one, as before.
- A settings file that is a named pipe is waited for up to five seconds without a byte, then the run ends with its
  name. Before, it waited without end.
- The walk that reads a folder only once through links inside links is not used for `rasp grep -L`, which keeps
  printing what ripgrep prints.
- A file that lint reaches through its folder and through a link is now checked and counted once. Counts of findings
  get smaller in projects with linked folders.

## The review in READ-FIRST.md

A file with the points of an independent reader was pushed onto the wip branch (commit c6c6e163). The points about these
commits are repaired: A (cache hit beside a run), B (linked config, line ends), C (Biome, second write), D
(format configs behind a dead link), E (unstaged edits beside another run) and I (slow pipe, now five seconds).
The dangling ruff.toml in point D is repaired with the last commit.

Points F, G and H are about the formatter branch wip-fuzz-before-0-2-0 and were not looked at here. They are kept
here because the wip branch is to be deleted. This session tried to, and was refused (HTTP 403), so
`git push origin --delete wip-fuzz-the-programs` is left to the coordinator. Nothing on it is missing here:

- F, d3ed45cc7, crates/rasp-biome-rules/src/html.rs:98: `<input class=s`, a new line and `autofocus/>` becomes
  `<input class=s/>`, so the class is `s/`. The exception should count only when the shared character is a quote.
- G, 7235a755c, src/fmt/biome.rs:125: with `end_of_line = "auto"` a CRLF file with one lone CR becomes LF throughout.
  The reader advises to take 4f2c6808d of settings-with-all-reviews in its place.
- H, 42815cad7, crates/rasp-java/src/check.rs:374: in `/// a</p b` and `/// c> d` the check skips all up to `>`, so lost
  words go unseen. The reader advises to take `tag_end` of settings-with-all-reviews and to keep the joining of lines.

The same file asks to move this work onto `settings-with-all-reviews`. That was not done, because the task names
`one-settings-file-and-more-rules` as the base. A trial merge with that branch (8274f3c7) has conflicts in
crates/rasp-write/src/lib.rs, src/config.rs, src/hooks/run.rs, src/migrate/{biome,eslint,ini,mod,own}.rs, src/write.rs
and the tests config_migrate, honest_files and hooks_unstaged. In `ini.rs` its version repairs the same fault and can
be taken. In `src/migrate/` the lock for removals, the link targets and the text of the second Biome write have to
stay.

## Seen and not changed

- ShellCheck itself needs exponentially more time for each nested `(` in a script of hundreds. rasp waits for it and
  says so after five minutes.
- A settings file that is a link to `/dev/zero`, a file without an end, is read until the memory is used up.
- git waits without end for a `.gitignore`, `.git/index` or `.git/info/exclude` that is a named pipe, and rasp with it.
- `env_file` takes only plain files. A `.env` that a password manager serves as a named pipe is said to be missing.
- A migration of ESLint goes through .oxlintrc.json. When it is stopped between its two steps, the settings are there
  and not yet in rasp.toml. Another `rasp config migrate` finishes the move.
- `[tool.flake8]` in pyproject.toml is moved by a second migration when .flake8 had hidden it in the first.
- When an override of .eslintrc.json changed after a migration, the next one adds it behind the old one.
- `against = "/"` in `[lint.protobuf]` reads the whole disk. It ends now, after 15 seconds here.
- SIGKILL during a hook leaves the unstaged edits in `.git/rasp-unstaged`, as documented.

## Open, for the owner to decide

- `rasp check`, `spell`, `schema validate` and `i18n check` also obey a `.gitignore` in a folder above the git
  repository. git itself, `rasp files`, `fmt`, `lint` and `loc` do not. With `*` in `~/.gitignore`, as some people have
  it for their dotfiles, `rasp check` in a repository below it checks no file, says "no file was checked: left out by
  ~/.gitignore" and ends with 0. The documentation says that `.gitignore` counts "even outside a git repository". A
  change touches five walkers that are compared with each other in tests, so it was not made one day before the
  release.

## For the release notes

- `rasp config migrate` no longer loses settings or configs when it is stopped, when a file cannot be written, or when
  two run at once.
- A cached task is run again when its stored output was cut off, changed or written by two runs at once.
- `rasp lint` and `rasp fmt` end with exit code 2 when a config they read is a link to a file that is not there, and
  `rasp fmt` leaves the files alone that the config is for. Every command does so for rasp.toml.
- `rasp lint` and `rasp doctor` end in projects whose folders link to each other, and count each file once.
- Git hooks that run at the same time keep unstaged edits and never stage them.
- A named pipe in place of a settings file ends the run after five seconds instead of never.
- The language server and the MCP server survive malformed messages.

READY 496cc5b8c3901899514a67e5147f39a744bc7800
