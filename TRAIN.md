# Train 07

#795 IN
#802 IN
#806 IN
#814 IN
#817 IN
#901 IN

## How the pull requests were combined

- #795 and #848 (already on main) both gave `rasp run` the token of the action. The rule of main stays: the action always passes the token, and rasp always keeps it from the tasks. So `RASP_WITHHOLD_GITHUB_TOKEN` of #795 is gone, and its preflight, warnings, identity workflow and docs are kept. The CI job of the action now expects a check run by the app, or by github-actions when the app cannot be used.
- #802 is the complete form of the license work. #814 carries an older copy of it, and so does #799 of train-02: whichever train lands second should keep `scripts/licenses.py` and `packaging/licenses/components.toml` of #802, add its own components there and run `python3 scripts/licenses.py`.
- The components of the Dart formatter (#814) and of mago (#901) were added to that manifest.
- #806 counts processor time for the limits of tools, #901 counts from the last output of the PHP process. Both hold: the clock starts again with every output of that process.
- #411 is contained in #901.

- While a clone was shallow, git picked a wrong merge base for #901. The history was completed and every merge was compared with a merge from the right base.
- `src/cli.rs` lost two lines of #814 in the merge at first; a commit on train-07 brings them back (a Dart file that could not be linted fails the run).
- Two workflows of the train run on pull requests by their paths: packages.yml (#802) and twice.yml (#806). Both match this train, so its CI run includes them. #906 on main moved other costly workflows off pull requests; the same can be done with these two later.

Progress: a first run of the whole suite (513 test binaries) found three real failures, all fixed on train-07. A second full run on the head is under way.
