import type { CommandGuide } from "../commands";

const guide: CommandGuide = {
  group: "Editors",
  lead: "`rasp lsp` runs a language server over stdio, so any editor that speaks the Language Server Protocol shows rasp's findings while you type, formats with `rasp fmt` and offers every fix. It uses the same engines and the same config as the command line, so the editor and CI agree.",
  sections: [
    {
      title: "What you get",
      blocks: [
        {
          list: [
            "Findings from `rasp check`, `rasp lint` and `rasp spell` for the open file, on the text in the editor, saved or not.",
            "Formatting of a file or a selection with `rasp fmt`. Lines around a selection are formatted with it only when the selection alone would give another result than the whole file, such as one item of a list. Code that does not parse is left as it is, and the editor shows the reason that `rasp fmt` gives.",
            "The same for a script without an extension, such as `hooks/pre-commit`, whose first line names its language.",
            "A quick fix for findings of the rules in `rasp check`, of the Python and JavaScript linters, of the spell checker and of shellcheck when they have one. Fixes that may change behavior say so in their title. SQL findings, and Python findings in notebooks, are fixed by fix all.",
            "Fix all, as the code action `source.fixAll.rasp`. It makes the same edits as `rasp lint --fix` and `rasp check --fix` for the engines that are built in, and applies the safe fixes that shellcheck and other separate programs offered. `source.fixSpelling.rasp` corrects the misspelled words and never runs as part of fix all.",
            "New findings for every open file when `rasp.toml`, `ruff.toml`, `.oxlintrc.json`, another tool config or any other TOML, JSON or YAML file that a config may extend is saved in the editor. Editors that watch files for language servers, such as VS Code, also pick up changes made elsewhere to the configs that the tools look for by name. In others, and for a file that a config extends, the next edit does. Linters that are separate programs read an extended file again when you save the file they check.",
          ],
        },
        "Linting can run code of the project, as ESLint, RuboCop and Cargo do on their own: a file that `.rubocop.yml` names under `require`, or a `build.rs` when clippy builds the crate. So start the server only in projects you trust.",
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
        "Its settings, and its commands in the Command Palette:",
        {
          table: {
            head: ["Name", "What it does"],
            rows: [
              [
                "`rasp.path`",
                "The program to run: a name on your `PATH` or an absolute path. The default is `rasp`. rasp starts again when you change it.",
              ],
              [
                "`rasp.trace.server`",
                "Writes the messages between VS Code and rasp to the log: `messages` names each one, and `verbose` adds what is in it. The default is `off`.",
              ],
              [
                "`rasp: Restart the Language Server`",
                "Starts rasp again, for example after an update, or when it ended five times within three minutes and VS Code gave up on it.",
              ],
              [
                "`rasp: Show the Log`",
                "Opens the log of the extension, with what rasp says about files it skips.",
              ],
            ],
          },
        },
        "The extension stays off in a folder until you trust it, because rasp runs the linters and the config of the project.",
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
        "The server keeps the text of each open file. After a change it runs the checks in short-lived child processes on the text in memory and publishes once all of them are done. A new change stops the runs it makes stale, so typing never waits for rasp.",
        "Linters that are separate programs, such as shellcheck, clippy and go vet, read files from disk, and so do the built-in linters for Dockerfiles, GitHub Actions, Swift, Ruby, Terraform and Protocol Buffers. They run when the text in the editor is the text on disk, that is on open and after each save. Line endings and a missing last newline do not count as a difference. Their findings move along with your edits and stay until the next save.",
        "The server never changes your files. Fixes and formatting are sent to the editor as edits, and an edit made for an older text is refused. The tools it starts keep their own caches. Clippy would write a `Cargo.lock` into a project that has none, so the server asks you to run `cargo generate-lockfile` there first, unless git ignores that file.",
      ],
    },
    {
      title: "How fast it is",
      blocks: [
        "From a change in the editor to the new findings took 30 to 47 ms in the median, and at most 74 ms for 95 of 100 changes. That was measured twice on Linux with 4 cores, on the longest file under 2,000 lines of 20 public projects, among them Django, RxJS, Express, Gin, Tokio, Sinatra, Gson, OkHttp, Bootstrap, Alamofire, Monolog and zstd. The first findings of a server that was just started took 37 to 59 ms. Linters that are separate programs are not part of these times. To measure your own projects, run `python3 scripts/lsp.py latency PROJECTS --rasp $(which rasp)` in a checkout of rasp.",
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
            "A file that could not be checked gets a `rasp/unchecked` error on its first line with the reason, for example a broken `rasp.toml`. A tool that is not installed, such as Go for go vet, is reported the same way as information instead of an error.",
            "A file that `rasp check`, `rasp lint` or `rasp spell` skips when it runs on the whole project gets no findings of that command, and the server says so in its log. That covers folders such as `node_modules`, `.raspignore`, `[files] exclude`, `[spell] exclude`, `.eslintignore` for scripts, and what ruff excludes. A source file that only `.gitignore` lists, that only a `typos.toml` leaves out or that lies in a hidden folder is checked when you open it, as when you name it on the command line.",
            "A file that `rasp fmt` leaves alone when it runs on the whole project is never formatted, so format on save does not touch generated, installed or ignored code. That includes files that only `.gitignore` lists. A link is formatted as the file it points to, and not at all when that file lies outside the open folder.",
            "An editor that keeps the byte order mark of a file to itself, such as VS Code, also keeps it when rasp formats. `rasp fmt` removes it from Python and Go files.",
            "A new file gets findings once it exists on disk. Until then the server says so on its first line. Formatting works before that.",
            "The folder you open is the folder the checks run in. A file outside every open folder is checked from its own folder.",
            "A finding that depends on another file, such as an import that no longer exists, is looked at again on the next edit of the file that shows it.",
            "`fix = true` in the config of ruff makes `rasp lint` fix a file as it checks it. The server shows those findings instead and fixes nothing until you ask.",
            "When the server ends unexpectedly, VS Code starts it again. In Neovim `:edit` does that for the open file, and in Helix `:lsp-restart rasp`.",
            "On macOS, a clippy or go vet run that is under way when the server is killed goes on until it is done.",
            "In a notebook, the findings of the Python linter are shown on the first line.",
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
