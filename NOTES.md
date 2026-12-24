# Notes on linting speed

- One walk of the tree serves every part of `rasp lint`. It also tells which languages the project holds, by the same rules as the walk of `tools::walk_sources`: code in a hidden folder counts, unless rasp always leaves that folder out. A vendored folder that was left out is looked into on its own.
- The JSON that rasp reads back from oxlint is written by rasp's own renderer, because the one in `oxc_diagnostics` counts lines from the start of the file for every finding. `tests/lint_json_positions.rs` compares both.
- Three oxlint rules build their default patterns on first use. Before, every start built them, also when no rule needed them.
- `seize` is a direct dependency only to register its memory barrier while the process has one thread. Later the kernel has to wait for every thread, which costs milliseconds.
- tflint is started only in folders with a Terraform module and in folders with their own `.tflint.hcl`. A module in a hidden folder is linted too, but nothing below `.terraform`, where Terraform keeps what it downloads. When there is none, or one of them failed, it is started once more with `--recursive` in an empty folder. That lints nothing, but shows whether tflint runs and can read its config. If it cannot, the folders without a module are named too.
- A folder whose own files are fine, but that calls a module tflint cannot read, is named as not linted, with the place of the error. The error itself is a finding when its file was linted too.
- The time limit of tflint counts the files of one folder, not all selected files as before. A folder that hangs is given up sooner, and the others keep their findings. A slow folder can run out of time where it did not before, and is then named.
- A link target is seen as changed by comparing its file times with the local clock. On a network share whose clock runs behind, a change made while lychee runs can be missed.
- `rasp spell` splits text into words with its own port of the tokenizer of `typos`, because the original searches a list of characters for every letter it reads. The tests compare both on random text, so they also show when a new version of `typos` reads something in another way.

## Next

- `rasp lint` on one shell or workflow file still walks the project, only to choose between two summary styles.
- With a long list of files, the state of each file is asked many times, about 18 in a count of system calls.
- The Python settings walk the tree also in a project without Python files.
- In a profile of `rasp spell` on the React repository, splitting identifiers into words was the largest part left.
