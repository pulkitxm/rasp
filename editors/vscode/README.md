# rasp for VS Code

Shows what [rasp](https://rasp.pulkit.page) finds in the open file as you type, formats with `rasp fmt` and offers every fix. It runs the `rasp` on your machine with the config of your project, so the editor and CI agree.

## Install

The extension needs the `rasp` program, version 0.1.7 or newer. [Install it](https://rasp.pulkit.page/docs/) and check that `rasp lsp --help` works. If VS Code cannot find it, set `rasp.path` to the full path of the program.

On Windows an install with npm puts a `rasp.cmd` on your `PATH`, which VS Code cannot start. Set `rasp.path` to the program that this prints:

```sh
node -p "require(require('path').join(require('child_process').execSync('npm root -g',{encoding:'utf8'}).trim(),'@pulkitxm/rasp/platform.js')).binaryPath()"
```

## Format and fix on save

```json
{
  "editor.defaultFormatter": "pulkitxm.rasp-lsp",
  "editor.formatOnSave": true,
  "editor.codeActionsOnSave": {
    "source.fixAll.rasp": "explicit"
  }
}
```

`source.fixSpelling.rasp` corrects misspelled words and is never part of fix all.

## Settings and commands

| Name                                | What it does                                                     |
| ----------------------------------- | ---------------------------------------------------------------- |
| `rasp.path`                         | The program to run. The default is `rasp`, found on your `PATH`. |
| `rasp.trace.server`                 | Writes the messages between VS Code and rasp to the log.         |
| `rasp: Restart the Language Server` | Starts rasp again, for example after an update.                  |
| `rasp: Show the Log`                | Opens the log of the extension.                                  |

rasp runs the linters and the config of a project, so the extension stays off until you trust the workspace.

The [guide](https://rasp.pulkit.page/docs/commands/lsp/) says which findings appear when, and how to set up other editors.

## Build it

```sh
npm ci
npm run package
npm test
```

`npm run package` writes `rasp-<version>.vsix`. `npm test` runs the extension in a downloaded VS Code against `RASP`, or `target/debug/rasp` when it is not set.
