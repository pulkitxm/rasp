NOT SAFE (work in progress: the review is not finished; every changed line was read, tests are running)

# Review of train-67-2 (RV67)

## Repairs on this branch, one commit each

1. An empty or comment-only `.gitlab-ci.yml` was called broken YAML ("invalid type: Option value"). Now `rasp ci import` says that it holds nothing to run.
2. `rasp ci import` took jobs over that publish: a `git push` or `npm publish` behind a command that rasp does not know, inside tox, a script option, a program of the project, a composer hook or a container. A tox `envlist` with braces or ranges and `TOXENV` hid whole sections. tox environments and cargo aliases that call themselves made the import hang.
3. The git settings of a submodule still started programs in `check --changed`, `fmt --changed` and `spell --changed`.
4. A pipeline task was called cached though an input had changed, when the name of the input holds brackets, such as `app/[id]/page.tsx`: it was read as a glob only.
5. A write through a link that leads out of the project was only refused when both paths were spelled alike. On Windows (`\\\\?\\C:\\` against `C:\\`) they never are. The same comparison refused full paths of the config into the project on Windows and macOS.
6. `rasp lint` of a project of scripts alone, the reports of ruff, `rasp loc` and `fmt --diff` on a terminal sent names and texts of the project to the terminal raw, so a file name could move the cursor or change the title. They are escaped now; colours and links of the tools stay, and lists and diffs in a pipe stay exact (two commits).
7. A wrong value of a rule level, `workspaces`, a pack or `conventional` was answered with "data did not match any variant of untagged enum". The message names what may stand there.
8. `rasp i18n split` wrote files outside of the folder when a key named one (`../../x`, `/tmp/x`), and showed the same number of keys for files of one name in two folders.
9. `rasp i18n extract` said "no hardcoded strings" behind strings it had left, `--check` ended with 0 for them, and `--json` printed loose lines behind the JSON.
10. A script whose name is not valid UTF-8 was called clean by `rasp lint` without being read.
11. The test `an_incomplete_check_is_always_reported`, rewritten by this batch, failed once on busy cores: one case takes four times as long by design and the limit was five. That case uses the helper `tests/support/growth.rs` now.
12. A setting that takes one of a few names was answered with "unit variant, expected string only" when it held a number or a list.
13. `rasp audit web` left a folder out that it cannot list and called the rest clean with exit 0; a page that it cannot read ended the run with "Permission denied" and no name. Both are named now, with exit 2.
14. `rasp schema validate` called a project valid (exit 0) though it could not list one of its folders. It names the folder and ends with 2.
15. `rasp i18n extract --check` said "no hardcoded strings" with exit 0 beside a folder it could not read. It ends with 2 now.
