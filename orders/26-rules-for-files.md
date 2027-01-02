# rules-for-files

Planned for 0.3.0, released earlier if it is proven in time. Three kinds of rules about files that projects now write scripts for, all set in rasp.toml, each its own commit with tests and a docs section:
1. Paths: [[files.rule]] or the form that fits the settings best: for a pattern of paths, what must exist beside it, what must not exist, how names are written (kebab-case, and so on), how large a file may be in bytes or lines, which files must be executable or must not, and text that must or must not be in it. The message is the project's own sentence.
2. Budgets for media: images, video, fonts and sound in a folder: bytes, width and height, format, length, and a sum for the folder. Read the headers, do not decode whole files.
3. Front matter: the YAML or TOML head of Markdown and MDX files is checked against a JSON schema named in rasp.toml, with the line of the wrong value.
Take the way how rasp names rules, levels, ignore comments and JSON output. Nothing gets slower when none is set (limit 3 percent, scripts/bench.py count); with rules set, files are read once. Editor and --changed work too. Try each on five public projects that have such a script today, and show that rasp finds the same.
