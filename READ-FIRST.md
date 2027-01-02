# Your version goes into 0.2.0: three repairs first, then the new base

An independent reader compared this branch with a second one (wip-cached-behind-a-setup-task-5, provided.rs). Yours was chosen, because it compares the programs before and after instead of guessing from the text of scripts. It does not go into 0.1.11: that release takes only what loses code or is wrongly green. Take your time for what follows, prove each point first (found by reading only), delete this file, and finish with your report and READY.

Repairs, each with a test:
1. Wrong "cached" when a setup task passes without installing (pipeline/mod.rs:1203, 1619). `curl ... | sh` fails and ends with 0, the check is `command -v ffmpeg || echo without`: the result for "ffmpeg missing" is stored, and fresh machines find that plain key first and never install. 0.1.10 does it too. When a setup task in front and the task itself name a program that is missing, leave the plain key out until the setup task has run; write the early note only when the program is there afterwards; rasp plan the same. The other branch has a test for it.
2. New in yours: a program that arrives while the task runs (brought.rs:201-208, mod.rs:1177). check is behind S1 and running while an unrelated setup task S2 installs jq; brought_during takes jq out again, and the result is stored as "jq missing". Undo only what the task brought itself; when a neighbour brought a program that counts, store nothing.
3. Wrong owner (brought.rs:101-104). S1 only prints "deno", S2 beside it installs deno, check needs S1 only: S1 gets the credit, so a changed S2 does not run check again. When a neighbour names the program too, treat it as not certain.
Keep: a setup task that is up to date writes no early note.

Then the new base: origin/settings-with-all-reviews, or wip-settings-with-all-reviews as soon as it holds src/workspaces/far (the far folders of 0.1.11), until then wip-far-folders-in-0-1-11 for trying.
- node_key: write read_by around Beyond::of, so that it gives content, folders, named_files and doubt, and use it in node_key and in reading.
- around.forget() and far.forget() belong into one function, called in both places; without it old knowledge about manifests gets into the next key.
- src/pipeline/kept.rs exists only there: line 72 has to call hash_folder or takes_ignored is lost; line 263 remembers folders per task for the whole run, and far folders must not go through that, because a task can change a manifest.
- A test for all of it together: fresh machine, setup task, changed far folder, and a manifest that changes during the run.
Then both suites, scripts/two-machines.py, clippy for Windows, and the numbers that are still missing in your report (@NUMBERS@, @BASE@).
