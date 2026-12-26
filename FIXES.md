# rasp in real editors, and with real MCP clients (EDI)

Branch `real-editors`, made from `train-ci-parts` at c1f7ce4673daa4e6a937c5eea334bd3651c401fd with `agents-truthful` (773a93ce3) merged into it.

## The merge

The brief expected one conflict, in `tests/watch/unix.rs`. That file merged by itself. There were five others:

- `site/src/data/guides/fmt.ts` and `watch.ts`: the form of the base was kept.
- `site/src/data/guides/lint.ts`, `mcp.ts` and `src/agents/commands.rs`: the form of `agents-truthful` was kept.

## Faults and fixes

Each fix is one commit with a test that fails without it.

1. **Helix: a file was damaged on save.** Helix counts a lone `\r` as the end of a line when it reports a change. After a file with Windows line endings was formatted on save, the server and the editor held different texts, and the next save wrote broken text: `export { a };` was followed by `ort { a };`. rasp now asks Helix (by the name it gives) to send the whole text on each change. Other editors still send only the change. The price is that Helix sends the whole file on every key press, also a large one.
2. **Neovim: one empty line more on each save** of a file without a final newline. It happened with format, fix all and quick fixes. For Neovim, an edit that brings its own final newline now ends on the line after the last, which Neovim handles correctly.
3. **All editors: a warning popped up for every opened file without a linter** (CSS, JSON, YAML, TOML, text). It now goes to the log.
4. **Neovim: a buffer without a name was not formatted**, and showed two errors about a file that does not exist. Neovim calls it `file://`.
5. **MCP: the tasks of a running `ci` call went on after the client had gone.** When a client closed, the server was ended and its tasks stayed. When a client was killed, the server stayed too, until the last task was done. Both now end within a fraction of a second. A request that is piped in is still answered after the end of the input.
6. **`rasp init --agents codex` changed Windows line endings** of the whole `.codex/config.toml`, unlike the other files it edits.
7. **MCP: `i18n_check` listed every missing key.** With 20,000 keys one answer had 4.9 MB. It now lists as many as the other tools do, and `omitted` says how many it left out.

## What was tried

| Program | Version | How |
| --- | --- | --- |
| Neovim | 0.13.0 | headless, built-in client |
| Helix | 25.07.1 | in a pseudo terminal |
| Emacs with eglot | 31.1 | batch |
| VS Code with `editors/vscode` | 1.151.1 | under a virtual display |
| MCP for Python | 2.4.1 | official client |
| MCP for TypeScript | sdk 1.32.3, client 2.6.0 | official clients, protocol 2025-11-25 and 2026-07-28 |
| MCP inspector | 2.21.0 | command line mode |
| Claude Code | 2.1.358 | reads the settings, hooks and MCP entry |
| Codex | 0.180.0 | same |
| Gemini CLI | 0.74.1 | same |
| Qwen Code | 0.32.0 | same |
| Copilot CLI | 1.0.129 | same |
| Cline CLI | 3.0.77 | hooks |
| opencode | 1.19.6 | MCP entry |
| actionlint, check-jsonschema, agentskills | from PyPI on 2026-12-26 | workflow, schemas from schemastore and opencode, skills |

**Editors.** Open, change, undo, format, format on save, format a part, fix all, rename and save as, close, broken text while typing, a file of 5 MB, a changed `rasp.toml`, a buffer without a name, CRLF, wide characters, fast typing, and a server that was killed and started again. Several folders were tried in VS Code and Emacs. In Neovim a script also made random edits and compared the text with `rasp fmt` each round.

**MCP.** Every tool, prompt and resource, wrong names and arguments, calls at once, a cancelled call, large answers, a client that closes and one that is killed. Every answer was checked against the schema the server gives out.

**Agents.** Each agent ran against a small local stand-in for its model, so no account was needed. The stand-in wrote a broken JSON file. In Claude Code, Codex, Gemini, Qwen Code, Copilot and Cline the hooks ran at the start, after the edit and at the end, and the finding reached the model.

## Seen and left as it is

- VS Code, Neovim and Emacs keep the line endings and the byte order mark of a file themselves. A file with CRLF stays so on save, while `rasp fmt` writes LF.
- Neovim on Linux and Helix do not tell the server about a config that changed outside the editor. The next edit picks it up. The docs say so.
- Neovim, a file with both kinds of line endings: after an edit at the end of a CRLF line the two texts can differ. rasp notices and refuses to format, so the text is safe.
- Neovim, a file without a final newline whose last line was emptied: Neovim itself writes one more newline.
- VS Code cancels its own format on save when a file is saved while the extensions for its language still load.
- The hooks for agents run the rules of `rasp check`, not the linters. An undefined name in Python is therefore not reported to the agent. The docs say so.
- Qwen Code loads project hooks only after they were approved once in its own window. The same hooks were tested from the user settings.
- `rasp ci` that is ended by a signal to its process alone, outside of MCP, leaves its tasks running. That is the area of the pipelines, so it was not changed.
- `null` is accepted for an optional MCP argument though the schema does not list it. That is deliberate.

## What could not be tried

- Cursor, Windsurf and Zed: there is no program that reads their files without a window or an account. Their files were only compared with their form in the docs of rasp.
- macOS and Windows. On Windows a killed MCP client is noticed only through the end of its input, so a running call goes on until it is done.
- The JSON schema for `.mcp.json` of VS Code gave a 404.

## Checks

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: pass. Every commit builds alone.
- `scripts/clippy-elsewhere.py`, the check of CI for Windows and macOS: passes. A plain `cargo check` for Windows needs a Windows C compiler, which the container does not have.
- `cargo test`, the whole workspace in four parts. The new and changed tests, the unit tests, and the tests of every other crate pass. These failed at first:
  - Tests that compare with knip, vulture, prettier, ruff and oxlint, because the tools were missing. They pass with the versions of CI, apart from the two tests of the help text of oxlint, where the npm package prints its usage line without a program name.
  - `clang_tidy_headers` (1), `clang_tidy_commands` (3) and `grep_parity` (4) fail in the same way with the binary from before these changes. The container has other versions of these tools.
  - `file_changed_while_running` and `lint_shellcheck_batches` failed because of how the run was started here. They pass when run again.
- Every new test ran 30 times, ten copies at once on four cores: no failure.
- `honest_files` and 23 other test files, most of which take a permission away, ran as a user that is not root. All pass, apart from one test in `rust_unchecked` that starts the toolchain in the home of root. It passes as root.
- `scripts/bench.py count`: no command needs more instructions than before by more than 0.2%.
- `npm test` in `editors/vscode`: passes.

FIX READY 091db69b94d097e28ddf1ee841e689e0c22e213a
