Can 0.1.11 go out? Not answered yet: the branch with all repairs holds no repair so far.

# A stranger tries 0.1.11 (R11)

In work. Tested at the moment: `release-0.1.11` (0e8ef11b) with b64c003d, f2662f85, 6f739643, 8be692f3, cde42cfe and the state 9ce5f3a1 of `wip-far-folders-in-0-1-11` on top, against the released 0.1.10.

## Findings

From reading only, still to be proven with the program (beside the nine points of READ-FIRST.md on `wip-far-folders-in-0-1-11`, which I do not repeat):

1. .NET, a property that is known too late (src/workspaces/far/manifests.rs, `dot_net`): for a task at the top, `App/App.csproj` is read before `Directory.Build.props`, because files come in the order of their names. `$(LibDir)/Lib.csproj` is then unknown, raises doubt, and the task is never cached. The same for `$(SolutionDir)`.
2. A workspace above a task with `cwd` that cannot be understood (src/workspaces/far/above.rs, `workspace_above`), for instance one broken package.json in another member: the task is never cached any more. In 0.1.10 it was.
3. Links behind links (src/pipeline/cache.rs, `below_links`): every link that is found behind a linked folder is now followed too, without a limit. A linked folder that holds a link to a large folder outside is walked whole.
