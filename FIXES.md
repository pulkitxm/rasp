# Git in all its states: rasp hooks, --staged, --changed, --affected

Base: c1f7ce4673daa4e6a937c5eea334bd3651c401fd. Branch: git-states.

## Faults and fixes

Each fault was shown by a command on a binary of the base, each fix has a commit of its own, and each has a test in tests/hooks_git_states.rs that fails on the commit before.

| Fault | What a user saw | Now |
|---|---|---|
| Names that are not Unicode | A staged file named in Latin-1 blocked every commit: "is not in the cache". A linked worktree of such a folder left a stray folder with a wrong name beside the project | rasp keeps the bytes of a name, and passes them to the shell |
| A link that becomes a file (git calls it a type change) | No command saw the file, and its unstaged part was not set aside: "no matching files" | It is a staged file like any other |
| Staged links and submodules | `{staged_files}` held them, so `rasp fmt {staged_files}` followed the link, or went into the submodule, and rewrote files that nobody had staged | Commands get regular files only, as lint-staged and pre-commit do |
| A folder in the place of a staged file | The command ran on all the files of that folder | The hook stops before it touches anything, and names the file and the two ways out |
| `--staged`, `--changed`, `--affected` and links | `rasp fmt --staged` rewrote the target of a staged link, outside the scope | Links are left out |
| A repository with sha256 names | `git push --delete` was blocked: "bad object 000..." | The zero name may have any length |
| A push of a merge | What only the merge commit changed was missing from `{push_files}`, so it was not checked | It is in the list |
| `git commit --amend` and post-rewrite | The hook compared with an old ORIG_HEAD, or found nothing | It uses the two commits that git names on stdin |
| A hook within a hook | `git checkout` in a pre-commit command ran post-checkout, which refused: "a previous hook run was stopped" | It runs. A second pre-commit still refuses |
| A cancelled commit | Ctrl-C in a parallel hook ended with status 0, and **the commit went through unchecked**. SIGTERM or SIGHUP left the unstaged work outside the work tree | rasp puts everything back and fails |
| A signal while the work is put back | rasp died, or stopped, with part of the unstaged work not yet back | The signal is only noted, the work is put back, and the hook fails |
| `git commit <file>` | The fix of the hook was committed, but the index kept the old text: the next commit would have reverted the fix | The fix is staged in both |
| A sparse checkout | A fix of a file outside of it could not be staged, which blocked the commit | It is staged |
| A tracked file in an ignored folder (`.vscode/` in gitlab-ui, gitlab-runner and cli) | A hook that fixed it, **or any file in the same commit**, was blocked: "ignored by one of your .gitignore files" | It is staged, since git tracks it |
| A file named `a{1}.txt` | The command got `a.txt` | Arguments are filled in before the names |
| Thousands of staged files (4877 in git, fewer with long names) | "cannot start sh: Argument list too long", no commit possible | The command runs in parts, as with lint-staged. One failing part fails the command |
| `rasp hooks migrate`, then `--remove-sources` as it advises | Refused: "already has [hooks]". A lefthook.yml with only comments: "is not a mapping" | Both work, and nothing is deleted when `[hooks]` differs from what the old files say |

The docs of hooks say what is new: links and submodules, long lists, amend, signals.

## Random histories

A script made repositories at random and ran the same git command twice from the same state: once with `--no-verify`, once with the hook of rasp. It then compared the whole state with the one before and with the one of plain git: the commit, the index, every file of the work tree with its mode, and what is left in the git directory. It also noted what the hook saw: every file that a command got had to hold exactly what was staged. The states: a plain one, without a commit, a merge with and without conflicts, a squash, cherry-pick, revert, rebase, bisect, a detached head, a linked worktree with and without its own config, a sparse checkout, another index file, a shallow clone, submodules, sha256, 14 git settings, filters and eol attributes, ignored folders with tracked files, and names with blanks, line ends, quotes, a leading dash or colon, brackets, and bytes that are not Unicode. The commits: plain, --amend, --only, --include, -a. The hooks: fix, append, delete, fail, fail after a fix, an own `git add`. Another run sent SIGINT, SIGTERM or SIGHUP at a random moment, and another compared `--staged`, `--changed` and `--affected` with lists made from git itself.

| Run | Base | git-states |
|---|---|---|
| Histories, first run | 114 of 762 fail | 0 |
| Histories, later runs | 35 of 479 fail | 0 of 9641 with the final fixes. About 10000 before them found the sparse checkout (fixed) and git's own limit with `--only` (below) |
| As a user that is not root | not run | 0 of 1245 fail |
| Signals at a random moment | shown by tests, see above | 0 of 493 lose or change anything. Once `sed -i`, stopped by the signal, left its own temporary file |
| `--staged`, `--changed`, `--affected` | links followed | 0 of 885; 5 differences were files with broken UTF-8, which the script did not expect rasp to check |

## Real projects

Each project got a pre-commit command that changes a line of each staged file. Each round changed 1 to all files, staged them, changed 40% of them again, sometimes turned a link into a file, and committed, sometimes with --amend. After each commit the script compared the commit and all changed and untracked files with what they should be. A round is bad when the commit was blocked, held unstaged text, lacked a fix, or changed a file. The rounds, seeds and files were the same for both binaries. The clones were shallow (30 commits) and are deleted.

