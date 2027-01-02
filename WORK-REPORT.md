# Far folders: state of 12:06 UTC, not finished

For 0.1.11: `patches/` in this branch holds two commits on top of release-0.1.11 at 46b0a772, to be taken with `git am patches/*.patch`.
They are here and not on a branch far-folders-small, because my brief allows a push to my own branch and its wip branch only.

- 0001: folders of the system, the folder for temporary files and the home folder do not count.
- 0002: a workspace or Gradle settings above the task that cannot be understood raise no doubt.

Tested on 604da5e5c with the two patches for the time: pipeline_far 12, pipeline_far_edges 7, pipeline_far_folders 10, all pass.
On 46b0a772 they apply; the build and the count of `run warm` and `plan` still run.

For 0.2.0: this branch itself, with `once.rs`. `python3 scripts/bench.py count --base <26a947d66> --head <981ee841> --limit 3 --jobs 2 --only "run warm" --only plan`:
run warm 34,719,975 to 35,308,227 (+1.7 %), plan 37,303,858 to 37,891,777 (+1.6 %).
The wide alias and the star inside of a path are repaired here, with tests; the last build still runs.
