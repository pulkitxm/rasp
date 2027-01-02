import type { CommandGuide } from "../commands";

const guide: CommandGuide = {
  group: "Editors",
  lead: "`rasp lsp` brings rasp into your editor. It shows the findings of rasp while you type, formats with `rasp fmt` and offers every fix. It is a language server, a program that an editor starts and talks to, so it works in any editor that speaks the Language Server Protocol. It uses the same settings as the command line, so your editor and CI agree.",
  sections: [
    {
      title: "What you get",
      blocks: [
        {
          table: {
            head: ["In the editor", "What it does"],
            rows: [
              [
                "Findings",
                "Those of `rasp check`, `rasp lint` and `rasp spell` for the open file, on the text in the editor, saved or not.",
              ],
              [
                "Format a file or a selection",
                "`rasp fmt`. Code that does not parse stays as it is, and the editor shows the reason.",
              ],
              [
                "Quick fix",
                "One finding of `rasp check`, of the Python and JavaScript linters, of the spell checker or of ShellCheck, when it has a fix. A fix that may change what the code does says so in its title.",
              ],
              [
                "Fix all, `source.fixAll.rasp`",
                "The same edits as `rasp check --fix` and `rasp lint --fix` for the linters that are built in, and the safe fixes of ShellCheck and other separate programs.",
              ],
              [
                "Fix spelling, `source.fixSpelling.rasp`",
                "Corrects the misspelled words. It never runs as part of fix all.",
              ],
            ],
          },
        },
        "A script without an extension, such as `hooks/pre-commit`, gets the same when its first line names its language. When you save `rasp.toml` or another config file, rasp checks every open file again.",
        "Linting can run code of the project, such as a `build.rs` when clippy builds a crate, or a file that `.rubocop.yml` names under `require`. So start the server only in projects you trust.",
      ],
    },
    {
      title: "VS Code",
      blocks: [
        "Install [rasp for every language](https://marketplace.visualstudio.com/items?itemName=pulkitxm.rasp-lsp) from the Marketplace. Cursor, Windsurf, VSCodium and other editors built on VS Code get it from [Open VSX](https://open-vsx.org/extension/pulkitxm/rasp-lsp). It starts `rasp lsp` for every file:",
        {
          code: "code --install-extension pulkitxm.rasp-lsp",
        },
        "To format and fix on save:",
        {
          title: ".vscode/settings.json",
          code: '{\n  "editor.defaultFormatter": "pulkitxm.rasp-lsp",\n  "editor.formatOnSave": true,\n  "editor.codeActionsOnSave": {\n    "source.fixAll.rasp": "explicit"\n  }\n}',
        },
        "The extension runs the `rasp` on your `PATH`. Set `rasp.path` to use another one. It stays off in a folder until you trust it, because rasp runs the linters and the config of the project.",
        "On Windows an install with npm puts a `rasp.cmd` on your `PATH`, which VS Code cannot start. Set `rasp.path` to the program that this prints:",
        {
          code: `node -p "require(require('path').join(require('child_process').execSync('npm root -g',{encoding:'utf8'}).trim(),'@pulkitxm/rasp/platform.js')).binaryPath()"`,
        },
      ],
    },
    {
      title: "Neovim",
      blocks: [
        "Neovim 0.11 or newer needs no plugin. Leave out `filetypes`, and the server runs for every file:",
        {
          title: "init.lua",
          code: 'vim.lsp.config("rasp", {\n  cmd = { "rasp", "lsp" },\n  root_markers = { "rasp.toml", ".git" },\n})\nvim.lsp.enable("rasp")',
        },
        "To format on save:",
        {
          title: "init.lua",
          code: 'vim.api.nvim_create_autocmd("BufWritePre", {\n  callback = function(event)\n    vim.lsp.buf.format({ bufnr = event.buf, name = "rasp" })\n  end,\n})',
        },
      ],
    },
    {
      title: "Helix",
      blocks: [
        "Declare the server once and add it to each language you want. Helix replaces the server list of a language, so keep the servers you already use:",
        {
          title: "~/.config/helix/languages.toml",
          code: '[language-server.rasp]\ncommand = "rasp"\nargs = ["lsp"]\n\n[[language]]\nname = "python"\nlanguage-servers = [\n  { name = "pyright", except-features = ["format"] },\n  "rasp",\n]\nauto-format = true\n\n[[language]]\nname = "typescript"\nlanguage-servers = [\n  { name = "typescript-language-server", except-features = ["format"] },\n  "rasp",\n]\nauto-format = true',
        },
      ],
    },
    {
      title: "Zed",
      blocks: [
        "The extension in [editors/zed](https://github.com/pulkitxm/rasp/tree/main/editors/zed) starts `rasp lsp`. It is not in Zed's list of extensions yet, so install it from a checkout: open Extensions in Zed, choose Install Dev Extension and pick the folder `editors/zed`. Zed builds it with the Rust toolchain of [rustup](https://rustup.rs). It runs the `rasp` on your `PATH`, or downloads the latest one from npm if there is none.",
        "To format with rasp on save:",
        {
          title: "~/.config/zed/settings.json",
          code: '{\n  "formatter": { "language_server": { "name": "rasp" } },\n  "format_on_save": "on"\n}',
        },
        "[Coding agents](/docs/agents/) shows how to give Zed's agent rasp as an MCP server.",
      ],
    },
    {
      title: "Other editors",
      blocks: [
        "Register the command `rasp` with the argument `lsp` as a stdio language server for the file types you want.",
      ],
    },
    {
      title: "How it works",
      blocks: [
        "The server keeps the text of each open file. After a change it runs the checks in short-lived child processes on the text in memory and publishes the findings once all of them are done. A new change stops the runs it makes stale, so typing never waits for rasp.",
        "Some linters read files from disk: separate programs such as ShellCheck, clippy and go vet, and the built-in linters for Dockerfiles, GitHub Actions, Swift, Ruby, Terraform and Protocol Buffers. They run when you open a file and after each save. Their findings move along with your edits and stay until the next save.",
        "The server never changes your files. Fixes and formatting are sent to the editor as edits, and an edit made for an older text is refused. Clippy would write a `Cargo.lock` into a project that has none, so the server asks you to run `cargo generate-lockfile` there first, unless git ignores that file.",
      ],
    },
    {
      title: "How fast it is",
      blocks: [
        "From a change in the editor to the new findings took 30 to 47 ms in the median, and at most 74 ms for 95 of 100 changes. The first findings of a server that had started a moment before took 37 to 59 ms.",
        "That was measured twice on Linux with 4 cores, on the longest file under 2,000 lines of 20 public projects, among them Django, Express, Gin, Tokio and Bootstrap. Linters that are separate programs are not part of these times. To measure your own projects, run `python3 scripts/lsp.py latency PROJECTS --rasp $(which rasp)` in a checkout of rasp.",
      ],
    },
    {
      title: "Options",
      blocks: [
        "`rasp lsp` takes no options. `--stdio` is accepted because some editors always pass it.",
      ],
    },
    {
      title: "Limits and troubleshooting",
      blocks: [
        {
          list: [
            "A file that could not be checked gets a `rasp/unchecked` error on its first line with the reason, for example a broken `rasp.toml`. A tool that is not installed, such as Go for go vet, is reported the same way as information.",
            "A file that a run on the whole project skips gets no findings and is never formatted, and the server says so in its log. That covers folders such as `node_modules`, `.raspignore` and `exclude` under `[files]`. So format on save does not touch generated, installed or ignored code.",
            "A source file that only `.gitignore` lists, that only the settings of the spell checker leave out or that lies in a hidden folder is checked when you open it, but not formatted when `.gitignore` lists it.",
            "A new file gets findings once it exists on disk. Until then the server says so on its first line. Formatting works before that.",
            "The checks run in the folder that you open. A file outside every open folder is checked from its own folder. A link is formatted as the file it points to, and not at all when that file lies outside the open folder.",
            "A finding that depends on another file, such as an import that no longer exists, is looked at again on the next edit of the file that shows it.",
            "Lines around a selection are formatted with it only when the selection alone would give another result than the whole file, such as one item of a list.",
            "SQL findings, and Python findings in notebooks, have no quick fix. Fix all repairs them. In a notebook, the findings of the Python linter are shown on the first line.",
            "Editors that watch files for language servers, such as VS Code, also pick up configs that change outside the editor. In others the next edit does.",
            "VS Code keeps the byte order mark of a file when rasp formats. On the command line, `rasp fmt` removes it from Python and Go files.",
            "`fix = true` in the config of ruff makes `rasp lint` fix a file as it checks it. The server shows those findings instead and fixes nothing until you ask.",
            "On macOS, a clippy or go vet run that is under way when the server is killed goes on until it is done.",
          ],
        },
      ],
    },
  ],
  related: [
    { href: "/docs/commands/check/", label: "rasp check" },
    { href: "/docs/commands/lint/", label: "rasp lint" },
    { href: "/docs/commands/fmt/", label: "rasp fmt" },
    { href: "/docs/agents/", label: "Coding agents" },
  ],
};

export default guide;
