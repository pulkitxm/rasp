# rasp for Zed

Shows what [rasp](https://rasp.pulkit.page) finds in the open file as you type, formats with `rasp fmt` and offers every fix. The editor and CI use the same program and the same config, so they agree.

The extension starts the `rasp` on your `PATH`, or downloads the latest one from npm if there is none. To use another one:

```json
{
  "lsp": {
    "rasp": {
      "binary": { "path": "/path/to/rasp", "arguments": ["lsp"] }
    }
  }
}
```

To format with rasp on save:

```json
{
  "formatter": { "language_server": { "name": "rasp" } },
  "format_on_save": "on"
}
```

rasp runs the linters and the config of a project, so open only projects you trust.
