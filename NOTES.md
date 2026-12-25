# Notes: Go, Rust and Ruby linters that cannot run on everything

## RuboCop with missing plugins

Choices made where the brief left one open:

- When a gem that `.rubocop.yml` asks for is missing, rasp runs the user's RuboCop a second time without it. rasp names the gem, counts the files that were not fully checked and reports the findings of the other cops. `rasp lint` exits 1, because a part of the project was not checked.
- Only for gems known to leave the layout alone does `rasp fmt` still format. For every other missing gem, and for a missing shared style, `rasp fmt` changes nothing and exits 2, and `rasp lint` checks only the syntax. Such a gem could set any option of any cop, so a finding or a layout without it could be wrong.
- A plugin that the project keeps in its own files counts as unknown, even when it has the name of a known gem.
- A gem that is installed but cannot load beside another gem is treated like a missing one. rasp shows the reason that RubyGems gives and no `gem install` command, because installing it again changes nothing.
- A gem that is installed but is no plugin gets advice about its version or about the `require` key.
- An entry for a RuboCop failure in `eval/wide.toml` names the cause in its message, so another RuboCop failure in the same repository is still new.
- An installed gem that needs something missing is named with the reason that Ruby gives, and without an install command for the gem itself.
- `rasp fmt` keeps no cached result of a Ruby file when it cannot tell what RuboCop reads: a config that is a template, that rasp cannot read or that inherits by a pattern, and a `.rubocop` file or `RUBOCOP_OPTS` that names another config or code.

Found on the way and not changed:

- A cached result of `rasp fmt` does not see an edit in three rare places: code that the config finds only through `RUBYLIB`, code of a gem at a local path outside `lib/rubocop*`, and rules of such a gem outside its root, `config` and `lib`. `RASP_NO_CACHE=1` runs RuboCop again.
- `rasp fmt` run with a config in a subfolder that leaves out a plugin of the root refuses it, as RuboCop does there.
- Syntax warnings can name files that a missing shared style would exclude.
- Gems that a `.rubocop` options file requires get no second run. RuboCop fails there with its own message, and the files count as not checked.
- Cops of a plugin that fails halfway through loading still run.
- When a fix run crashes twice for different reasons, rasp tells only the first one.

## Files that Go, Rust and Ruby tools do not read

- A Rust file outside every crate, or in no target that cargo could build here, is named in a warning and the exit code stays 0. `cargo clippy` does not check it either, and a project with one Windows module would otherwise always fail on Linux. A crate that could not be built still makes `rasp lint` exit 1.
- A file counts as read when a crate that clippy linted in the run read it, so a file that two workspaces share is never called unchecked. A crate that was only built as a dependency does not count.
- `go vet` and `go mod tidy -diff` run at the same time, except when `GOFLAGS` holds `-mod=mod`, because vet may then write `go.sum`.
- `rasp fmt` exits 2 for a Ruby file that RuboCop cannot parse. Without a Ruby version in the project, a file that only the old version RuboCop assumes refuses is read as the lowest newer version that accepts it, so correct new code is no error.
- `rasp fmt` compares the code of a Ruby file before and after RuboCop's layout corrections: the syntax tree and the text of every string, symbol and regular expression. It leaves out the corrections of a cop that change them. So `Layout/ClassStructure`, which moves the parts of a class, does nothing in `rasp fmt` when a project turns it on. When one correction of a cop changes the code, all corrections of that cop in that file are left out in that round.
- What rasp accepts as the same text: a string that is split over several lines, `#{'  '}` for spaces at the end of a heredoc line, two strings joined with `+`, the indentation in a regular expression with the `x` flag outside `[...]` and `(?-x:...)`, and whitespace in a heredoc that `squish` folds.
- Ruby 3.1 to 3.3 adds the width of a line of only spaces to the indentation of the next line of a `<<~` heredoc, and keeps the indentation after a line that ends with a backslash. RuboCop's parser does neither. `rasp fmt` therefore keeps the spaces that Ruby counts, and does not move a heredoc with a line that ends with a backslash.
- `rasp fmt` changes nothing in a Ruby file that has Windows line endings below `__END__` and needs a correction, because RuboCop would rewrite that data. It does not remove the empty lines or comments above an encoding comment that Ruby does not read there.
- A regular expression with a class that starts with `]` keeps its whitespace, because Ruby takes a `#` in it for a comment.
- `rasp lint --fix` keeps a clippy fix only when clippy checked the whole crate in the run after it. A crate that clippy could not check in full gets fixes only when a denied lint of its own is what stopped it. Such fixes wait for the next passes, four in all. When another denied lint stays after that, all fixes of that crate are taken back.
- The count of instructions for `spell` in ci.yml can move by up to 4% when nothing about `spell` changed. The typos library looks up characters in a constant string, and the cost of that depends on the address the linker gives the string.

Known limits:

- A clippy fix in a file that an unchecked crate also compiles is taken back only when the file belongs to a package that holds the root of a target of that crate. A file that such a crate reads by `#[path]` or `include!` alone is not known.
- When a fix lets cargo reach a crate with a compile error of its own, rasp takes back all fixes of that workspace, because it cannot tell which one is to blame.
- A Rust file that rustc opens without compiling it is not named: one that starts with `#![cfg(windows)]`, or one that is only the text of `include_str!`.
- The JSON report does not hold these warnings; they are on the standard error only.
- With `--remap-path-prefix` in the rustflags, clippy names its files by paths that rasp does not know, and their findings are lost. This is older than this work.
