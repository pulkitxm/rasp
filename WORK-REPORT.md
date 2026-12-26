NOT SAFE (work in progress: the review is not finished; every changed line was read, tests are running)

# Review of train-67-2 (RV67)

## Repairs on this branch, one commit each

1. An empty or comment-only `.gitlab-ci.yml` was called broken YAML ("invalid type: Option value"). Now `rasp ci import` says that it holds nothing to run.
2. `rasp ci import` took jobs over that publish: a `git push` or `npm publish` behind a command that rasp does not know, inside tox, a script option, a program of the project, a composer hook or a container. A tox `envlist` with braces or ranges and `TOXENV` hid whole sections. tox environments and cargo aliases that call themselves made the import hang.
3. The git settings of a submodule still started programs in `check --changed`, `fmt --changed` and `spell --changed`.
