# hooks-in-real-life

Base: origin/settings-with-all-reviews. Git hooks touch work that is not committed yet, so a fault there loses people's code. 0.1.10 lost unstaged edits when several hook runs started at once; that is repaired, and it shows that the area needs more.

1. A program that plays a person: random edits, git add -p, partly staged files, new, deleted, renamed and binary files, links, file modes, submodules, worktrees, a merge, rebase, cherry-pick and amend in progress, sparse checkout, autocrlf, a path with spaces and umlauts, files of 100 MB; then a commit or push through rasp hooks with fixes that change files, with steps that fail, and with Ctrl-C, kill -9 and a full disk in every phase. After each: no byte of staged or unstaged work is lost, and the index is what it should be. At least 20,000 runs with git of three versions.
2. Two to eight runs at once in one folder and in several worktrees of one repository.
3. Moving from husky, lint-staged, lefthook, pre-commit and simple-git-hooks: 60 public projects, the same files are checked before and after, and --remove-sources deletes nothing that was not taken over.
4. Editors and agents that commit without a terminal.
Each fault with a test that fails without the repair.
