## What's Changed

rasp 0.1.7 tells you when it could not check a file, and it changes fewer files that must stay as they are. New are a local CI, a watch mode and a language server. Many languages no longer need another program.

### Before you update

**A CI job that passed with 0.1.6 can fail now.** Exit code 1 means that something was found, 2 that something was not checked. The output names the file and the reason. [More about CI](https://rasp.pulkit.page/docs/ci/#changes-after-016)

| What rasp meets                                                                | 0.1.6             | 0.1.7         | What to do                                                                                   |
| ------------------------------------------------------------------------------ | ----------------- | ------------- | -------------------------------------------------------------------------------------------- |
| `fmt --check`: MDX, or Dart, Kotlin, Ruby, Rust or Swift without its formatter | skipped, 0        | checked, 1    | run `rasp fmt` once                                                                          |
| `fmt`, `check --fix`: a database migration                                     | changed, 0        | left alone, 1 | `include = ["migrations"]` under [`[fix]`](https://rasp.pulkit.page/docs/configuration/#fix) |
| `fmt`, `check --fix`: a file that `SHA256SUMS` lists                           | changed, 0        | left alone, 1 | change it by hand                                                                            |
| `spell --fix`: a misspelled name in code                                       | renamed, 0        | reported, 1   | rename it yourself                                                                           |
| `check`, `lint`, `fmt --check`, `spell`: a folder that may not be read         | 0                 | 2             | add it to `.gitignore`                                                                       |
| `lint`: Go, cargo or the Dart SDK is missing                                   | 0                 | 2             | install it, or `govet`, `clippy` or `dart = "off"` under `[rules]`                           |
| `lint`: a tflint plugin, and no tflint                                         | downloaded tflint | 2             | install tflint, or `skip_plugins = true` under `[lint.terraform]`                            |
| `fmt --check`: SQL that does not parse, or JavaScript that is not UTF-8        | 0                 | 2             | repair it or exclude it                                                                      |
| `fmt`: a named file that has no formatter                                      | 0                 | 2             | `--ignore-unknown`                                                                           |
| `fmt`: a Prettier config that runs code                                        | ran it, 0         | 2             | write a plain object, or use `rasp run`                                                      |
| `check`: a conflict marker in a file that is not UTF-8                         | 0                 | 1             | resolve it                                                                                   |
| `deadcode`: a Python file that does not parse                                  | 0                 | 2             | repair it                                                                                    |

Also different:

- The GitHub Action fails when a file was not checked. `strict: false` [turns that off](https://rasp.pulkit.page/docs/ci/#the-rasp-action).
- `ci`, `watch`, `lsp`, `daemon` and `licenses` are commands now. For a folder of that name write `rasp check ci`.
- Folders named `thirdparty` or `3rdparty` are left out, as `third_party` was. `vendored = true` under `[files]` brings them back.
- A `build` folder that git tracks is checked. A folder name in `exclude` leaves out everything in it.
- A `rasp.toml` in a package counts from the root too. A broken one ends the run with 2.
- Most settings and options that name nothing, such as `files = []` or `deadcode --include bogus`, end the run with 2.
- The JSON of `rasp fmt --check` is an object with `diagnostics` and `skipped`, not a list.
- A RuboCop config that loads code of your project ends `rasp fmt` with 2. `allow_unfollowed_settings = true` under [`[ruby]`](https://rasp.pulkit.page/docs/configuration/#ruby) accepts it.
- `RASP_OFFLINE=0` means off. In 0.1.6 every value meant on.
- Variables that name a program rasp no longer starts, such as `RASP_CLANG_FORMAT` or `RASP_HADOLINT`, have no effect.
- 0.1.6 refuses the new settings. Take them out if you go back.

### New

- **[Local CI](https://rasp.pulkit.page/docs/local-ci/).** `rasp ci import` reads your checks from GitHub Actions, GitLab CI, make, just, Task or `package.json`, and `rasp ci` runs them. `rasp hooks install --local-ci` runs them before every push.
- **[Watch](https://rasp.pulkit.page/docs/commands/watch/).** `rasp watch` checks after every save. `--fix` and `--fmt` repair and format.
- **[Editors](https://rasp.pulkit.page/docs/commands/lsp/).** `rasp lsp` is a language server with findings, formatting and fixes.
- **[Fewer programs to install](https://rasp.pulkit.page/docs/languages/).** rasp itself formats C, C++, Dart, Java, Kotlin, Protocol Buffers, Ruby, Rust, Swift and Terraform, and lints Java, Kotlin, Protocol Buffers, Ruby, Swift and Terraform. For workflows and Dockerfiles it needs only ShellCheck.
- **[SQL](https://rasp.pulkit.page/docs/languages/#sql).** rasp picks the dialect that can read the file. `dialect` under `[sql]` sets it.
- **[Strict runs](https://rasp.pulkit.page/docs/commands/check/#strict-runs).** `--strict` ends with 2 when a file was not checked.
- **[A background process](https://rasp.pulkit.page/docs/commands/daemon/)** keeps the last answer of `rasp check` for large projects. `RASP_NO_DAEMON=1` turns it off.
- `rasp audit web --fix`, `rasp schema validate --staged`, `rasp licenses`, and `off` under `[fmt]` for formatters you do not want.

### Faster

200 small files of each language on Linux with 4 cores, without cached results:

| Files  | `rasp fmt --check`, 0.1.6 | 0.1.7  | `rasp lint`, 0.1.6 | 0.1.7  |
| ------ | ------------------------- | ------ | ------------------ | ------ |
| Kotlin | 4.7 s                     | 0.05 s | 4.4 s              | 0.04 s |
| Java   | 0.81 s                    | 0.03 s | 2.5 s              | 0.09 s |
| Shell  | 0.16 s                    | 0.04 s | 4.3 s              | 1.4 s  |

`rasp check`, `spell`, `deadcode` and `loc` take about as long as before.

### Faults that are gone

- `rasp fmt` and `check --fix` followed a link out of the project and changed the file there.
- `rasp check --changed` ran a program that the `.git/config` of a project names.
- `check --fix` removed blanks [inside strings, YAML blocks and here-documents](https://rasp.pulkit.page/docs/commands/check/#what-a-fix-leaves-alone), which changed the value.
- `rasp fmt` [broke code](https://rasp.pulkit.page/docs/commands/fmt/#changelog): Python that no longer parsed, the PHP constant `SELF` as `self`, Perl in a `.sh` file without its semicolons.
- `rasp lint --fix` broke code: a PHP `if` without its body, a here-document between backticks.
- [`rasp deadcode --fix`](https://rasp.pulkit.page/docs/commands/deadcode/) removed the export of a used name next to an unused one, and with `-W` it deleted files of other packages.
- A [cached task](https://rasp.pulkit.page/docs/pipelines/#caching) with a folder in `inputs` did not see that a file in it changed.
- `rasp fmt` moved Markdown: data between Liquid tags, MkDocs tabs in lists, attribute lines such as `{.wide}`.
- A JavaScript file with 30,000 nested parentheses crashed `rasp lint`.
- `rasp-ignore custom/my_rule` silenced every rule on the line, and `--rule custom/my_rule` checked nothing. [Your own rules](https://rasp.pulkit.page/docs/configuration/#custom)
- Minified JavaScript was written out over hundreds of lines, hard links and Git LFS pointers failed, and the installer replaced a working rasp with one that does not run.

**Full Changelog**: https://github.com/pulkitxm/rasp/compare/v0.1.6...v0.1.7
