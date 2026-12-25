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
- `rasp fmt` keeps no cached result of a Ruby file when it cannot tell what RuboCop reads: a config that is a template, that rasp cannot read or that inherits by a pattern, and a `.rubocop` file or `RUBOCOP_OPTS` that names another config or code.

Found on the way and not changed:

- A cached result of `rasp fmt` does not see an edit in three rare places: code that the config finds only through `RUBYLIB`, code of a gem at a local path outside `lib/rubocop*`, and rules of such a gem outside its root, `config` and `lib`. `RASP_NO_CACHE=1` runs RuboCop again.
- `rasp fmt` run with a config in a subfolder that leaves out a plugin of the root refuses it, as RuboCop does there.
- Syntax warnings can name files that a missing shared style would exclude.
- Gems that a `.rubocop` options file requires get no second run. RuboCop fails there with its own message, and the files count as not checked.
- Cops of a plugin that fails halfway through loading still run.
- When a fix run crashes twice for different reasons, rasp tells only the first one.

## Files that Go, Rust and Ruby tools do not read

- `main` got its own report of the Go and Rust files that no tool could check while this work was open: each one is in the `skipped` list of the JSON report and in the count of the summary. This branch keeps that report and its exit codes: files that wait for a download, or that are not part of the build here, leave the exit code to the other files, and a tool that ran and failed exits 2.
- Go files that wait for a download, that go cannot load or that are left out of the build here still get the checks of `go vet` that need no types, and a syntax error in them is a finding. They stay in the `skipped` list, because the other checks did not run.
- When only the tests of a Go package cannot be loaded, `go vet` runs on the package without them, and only the test files count as skipped.
- `rasp fmt` exits 2 for a Ruby file that RuboCop cannot parse. Without a Ruby version in the project, a file that only the old version RuboCop assumes refuses is read as the lowest newer version that accepts it, so correct new code is no error.
- `rasp fmt` compares the code of a Ruby file before and after RuboCop's layout corrections: the syntax tree and the text of every string, symbol and regular expression. It leaves out the corrections of a cop that change them. So `Layout/ClassStructure`, which moves the parts of a class, does nothing in `rasp fmt` when a project turns it on. When one correction of a cop changes the code, all corrections of that cop in that file are left out in that round.
- What rasp accepts as the same text: a string that is split over several lines, `#{'  '}` for spaces at the end of a heredoc line, two strings joined with `+`, the indentation in a regular expression with the `x` flag outside `[...]` and `(?-x:...)`, and whitespace in a heredoc that `squish` folds.
- Ruby 3.1 to 3.3 adds the width of a line of only spaces to the indentation of the next line of a `<<~` heredoc, and keeps the indentation after a line that ends with a backslash. RuboCop's parser does neither. `rasp fmt` therefore keeps the spaces that Ruby counts, and does not move a heredoc with a line that ends with a backslash.
- `rasp fmt` changes nothing in a Ruby file that has Windows line endings below `__END__` and needs a correction, because RuboCop would rewrite that data. It does not remove the empty lines or comments above an encoding comment that Ruby does not read there.
- A regular expression with a class that starts with `]` keeps its whitespace, because Ruby takes a `#` in it for a comment.
