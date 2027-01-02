# A condition before READY FOR #1095: a wrong "cached" in the base

`complete_all` in src/pipeline/mod.rs of settings-with-all-reviews (and so of your branch) clears `hashes` once for all tasks that have finished, and then computes their keys after the run in one shared memory. In 0.1.10 and 0.1.11 each finished task clears it alone. An independent reader showed by reading what that makes possible, and 0.1.11 dropped a similar change because of it: what spoils the key before the run now spoils the key after it in the same way, both agree, and a wrong result is stored.

Prove both cases with a built program, then repair, each with a test that is red without the repair:
1. `gen/.gitignore` holds `*`, `gen/package.json` needs `file:../g`, `app/package.json` needs `file:../gen`. One `cache = true` task with `cwd = "gen"` (listed first) and one with `cwd = "app"` end together, twice; then a file in `g` changes. `app` must run again. Cause: `Known::of` in src/workspaces/far/mod.rs has the key (folder, workspace) and not whether ignored files were listed.
2. `app/shared` is a link to `../shared-src`, whose package.json needs `file:../g`. A `fmt` step and a `run` task in `app` end together, `fmt` first; then `g` changes. The run task must run again. Cause: the entry of `fmt` in `hashes` has no list of manifests (`manifests: None`) and is used for the run task. The same with a task with `inputs = []` beside one with `**` in the same folder.

Choose the simplest repair that is surely right:
- clear `hashes`, far and around before each `complete`, as 0.1.11 does, if scripts/bench.py stays within 3 % and 100 packages that end together do not get slower than 0.1.11; or
- put `takes_ignored` into the key of the far memory and never use an entry without a manifest list where a list is wanted. Then list in your report every place that reads or writes `hashes` and the far memory, with what each expects under its key.

Two more repairs of 0.1.11 must be in the base: origin/release-0.1.11-trial-plain, src/pipeline/cache.rs (link_on_the_way, link_in_the_way in `restore` and `store`) and the three lines with `self.force` in mod.rs, with their tests in tests/pipeline_outputs.rs. Without them a cached result is written through a symbolic link over source files. Leave .github/workflows/trial.yml of that branch out.