| Project | Commit | Files | Bad of 3 rounds, base | Bad, git-states | Why on the base |
|---|---|---|---|---|---|
| gitlab.com/gitlab-org/cli | 2aa6d7483ba8 | 2158 | 2 | 0 | tracked files in ignored folders |
| gitlab.com/gitlab-org/gitlab-ui | 8660f9fec8cb | 1774 | 1 | 0 | the same |
| gitlab.com/gitlab-org/gitlab-runner | 27dbb2583888 | 1516 | 1 | 0 | a link that became a file was not checked |
| gitlab.com/graphviz/graphviz | 81e85d21db2a | 3325 | 2 | 0 | the same |
| git.kernel.org git/git | b8df996a24bc | 4882 | 3 | 0 | the same, and too many files for one command |
| gitlab.com/fdroid/fdroidserver | 08c94c9e0062 | 1083 | 0 | 0 | |
| gitlab.com/gitlab-org/gitlab-svgs | ce7ebb7ce0b4 | 760 | 0 | 0 | |
| gitlab.com/inkscape/inkscape-docs/documentation | 568a8b0eb749 | 575 | 0 | 0 | |
| gitlab.com/commonground/haven/haven | 34bbc8d6b10d | 734 | 0 | 0 | |

In earlier rounds with other seeds gitlab-runner failed on the base for its ignored `.vscode` too. `rasp hooks migrate --dry-run` read the lefthook.yml of cli and gitlab-svgs and the .pre-commit-config.yaml of haven.

Also tried by hand, without a fault on the branch: Git LFS (a pointer staged in part, the hooks of LFS kept as `<hook>.pre-rasp` or called), a clone with skipped smudge, husky 9 and lefthook installed before rasp, a shared and an empty core.hooksPath, dotfiles with GIT_DIR and GIT_WORK_TREE, a commit in a submodule, an edited rebase, GIT_INDEX_FILE, a push from a shallow clone, from a linked worktree and of tags, and a bare repository.

## Choices made

- A command that gets too many files runs several times, one after another. This is what lint-staged does. The limit is 120,000 bytes, and 28,000 on Windows.
- A type change counts as staged, as in pre-commit. Links and submodules are never passed, as in lint-staged and pre-commit.
- A hook that a signal stops fails with status 1. When only rasp gets SIGTERM or SIGHUP and the commands run one after another, it waits for the running command and then puts everything back.

## Known differences

- `git commit --only` with an own GIT_INDEX_FILE, or with a hook command that itself runs `git add`, leaves the old text in the index that remains. This is how git works: only rasp's own restaging can reach both.
- A name that is not Unicode is passed as `"$(printf '\351')"`, so that the shell gives the command the right bytes while the script itself stays valid text. A `regex` filter sees such a name with replacement characters.
- When a hook fails and its text overlaps unstaged edits, that text is kept in `rasp-kept` and named, and after SIGKILL the edits are in `rasp-unstaged`. Both are documented.
- When two placeholders in one command each hold too many files for one command, the start still fails with "Argument list too long".
- `rasp hooks install` fails in a repository whose core.worktree points outside of it, because git itself does. The hooks run there.
- In a bare repository the message is git's own: "this operation must be run in a work tree".
- `src/ci/work.rs` still loses the bytes of names that are not Unicode when it keeps a copy of the work. No copy is made then, nothing is lost.

## For others

- Git LFS pointers: commit a pointer as p.json and p.c. `rasp check --staged` calls p.json invalid JSON, `rasp lint --staged` lints p.c as code, while `rasp fmt --check --staged` says "not fixed: a Git LFS pointer". The first two could leave pointers out as well.
- `rasp schema validate --staged` still follows a staged link.
- `rasp hooks install --force` moves the pre-push hook of Git LFS to `pre-push.pre-rasp`, and then LFS files are no longer uploaded unless a command calls `git lfs pre-push`. Without --force nothing is moved. A hint would help.
- `src/child.rs`: `ignored_signals` became visible in the crate. Nothing else changed there. `src/workspaces/mod.rs` has two changed lines, for `--affected`.

## Checks

- cargo fmt --all --check; cargo clippy --all-targets -- -D warnings; a check with --no-default-features; scripts/clippy-elsewhere.py, which lints all targets for x86_64-pc-windows-msvc and aarch64-apple-darwin: pass.
- cargo test --workspace --no-fail-fast, in shards: all pass but those that need the official tools in the version of CI. tests/oxlint_parity.rs and the deadcode tests stop with "oxlint, knip, vulture must be installed". 4 tests of grep_parity, 3 of ruff_parity and 1 of fmt_js_unformatted fail in the same way with the binary of the base, because rg, ruff and prettier have other versions here.
- The new tests 30 times with 10 processes at once on 4 cores (load 39): 600 of 600 pass.
- As a user that is not root: honest_files 26, hooks 37, hooks_git_states 20, hooks_unstaged 19, hooks_migrate_pre_commit 31, scoped_files 5, changed_ref 3, changed_file_names 2, ci_unchecked 17 pass. ci_hooks: 30 of 32, the other two could not download shellcheck and lychee under that user, and pass as root.
- scripts/bench.py count against the newest train-ci-parts of that hour (f0d11bc): every command between -1.2% and +0.1%, the binary +0.02%. Only small edits for clippy came after this build and after the check of each commit in the next line.
- After each commit of the branch the tests of that commit pass, and the tests of the next commit fail.
- The base in the branch is train-ci-parts at 4773365, merged as the last commit. #982 was not on main yet.

## Not tried

- macOS and Windows, and file systems that ignore case. The Windows target was only checked by the compiler.
- Projects on github.com: this container reaches only this repository there, so the projects come from gitlab.com and git.kernel.org.
- The tools lefthook and pre-commit were read and migrated from, not run side by side on all histories.

FIX READY 04650f164415bae9ef52a78ec1ff52bb11569592
