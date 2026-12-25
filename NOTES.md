# Notes: Go, Rust and Ruby linters that cannot run on everything

## RuboCop with missing plugins

The cops of RuboCop are built into rasp. An installed RuboCop runs only for what they cannot do, such as other plugins, or when `RASP_RUBOCOP` names it. This section is about those runs.

Choices:

- When an installed RuboCop runs without a missing plugin, its report stays, because it can hold findings of plugins that rasp does not have. The built-in cops take over only where they follow the whole configuration, or where `allow_unfollowed_settings` accepts the gaps; `rasp lint --fix` then uses them too. When RuboCop stops partway, its findings stay, the run fails and the built-in cops check the files that it did not reach. When it read no file at all, the built-in cops check them all, and the run fails when they do not follow a part of the configuration. A RuboCop that `RASP_RUBOCOP` names is never replaced.
- When a gem that `.rubocop.yml` asks for is missing, rasp runs the user's RuboCop a second time without it. rasp names the gem, counts the files that were not fully checked and reports the findings of the other cops. `rasp lint` exits 2, because a part of the project was not checked.
- Only for gems known to leave the layout alone does `rasp fmt` still format. For every other missing gem, and for a missing shared style, `rasp fmt` changes nothing and exits 2, and `rasp lint` checks only the syntax. Such a gem could set any option of any cop, so a finding or a layout without it could be wrong.
- A plugin that the project keeps in its own files counts as unknown, even when it has the name of a known gem.
- A gem that is installed but cannot load beside another gem is treated like a missing one. rasp shows the reason that RubyGems gives and no `gem install` command, because installing it again changes nothing.
- A gem that is installed but is no plugin gets advice about its version or about the `require` key.
- An entry for a RuboCop failure in `eval/wide.toml` names the cause in its message, so another RuboCop failure in the same repository is still new.
- An installed gem that needs something missing is named with the reason that Ruby gives, and without an install command for the gem itself.
- `rasp fmt` keeps no cached result of a Ruby file when it cannot tell what RuboCop reads: a config that is a template, that rasp cannot read or that inherits by a pattern, a `.rubocop` file or `RUBOCOP_OPTS` that names another config or code, and code of the project's own cops that finds other files by itself, unless they are below the folder of the code that the config names. rasp reads that code line by line to tell, so a cop that only looks as if it did is slower, and one that hides the load in an unusual way, such as behind a method of its own or a `send`, can still leave an old result.
- `rasp lint` puts a Ruby file that RuboCop's config or defaults exclude, such as one in `tmp/`, in the `skipped` list as left out on purpose, with the built-in cops too. It was counted as checked before.
- Layout cops that undo each other's corrections on a file count as a failure of RuboCop too: `rasp fmt` leaves the file, names the cops and exits 2.
- A layout cop that crashes on a file makes `rasp fmt` leave that file, name it with the cop and exit 2, as `rasp lint` does.
- `rasp lint` without `--fix` never writes, even when `.rubocop` or `RUBOCOP_OPTS` asks for corrections, a config or a report file. rasp does not run an installed RuboCop with such options and uses the built-in cops, and it names what those did not follow. Should an option of that kind still reach RuboCop, rasp turns it off there.
- rasp parses what RuboCop printed once more and compares it with the file, without the spaces inside literals, because spaces there can change without a change in meaning. The guard that runs inside RuboCop compares the exact text.

Found on the way and not changed:

- A cached result of `rasp fmt` does not see an edit in three rare places: code that the config finds only through `RUBYLIB`, code of a gem at a local path outside `lib/rubocop*`, and rules of such a gem outside its root, `config` and `lib`. `RASP_NO_CACHE=1` runs RuboCop again.
- `rasp fmt` run with a config in a subfolder that leaves out a plugin of the root refuses it, as RuboCop does there.
- Syntax warnings can name files that a missing shared style would exclude.
- Gems that a `.rubocop` options file requires get no second run. RuboCop fails there with its own message, and the files count as not checked.
- Cops of a plugin that fails halfway through loading still run.
- RuboCop itself downloads a config that `inherit_from` names by a URL, also when rasp runs without `--online`.
- When RuboCop dies in the middle of a run, `rasp lint` gives the number of files that it did not reach and not their names, as `main` does for every tool that stops.
- When a fix run crashes twice for different reasons, rasp tells only the first one.

## Files that Go, Rust and Ruby tools do not read

- A Rust file outside every crate, or in no target that cargo could build here, is counted as skipped with the reason, and the exit code stays 0. `cargo clippy` does not check it either, and a project with one Windows module would otherwise always fail on Linux. A crate that could not be built makes `rasp lint` exit 2, and the files it holds are counted as not reached.
- A crate that clippy stopped with an error that has no place in a file of the project, such as a missing `#[panic_handler]`, is a failure and never clean. So is a crate that an error stopped in a file whose findings rasp does not print, such as an ignored, vendored or excluded file, or one that does not end in `.rs`.
- A file counts as read when a crate that clippy linted in the run read it, so a file that two workspaces share is never called unchecked. A crate that was only built as a dependency does not count.
- Go files outside every module, and files that wait for a download, that go cannot load or that are left out of the build here, still get the checks of `go vet` that need no types, and a syntax error in them is a finding. They stay in the `skipped` list, because the other checks did not run. A syntax error in a file with `//go:build ignore` is not reported, because no build reads it and it may be a template.
- When only the tests of a Go package cannot be loaded, `go vet` runs on the package without them, and only the test files count as skipped.
- `rasp fmt` exits 2 for a Ruby file that RuboCop cannot parse. A file that only another Ruby version accepts is left as it is with a warning that names `TargetRubyVersion`, as on `main`.
- `rasp fmt` compares the code of a Ruby file before and after RuboCop's layout corrections: the syntax tree and the text of every string, symbol and regular expression. It leaves out the corrections of a cop that change them. So `Layout/ClassStructure`, which moves the parts of a class, does nothing in `rasp fmt` when a project turns it on. When one correction of a cop changes the code, all corrections of that cop in that file are left out in that round.
- What rasp accepts as the same text: a string that is split over several lines, `#{'  '}` for spaces at the end of a heredoc line, two strings joined with `+`, the indentation in a regular expression with the `x` flag outside `[...]` and `(?-x:...)`, and whitespace in a heredoc that `squish` folds.
- Ruby 3.1 to 3.3 adds the width of a line of only spaces to the indentation of the next line of a `<<~` heredoc, and keeps the indentation after a line that ends with a backslash. RuboCop's parser does neither. `rasp fmt` therefore keeps the spaces that Ruby counts, and does not move a heredoc with a line that ends with a backslash.
- RuboCop's parser ends a plain `<<EOS` heredoc at an indented `EOS`, which Ruby reads as text. `rasp fmt` and `rasp lint --fix` correct that, but the findings of `rasp lint` come from RuboCop as it is, so they can name code in such a text. The parser for Ruby 3.3 and older also misreads a heredoc inside another one when a line of the inner one is the end mark of the outer one, or when the inner one is raw and holds `#{...}`: rasp names such a file, does not format it and applies no fix to it.
- `rasp fmt` runs RuboCop from the folder of the nearest config and `rasp lint` from the root of the project, so an `Exclude` of the root config can leave a file out of `rasp lint` that `rasp fmt` still formats.
- `rasp fmt` keeps the data below `__END__` byte for byte, Windows line endings included, and writes the code above it with Unix line endings. It does not remove the empty lines or comments above an encoding comment that Ruby does not read there.
- A regular expression with a class that starts with `]` keeps its whitespace, because Ruby takes a `#` in it for a comment.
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
