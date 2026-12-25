# Notes: Go, Rust and Ruby linters that cannot run on everything

## RuboCop with missing plugins

Choices:

- This branch first ran the user's RuboCop a second time without a plugin that was missing. `main` then got RuboCop's own cops built in, which need no gem at all. The merge keeps the built-in cops and drops the second run, so there is one way to handle a missing plugin and not two. A folder whose plugin is missing gets the built-in cops, and one whose shared style is missing gets none. In both cases the gap is named, the files are not counted as checked and are not rewritten, and rasp exits 2.
- The merge keeps from this branch what the built-in cops do not cover, because an installed RuboCop still runs for settings that rasp cannot follow. The bullets below are about that.
- A missing plugin in one folder does not stop the others. When RuboCop fails, rasp splits the files by their config and runs RuboCop for each half again until it knows which configs fail, and gives up after 8 of them. The others keep the findings of RuboCop, their own cops included. This also holds with `RASP_RUBOCOP`; only when no config works does the run fail as a whole.
- When RuboCop leaves out a file for a reason that only it can see, such as a config that `.rubocop` names, rasp compares the files it sent with the files of the report and counts the missing ones as skipped.
- When the corrections of RuboCop undo each other without end, `rasp lint --fix` leaves the file and says which cops did it, with an installed RuboCop as with the built-in cops.
- Ruby 3.1 to 3.3 counts a line of only spaces when it removes the indentation of a `<<~` heredoc, and RuboCop's parser does not. The check of `main` that a correction keeps the meaning now reads such a text in both ways, so a correction that changes one of them is left out.
- An entry for a RuboCop failure in `eval/wide.toml` names the cause in its message, so another RuboCop failure in the same repository is still new.
- `rasp fmt` keeps no cached result of a Ruby file when it cannot tell what RuboCop reads: a config that is a template, that rasp cannot read or that inherits by a pattern, a `.rubocop` file or `RUBOCOP_OPTS` that names another config or code, and code of the project's own cops that finds other files by itself, unless they are below the folder of the code that the config names. rasp reads that code line by line to tell, so a cop that only looks as if it did is slower, and one that hides the load in an unusual way, such as behind a method of its own or a `send`, can still leave an old result.
- `rasp lint` puts a Ruby file that RuboCop's config or defaults exclude, such as one in `tmp/`, in the `skipped` list as left out on purpose. It was counted as checked before.
- Layout cops that undo each other's corrections on a file count as a failure of RuboCop too: `rasp fmt` leaves the file, names the cops and exits 2.
- A layout cop that crashes on a file makes `rasp fmt` leave that file, name it with the cop and exit 2, as `rasp lint` does.
- `rasp lint` without `--fix` never writes, even when `.rubocop` or `RUBOCOP_OPTS` asks for corrections. rasp then turns them off and reports what they would have changed. Options that make RuboCop write a config or a report file, or list files instead of checking them, do nothing in any rasp command.
- The branch had let layout cops change the spaces in a regular expression with the `x` flag and in a heredoc with `squish`, because Ruby ignores them there. `main` compares the text of every literal and would refuse such a file, so rasp now keeps that text as it is written.
- `rasp lint --fix` replaces a literal inside `#{...}` only when the text stays the same. RuboCop writes the source of a list, a hash, a range or a rational number, which Ruby prints in another way, and it reads a backslash and the spaces at the start of a heredoc line in another way too. rasp reports those and leaves them, with the built-in cops and with an installed RuboCop.

Found on the way and not changed:

- A cached result of `rasp fmt` does not see an edit in three rare places: code that the config finds only through `RUBYLIB`, code of a gem at a local path outside `lib/rubocop*`, and rules of such a gem outside its root, `config` and `lib`. `RASP_NO_CACHE=1` runs RuboCop again.
- With an installed RuboCop, `allow_unfollowed_settings` does not accept a shared style that is missing: rasp names it and exits 2. Without one it is a warning.
- RuboCop itself downloads a config that `inherit_from` names by a URL, also when rasp runs without `--online`.
- When RuboCop dies in the middle of a run, `rasp lint` gives the number of files that it did not reach and not their names, as `main` does for every tool that stops.

## Files that Go, Rust and Ruby tools do not read

