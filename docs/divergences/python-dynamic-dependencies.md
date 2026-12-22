# Python: no dependency findings when the dependencies are dynamic

`dynamic = ["dependencies"]` leaves the list to the build backend, for example
to a Hatch plugin or to `setup.py`. deptry 0.25.1 then sees a project with no
dependencies and reports every import as missing. rasp reads the files that
`[tool.setuptools.dynamic]` names, and in the other cases it prints a warning
and leaves the dependency checks out. Test: `tests/deadcode_deptry.rs`.

deptry also skips notebook cells whose `source` is one string instead of a list
of lines. rasp reads both forms.
