# Linting speed

- One walk of the tree serves every part of `rasp lint`. The survey in `src/survey.rs` does it. An earlier version of this work had its own walk, and only its tests are kept: `tests/lint_locked_folder.rs` holds that a folder that cannot be opened is named and hides no finding of another folder. The survey left the files of such a folder out without a word, and now the folder is named and the run is incomplete.
- The JSON that rasp reads back from oxlint is written by rasp's own renderer, because the one in `oxc_diagnostics` counts lines from the start of the file for every finding. `tests/lint_json_positions.rs` compares both.
- Three oxlint rules build their default patterns on first use. Before, every start built them, also when no rule needed them.
- `seize` is a direct dependency only to register its memory barrier while the process has one thread. Later the kernel has to wait for every thread, which costs milliseconds.
- rasp runs the rules of tflint itself and starts tflint only for the rules of plugins, once in each folder with a module. `tests/tflint_folders.rs` holds that a folder where tflint stops or hangs is named and does not hide the findings of the others.
- cargo is asked once for each workspace, not for each file or manifest. A workspace that cargo cannot read is named as not checked, so it is not asked a second time.
- Checkstyle and PMD results are kept only for a file that was checked completely. The rules are read once per run, so the key and the linter see the same config, and PMD is keyed by the download it really uses.
- A link target is seen as changed by comparing its file times with the local clock. On a network share whose clock runs behind, a change made while lychee runs can be missed.
- `rasp spell` splits text into words with its own port of the tokenizer of `typos`, because the original searches a list of characters for every letter it reads. The tests compare both on random text, so they also show when a new version of `typos` reads something in another way.

## Next

- `rasp lint` on one shell or workflow file still walks the project, only to choose between two summary styles.
- With a long list of files, the state of each file is asked many times, about 18 in a count of system calls.
- In a profile of `rasp spell` on the React repository, splitting identifiers into words was the largest part left.
- `rasp lint` still says nothing about a JavaScript, Java, shell or Markdown file whose name is not valid UTF-8, or about a broken symlink given next to a real file. A missing JavaScript file given as the only path makes it lint the whole project. `rasp fmt --check` names all three. These gaps are older than this work.
- `scripts/bench.py count` allows `spell cold` 2 percent more, because of a search in the tokenizer of `typos`. rasp no longer calls that tokenizer, so the allowance can go once main has this work.
