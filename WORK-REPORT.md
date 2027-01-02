# Work report: a green wide sweep for 0.2.0

Work in progress. Base: one-settings-file-and-more-rules at 5a9b02bf.

## What was wrong and what changed

1. **oxlint stopped for a whole repository** (polarsource/polar). `clients/.oxlintrc.json` sets `typeAware`, there is no config above it, and oxlint refused the run: no script was checked. rasp now leaves the options of a whole run out of the topmost configs when nothing lies at the top, names them in a warning and checks the files. Below another config they stay an error. Test: `tests/oxlint_incomplete.rs`, 1 of its 2 new tests fails with the old program.
2. **`rasp deadcode` did not read Flow** (react/react, facebook/react, react/create-react-app). A script that is no JavaScript is now read once more with types. In react/react 153 of the 267 files that were not read are read now. Another 53 were never reached before and are named now, so 167 stay unread. The files called unused went from 851 to 584. In create-react-app 13 became 5, two dependencies are no longer called unused by mistake (settle-promise, source-map), and the 8 new findings were each looked up and are right. Test: `tests/deadcode_flow.rs`.
3. **calogica/dbt-expectations is gone.** metaplane/dbt-expectations serves the same commit.
4. **Files that no tool can read** are in the manifest, each with its true reason.
5. **Swift**: 0.2.0 gives up six rules for code that rasp fmt writes (commit "Accept in rasp lint what rasp fmt writes for Swift"). 59 new entries hold the exact numbers of 48 projects.

## Still open

- Flow syntax that TypeScript does not have (`import typeof`, `opaque type`, `?() => void`, casts such as `(x: any)`) is still not read. Such files are named and the command ends with exit 2, as before.
- The report of sweep 52614222761 could not be read: its host is blocked in this container. Only the public annotation was. All failures were reproduced here.
