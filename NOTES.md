# Notes on linting speed

- One walk of the tree serves every part of `rasp lint`. The older walk, one for each kind of file, is still used when the single walk cannot tell which languages a plain walk would find, because a hidden file may be brought back by an ignore rule. A vendored folder that was left out is looked into on its own; one inside a hidden folder also brings back the older walk.
- The JSON that rasp reads back from oxlint is written by rasp's own renderer, because the one in `oxc_diagnostics` counts lines from the start of the file for every finding. `tests/lint_json_positions.rs` compares both.
- Three oxlint rules build their default patterns on first use. Before, every start built them, also when no rule needed them.
- `seize` is a direct dependency only to register its memory barrier while the process has one thread. Later the kernel has to wait for every thread, which costs milliseconds.
- tflint is started only in folders that `tflint --recursive` would lint, so a Terraform file in a hidden folder is still not linted when tflint is installed, as before. Naming such a file as unchecked would be better, but changes results.
- A link target is seen as changed by comparing its file times with the local clock. On a network share whose clock runs behind, a change made while lychee runs can be missed.
- `rasp spell` splits text into words with its own port of the tokenizer of `typos`, because the original searches a list of characters for every letter it reads. The tests compare both on random text, so they also show when a new version of `typos` reads something in another way.

## Next

- `rasp lint` on one shell or workflow file still walks the project, only to choose between two summary styles.
- `rasp fmt --check` on svelte gains nothing from the cache. Find out which files are formatted again.
- With a long list of files, each file is asked for its state about 18 times.
- The Python settings walk the tree also in a project without Python files.
- Splitting words and looking them up is now the largest part of `rasp spell`.
