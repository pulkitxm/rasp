In work, 13:00 UTC. The state to take is `all-repairs-of-0-1-11`: release-0.1.11 at 31e4abe9 and six small commits on top of it.

# Red on release-0.1.11 at df2431b0: "No command gets slower"

`python lint cold` +29.8 %, `lint` +14.2 %, `lint cold` +12.8 %, limit 3 %. Cause: `moves_a_part` in crates/rasp-ruff/src/careful.rs ("Leave copied parts and untyped attributes alone in Python fixes") parses every Python file once more, also those without a finding. Repair: the last commit of `all-repairs-of-0-1-11`, "Read a Python file for marked parts only when a fix would move something". It is being measured.

`run warm` is +1.6 % and `plan` +1.5 % there, so they are no longer a reason; an older version of this note said so.

# The other five commits

They are not new repairs. They take back what "Count every folder that a manifest names in cached tasks" made worse than 0.1.10: react-native with `/tmp` in its settings is never cached without "Never count a folder that the whole system or a person shares", and a project.json of Nx with a comment above a task switches its cache off without "Keep the cache when something above a task cannot be understood". Two more only save time, one is a test.

# Known to be worse than 0.1.10, also with them

The first run in a large repository whose packages share one tsconfig: 200 libraries 0.5 s before and 8.1 s now, 500 libraries 1.3 s and 43.7 s, with tasks that do nothing. A cached run with 500: 0.13 s and 1.2 to 2.1 s. After each finished task all that is known about far folders is forgotten. This must be in the release notes.
