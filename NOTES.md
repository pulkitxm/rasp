# Notes: Go, Rust and Ruby linters that cannot run on everything

## RuboCop with missing plugins

Choices made where the brief left one open:

- When a gem that `.rubocop.yml` asks for is missing, rasp runs the user's RuboCop a second time without it. rasp names the gem, counts the files that were not fully checked and reports the findings of the other cops. `rasp lint` exits 2, because a part of the project was not checked.
- Only for gems known to leave the layout alone does `rasp fmt` still format. For every other missing gem, and for a missing shared style, `rasp fmt` changes nothing and exits 2, and `rasp lint` checks only the syntax. Such a gem could set any option of any cop, so a finding or a layout without it could be wrong.
- A plugin that the project keeps in its own files counts as unknown, even when it has the name of a known gem.
- A gem that is installed but cannot load beside another gem is treated like a missing one. rasp shows the reason that RubyGems gives and no `gem install` command, because installing it again changes nothing.
- A gem that is installed but is no plugin gets advice about its version or about the `require` key.
- An entry for a RuboCop failure in `eval/wide.toml` names the cause in its message, so another RuboCop failure in the same repository is still new.
- An installed gem that needs something missing is named with the reason that Ruby gives, and without an install command for the gem itself.
- `rasp fmt` keeps no cached result of a Ruby file when it cannot tell what RuboCop reads: a config that is a template, that rasp cannot read or that inherits by a pattern, and a `.rubocop` file or `RUBOCOP_OPTS` that names another config or code. The same holds for a Ruby file beside the config that loads others in a way rasp cannot follow, for example with `Dir`, `load`, `File.read` or a computed path.
- `rasp lint` without `--fix` never writes, even when `.rubocop` or `RUBOCOP_OPTS` asks for corrections. rasp then turns them off and reports what they would have changed. Options that make RuboCop write a config or a report file, or list files instead of checking them, do nothing in any rasp command.

Found on the way and not changed:

- A cached result of `rasp fmt` does not see an edit in three rare places: code that the config finds only through `RUBYLIB`, code of a gem at a local path outside `lib/rubocop*`, and rules of such a gem outside its root, `config` and `lib`. `RASP_NO_CACHE=1` runs RuboCop again.
- `rasp fmt` run with a config in a subfolder that leaves out a plugin of the root refuses it, as RuboCop does there.
- Syntax warnings can name files that a missing shared style would exclude.
- Gems that a `.rubocop` options file requires get no second run. RuboCop fails there with its own message, and the files count as not checked.
- Cops of a plugin that fails halfway through loading still run.
- When a fix run crashes twice for different reasons, rasp tells only the first one.

## Files that Go, Rust and Ruby tools do not read

- `main` got its own model for files that a linter did not check while this work was open: a linter that fails exits 2, and a file that no linter reached is in the `skipped` list with a reason and leaves the exit code alone. This branch follows it. A project with one Windows module would otherwise always fail on Linux.
- A Go file outside every module, one that go leaves out of the build, or one whose package go cannot load gets the checks of go vet that need no types. It stays in the `skipped` list, because the other checks did not run. A syntax error in a file with `//go:build ignore` is not reported, because no build reads it and it may be a template.
- When only the tests of a Go package cannot be loaded, rasp runs `go vet` again with an overlay without them, so the rest of the package gets every check.
- A crate that clippy stopped with an error that has no place in a file of the project, such as a missing `#[panic_handler]`, is a failure and never clean.
- A file counts as read when a crate that clippy linted in the run read it, so a file that two workspaces share is never called unchecked. A crate that was only built as a dependency does not count.
- `go vet` and `go mod tidy -diff` run at the same time, except when `GOFLAGS` holds `-mod=mod`, because vet may then write `go.sum`.
- `rasp fmt` exits 2 for a Ruby file that RuboCop cannot parse. A file that only another Ruby version accepts is left as it is with a warning that names `TargetRubyVersion`, as on `main`.
- `rasp fmt` compares the code of a Ruby file before and after RuboCop's layout corrections: the syntax tree and the text of every string, symbol and regular expression. It leaves out the corrections of a cop that change them. So `Layout/ClassStructure`, which moves the parts of a class, does nothing in `rasp fmt` when a project turns it on. When one correction of a cop changes the code, all corrections of that cop in that file are left out in that round.
- What rasp accepts as the same text: a string that is split over several lines, `#{'  '}` for spaces at the end of a heredoc line, two strings joined with `+`, the indentation in a regular expression with the `x` flag outside `[...]` and `(?-x:...)`, and whitespace in a heredoc that `squish` folds.
- Ruby 3.1 to 3.3 adds the width of a line of only spaces to the indentation of the next line of a `<<~` heredoc, and keeps the indentation after a line that ends with a backslash. RuboCop's parser does neither. `rasp fmt` therefore keeps the spaces that Ruby counts, and does not move a heredoc with a line that ends with a backslash.
- `rasp fmt` keeps the data below `__END__` byte for byte, Windows line endings included, and writes the code above it with Unix line endings. It does not remove the empty lines or comments above an encoding comment that Ruby does not read there.
- A regular expression with a class that starts with `]` keeps its whitespace, because Ruby takes a `#` in it for a comment.
- cargo and rustup never download without `--online`.
- The wide sweep reports a download that the network cut short as a failure of its own, because the tools then check less. A download that the repo itself makes impossible, such as a version that no longer exists, is only printed.
- `rasp lint --fix` keeps a clippy fix when every target that holds the file was checked in the run after it, the test build included. It does not wait for other targets of the crate, such as `tests/`, because a denied lint that has no fix would then block every other fix of the crate. A crate that only its own denied lints stopped counts as checked.
- A target is known by its package and its first file, because two packages can share that file.
- When a crate has a compile error that rasp shows, the targets that waited for it are not named one by one. The run fails with that error either way.

Known limits:

- When clippy did not finish a target, rasp follows `mod`, `#[path]` and `include!` in its files to tell what it holds. A path that a macro builds is not followed.
- `rasp lint --fix` does not confirm a clippy fix for code that cargo does not build here, such as a program whose feature is off or code for another platform. `cargo clippy --fix` does not either.
- When a fix lets cargo reach a crate with a compile error of its own, and no fix is in that crate, rasp takes back all fixes of that round, because it cannot tell which one is to blame.
- A Rust file that rustc opens without compiling it is not named: one that starts with `#![cfg(windows)]`, or one that is only the text of `include_str!`.
- A lint that a crate denies and that is only found in a file outside the project, such as code that a build script writes, is not reported. The files of the project in that crate were checked.
- When clippy fails anywhere in the workspace, a benchmark with `bench = false` is named as unchecked, because cargo does not tell rasp about that setting.
- With `--remap-path-prefix` in the rustflags, clippy names its files by paths that rasp does not know, and their findings are lost. This is older than this work.
