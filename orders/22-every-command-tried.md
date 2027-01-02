# every-command-tried

Every command and every option of rasp, tried for real on Linux as a user would, before 0.2.0. Base: origin/settings-with-all-reviews., build the release program once and install it the way the docs say (script, npm package from a local pack, cargo). Finished within 3 hours.
1. Make the list from the program itself (rasp --help, and --help and the guide of every command), not from the docs. Compare it with the docs in site/src/pages/docs, README.md, the plugin skills and the MCP tools: what one names and the other does not know is a fault.
2. Run every example of the docs and of the guides as it stands there, in a fresh folder, and compare the output with the one that is shown. tests/fixtures/docs holds recorded examples: they must come from real runs.
3. Every option once alone, with a wrong value, with a missing value, twice, and with --json where it exists: exit codes as the docs say (0 fine, 1 found something, 2 could not do it), messages that name the way out, nothing on standard output in the JSON forms except JSON, valid JSON for each report format (SARIF, JUnit, GitHub and so on, each checked with its schema).
4. Without network, without git, without HOME, in an empty folder, in a folder without write permission as a user that is not root, with names that hold spaces, umlauts and line breaks, with a closed pipe (rasp ... | head -1), with Ctrl-C.
5. Shell completions for bash, zsh and fish.
Repair what is wrong, one commit each with a test. Another session writes the docs of 0.2.0 (branch wip-docs-for-0-2-0): look what it has changed already and correct sentences only where it has not. Report: a table of all commands, what was tried, what was wrong, what was repaired.
