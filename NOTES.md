# Notes on linting speed

- One walk of the tree serves every part of `rasp lint`. The older walk, one for each kind of file, is still used when the single walk cannot tell which languages a plain walk would find, because a hidden file may be brought back by an ignore rule. A vendored folder that was left out is looked into on its own; one inside a hidden folder also brings back the older walk.
- The JSON that rasp reads back from oxlint is written by rasp's own renderer, because the one in `oxc_diagnostics` counts lines from the start of the file for every finding. `tests/lint_json_positions.rs` compares both.
- Three oxlint rules build their default patterns on first use. Before, every start built them, also when no rule needed them.
- `seize` is a direct dependency only to register its memory barrier while the process has one thread. Later the kernel has to wait for every thread, which costs milliseconds.
- tflint is started only in folders that `tflint --recursive` would lint and in folders with their own `.tflint.hcl`. When there is none, or one of them failed, it is started once more with `--recursive` in an empty folder. That lints nothing, but shows whether tflint runs and can read its config. If it cannot, the folders without a module are named too, unless they are hidden. So a Terraform file in a hidden folder without that config is still not linted when tflint is installed, as before. Naming such a file as unchecked would be better, but changes results.
- The time limit of tflint counts the files of one folder, not all selected files as before. A folder that hangs is given up sooner, and the others keep their findings. A slow folder can run out of time where it did not before, and is then named.
- A link target is seen as changed by comparing its file times with the local clock. On a network share whose clock runs behind, a change made while lychee runs can be missed.
- `rasp spell` splits text into words with its own port of the tokenizer of `typos`, because the original searches a list of characters for every letter it reads. The tests compare both on random text, so they also show when a new version of `typos` reads something in another way.

## Next

- `rasp lint` on one shell or workflow file still walks the project, only to choose between two summary styles.
- With a long list of files, the state of each file is asked many times, about 18 in a count of system calls.
- The Python settings walk the tree also in a project without Python files.
- In a profile of `rasp spell` on the React repository, splitting identifiers into words was the largest part left.
