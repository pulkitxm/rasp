Can 0.1.11 go out? Not answered yet: the branch with all repairs holds no repair so far.

# A stranger tries 0.1.11 (R11)

In work. Tested at the moment: `release-0.1.11` (0e8ef11b) with b64c003d, f2662f85, 6f739643, 8be692f3, cde42cfe and the state 9ce5f3a1 of `wip-far-folders-in-0-1-11` on top, against the released 0.1.10.

## Findings

From reading only, still to be proven with the program (beside the nine points of READ-FIRST.md on `wip-far-folders-in-0-1-11`, which I do not repeat):

1. .NET, a property that is known too late (src/workspaces/far/manifests.rs, `dot_net`): for a task at the top, `App/App.csproj` is read before `Directory.Build.props`, because files come in the order of their names. `$(LibDir)/Lib.csproj` is then unknown, raises doubt, and the task is never cached. The same for `$(SolutionDir)`.
2. A workspace above a task with `cwd` that cannot be understood (src/workspaces/far/above.rs, `workspace_above`), for instance one broken package.json in another member: the task is never cached any more. In 0.1.10 it was.
3. Links behind links (src/pipeline/cache.rs, `below_links`): every link that is found behind a linked folder is now followed too, without a limit. A linked folder that holds a link to a large folder outside is walked whole.

Seen with 0.1.10, and the code is the same in 0e8ef11b with the repairs of 10:05 (both are also in READ-FIRST.md of `wip-right-answers-in-0-1-11`, here with one more input each):

4. `extend-exclude = 'pb2.py'` of Black with `x_pb2.py`, `'data/cases'` with `tests/data/cases/a.py`, `'/gen/out/'` with `a/gen/out/a.py`: `config migrate --remove-sources` says imported and removes the table, then `rasp fmt` rewrites the file that Black left out (src/migrate/python.rs, `exclude_glob`).
5. Astro: `--- <p>a</p>` and `debugger; ---` as the closing fence hide the whole block from lint, exit code 0. The compiler of Astro takes all of these.