- A Rust file outside every crate, or in no target that cargo could build here, is counted as skipped with the reason, and the exit code stays 0. `cargo clippy` does not check it either, and a project with one Windows module would otherwise always fail on Linux. A crate that could not be built makes `rasp lint` exit 2, and the files it holds are counted as not reached.
- A crate that clippy stopped with an error that has no place in a file of the project, such as a missing `#[panic_handler]`, is a failure and never clean. So is a crate that a compile error stopped in a file whose findings rasp does not print, such as an ignored, vendored or excluded file, or one that does not end in `.rs`.
- A file counts as read when a crate that clippy linted in the run read it, so a file that two workspaces share is never called unchecked. A crate that was only built as a dependency does not count.
- Go files outside every module, and files that wait for a download, that go cannot load or that are left out of the build here, still get the checks of `go vet` that need no types, and a syntax error in them is a finding. They stay in the `skipped` list, because the other checks did not run. A syntax error in a file with `//go:build ignore` is not reported, because no build reads it and it may be a template.
- When only the tests of a Go package cannot be loaded, `go vet` runs on the package without them, and only the test files count as skipped.
- `rasp fmt` exits 2 for a Ruby file that RuboCop cannot parse. A file that only another Ruby version accepts is left as it is with a warning that names `TargetRubyVersion`, as on `main`.
- `rasp fmt` compares the code of a Ruby file before and after RuboCop's layout corrections: the syntax tree and the text of every string, symbol and regular expression. It leaves out the corrections of a cop that change them. So `Layout/ClassStructure`, which moves the parts of a class, does nothing in `rasp fmt` when a project turns it on. When one correction of a cop changes the code, all corrections of that cop in that file are left out in that round.
- What rasp accepts as the same text: a string that is split over several lines, `#{'  '}` for spaces at the end of a heredoc line, and two strings joined with `+`.
- Ruby 3.1 to 3.3 adds the width of a line of only spaces to the indentation of the next line of a `<<~` heredoc, and keeps the indentation after a line that ends with a backslash. RuboCop's parser does neither. `rasp fmt` therefore keeps the spaces that Ruby counts, and does not move a heredoc with a line that ends with a backslash.
- RuboCop's parser ends a plain `<<EOS` heredoc at an indented `EOS`, which Ruby reads as text. `rasp fmt` and `rasp lint --fix` correct that, but the findings of `rasp lint` come from RuboCop as it is, so they can name code in such a text. The parser for Ruby 3.3 and older also misreads a heredoc inside another one when a line of the inner one is the end mark of the outer one, or when the inner one is raw and holds `#{...}`: rasp names such a file, does not format it and applies no fix to it.
- `rasp fmt` runs RuboCop from the folder of the nearest config and `rasp lint` from the root of the project, so an `Exclude` of the root config can leave a file out of `rasp lint` that `rasp fmt` still formats.
- `rasp fmt` keeps the data below `__END__` byte for byte, Windows line endings included, and writes the code above it with Unix line endings. It does not remove the empty lines or comments above an encoding comment that Ruby does not read there.
- These cases look clean to cargo but are not, and rasp tells them: a file that only a crate that never built reads, a test module whose test build never started, a library that never built with the other features its workspace asks for, an error without a place in a file, an error that a second crate denies in a shared file, and members behind a link.
- cargo builds a library twice when a build script asks for more features. When one of the two builds never started, its files are counted as skipped with that reason, but only those that name a `feature`: the others were linted.
- cargo and rustup never download without `--online`. Every call of cargo and rustc in `rasp lint` turns off rustup's own installation of a toolchain, also the calls that only ask cargo for the packages.
- The wide sweep reports a download that the network cut short as a failure of its own, because the tools then check less. A download that the repo itself makes impossible, such as a version that no longer exists, is only printed.
- `rasp lint --fix` keeps a clippy fix when every target that holds the file was checked in the run after it, the test build included. It does not wait for other targets of the crate, such as `tests/`, because a denied lint that has no fix would then block every other fix of the crate. A crate that only its own denied lints stopped counts as checked.
- A target is known by its package and its first file, because two packages can share that file.
- When a crate has a compile error that rasp shows, the targets that waited for it are not named one by one. The run fails with that error either way.

Known limits:

- When `.rubocop.yml` requires a file of the project, the cache of `rasp fmt` for Ruby depends on every Ruby and YAML file in the folder of that file, because cops often load what is beside them, and on every file there when the code looks for files by itself. A change in that folder formats all Ruby files again.
- When clippy did not finish a target, rasp follows `mod`, `#[path]` and `include!` in its files to tell what it holds. A path that a macro builds is not followed.
- `rasp lint --fix` does not confirm a clippy fix for code that cargo does not build here, such as a program whose feature is off or code for another platform. `cargo clippy --fix` does not either.
- When a fix lets cargo reach a crate with a compile error of its own, and no fix is in that crate, rasp takes back all fixes of that round, because it cannot tell which one is to blame.
- A Rust file that starts with `#![cfg(windows)]` is not named, because rustc opens it without compiling it.
- A lint that a crate denies and that is only found in a file outside the project, such as code that a build script writes, is not reported. The files of the project in that crate were checked.
- With `--remap-path-prefix` in the rustflags, clippy names its files by paths that rasp does not know, and their findings are lost. This is older than this work.
