# Notes: RuboCop with missing plugins

Choices made where the brief left one open:

- When a gem that `.rubocop.yml` asks for is missing, rasp runs the user's RuboCop a second time without it. rasp names the gem, counts the files that were not fully checked and reports the findings of the other cops. `rasp lint` exits 2, as it does for every tool that could not run whole.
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

# Notes: merge with main

main and this branch had both changed what `rasp lint` does when Go, Rust or RuboCop can only check a part of a project. Choices made in the merge:

- The exit codes of main hold everywhere. A tool that failed exits 2 and names itself. Files that could not be checked for another reason are counted as skipped, each with its reason, and do not change the exit code. This branch used exit 1 for both.
- For Rust the code of main stays and the code of this branch that named unchecked crates is gone. Two things of this branch were kept: a package that its workspace lists through a link is linted, and a finding that one crate denies is an error, also when another crate that shares the file only warns.
- For Go the code of main stays and gives the reason for each skipped file. The checks that need no types come from this branch. They run on files outside every module, on packages Go could not load and on files left out of the build. Such files stay counted as skipped, because the other checks did not run on them.
- Go files beside a test file that does not parse are counted as skipped. `go vet` does not check them, and main called them checked.
- When only the tests of a package cannot be loaded, the whole package is skipped, as a test of main demands. This branch checked the code of the package with types.
- Without `--online` Go gets `GOPROXY=off` and `GONOPROXY=none`, and no longer `GOTOOLCHAIN=local`. A Go version that is already in the module cache is used, and private modules are not fetched either.
- A file that a missing plugin's config names under `require` or `plugins` counts for the `rasp fmt` cache as Ruby code, not as a config to follow.
