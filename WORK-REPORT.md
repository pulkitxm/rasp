# Sweep over projects that rasp has never seen (WD2)

Branch `new-projects-sweep`, based on `one-settings-file-and-more-rules` at `5a9b02bf`.

## What was done

- 408 public repositories that are not in `eval/repos.toml`, 215 of them with fewer than 500 stars: all languages that rasp handles, monorepos, projects without a package file, generated code, Chinese, Korean, Hebrew, Arabic and Ukrainian text, Windows and old Mac line ends.
- 27,744 commands with rasp built from the base. Each ran as a user that is not root, with a clean environment, its own home folder and no network: `init`, `init --agents`, `init --ci github`, `init --local-ci`, `check`, `check --fix`, `fmt --check`, `fmt` twice, `lint`, `lint --fix` twice, `deadcode`, `deadcode --fix` twice, `spell`, `spell --fix`, `i18n check`, `schema`, `audit`, `config migrate`, `plan`, `run`, `ci`, `ci import`, `doctor`, `hooks migrate`, `hooks install`, `hooks run`, `hooks uninstall`.
- After each command that writes, the changed files were read again with an independent parser, and the command ran a second time.
- 5 Rust projects and 4 Go projects had their dependencies fetched first, so that clippy and go vet really ran. They were compared in full with `cargo clippy`, `cargo fmt`, `go vet` and `gofmt`. In the other Rust and Go projects those two tools could not check the code, and rasp said so.

## Result

No command crashed, no command that only reads changed a file, and no fix broke a file that parsed before.

74 commands in 12 projects did not finish within the time that the sweep allowed (90 seconds, 30 for `ci`, four projects at a time). Seven of these projects are large C and C++ projects, one has shell scripts that source a large library and two have large SQL files; see the open points. In the other two, only `ci` needed more than 30 seconds.

| Fault | Projects | State |
| ----- | -------- | ----- |
| A second `rasp init --ci github` ends with exit code 2 and asks for `--force`, although the file is the one rasp wrote | 408 | repaired |
| `rasp init --local-ci` says that nothing of the CI can run here, but not what the new hook runs then | 42 | repaired (exit code 1 stays, a test of the project asks for it) |
| `fmt` names a file that it cannot format twice, once with its absolute path | 19 | repaired |
| `init --ci github` writes a workflow that the next `fmt --check` names | 18 | repaired |
| `fmt` warns about large videos, archives and data files that it never formats | 14 | repaired |
| An empty link is reported in the words of the URL parser | 13 | repaired |
| A link to a page that the site builds from Markdown is a "missing file" (`guide` 8, `guide.html` 5) | 13 | repaired |
| `config migrate` counts an `.eslintrc.js` that it leaves in place as migrated | 12 | repaired |
| A link to another site (`//host`, 6) or to a page of the Git host (`../../releases`, 6) is a "missing file" | 12 | repaired |
| `i18n check` calls Android and Swift strings undefined that are defined outside the catalogs | 11 | repaired |
| `hooks run --all-files` skips a command with `{staged_files}` and gives "no matching files" as the reason | 10 | repaired (message, the meaning stays) |
| `deadcode` names a byte range, not a line, for a Python file that does not parse | 9 | repaired |
| Broken JSON is refused in the words of JavaScript | 7 | repaired |
| `init` suggests the `public` folder of a bundler as the built site | 6 | repaired |
| `fmt` does not say which line of an MDX file keeps it from being formatted | 4 | repaired |
| `json-syntax` reports comments in `nx.json`, `launchSettings.json` and `.zed`, and a JSON page with front matter | 4 | repaired |
| A mail address after Chinese text, without a space, is a "missing file" | 3 | repaired |
| A link that a template fills in is a "missing file" | 3 | repaired |
| A PHP file that does not parse is named without its place | 3 | repaired |
| `i18n check` treats the notes for translators in a browser extension as translations | 2 | repaired |
| `deadcode` does not know the import name of a package that is not installed | 2 | repaired |
| `init --agents` writes skills that the format settings of the project refuse, so `rasp ci` and the commit hook fail right after it | 2 | repaired |
| `init --agents` stops with an error when two agents share one skill folder | 1 | repaired |
| The reason is missing when Biome cannot parse a file | 1 | repaired |
| `final-newline` reports a file with the line ends of an old Mac | 1 | repaired |
| `spell` warns about a large spreadsheet, which it never reads | 1 | repaired |
| The line that `init --ci github` adds to a `.gitignore` with Windows line ends has a Unix one | 1 | repaired |
| A second `deadcode --fix` removes more, because the first one left something else without a use | 1 | documented, see open points |

## How each repair is proven

Each repair is one commit with a small made-up test; the commit message says what was wrong and how many projects it touches.

After the repairs, the 149 projects that a fault touched (without four whose C, SQL or shell files take minutes) ran through all commands again with the repaired binary. The skills in the format of the project, the faster PHP check and the last form of the `failed` lines came after that run and are proven by their own tests:

- Every exit code that changed went from a failure to success; none went the other way.
- The files that `init`, `init --agents`, `check --fix`, `fmt`, `lint --fix`, `spell --fix` and `deadcode --fix` changed are byte for byte the same as before.
- This run also found a mistake of the sweep itself: an earlier state of the spreadsheet repair took the `max-file-size` warning about a file of 73 MB away. It was corrected, and the test now asks for that warning.

## Checks

All in this Linux container. The first two lines and the 463 test files ran on the last commit before this report. The others ran before the last correction of the `failed` lines, which only changes how a file is printed that could not be formatted.

| Check | Result |
| ----- | ------ |
| `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` | clean |
| `cargo check --all-targets --target x86_64-pc-windows-msvc` | clean (Microsoft's C compiler was replaced by an empty stand-in, because nothing is linked) |
| The 813 test programs of `rasp-cli`, in the test profile of CI | 9,294 tests passed in the first run. 19 programs failed there: 16 for lack of the tools that CI pins, 3 because of a change of this branch (below). All pass now |
| The 463 test files about `fmt`, comparisons with other tools and refused files, again after the last change | 3,772 passed, 0 failed |
| The other crates of the workspace and the doc tests, without `rasp-oxc-*` and `rasp-oxlint`, which CI leaves out too and this branch does not touch | 2,995 passed |
| The 127 test files that take a permission away, as a user that is not root | all pass |
| Instructions against the base (`scripts/bench.py count --limit 3`) | at most +0.1%, size of the program +0.0% |
| `hard_inputs` with a release build (time in proportion to the size) | 5 passed, 0 failed |
| Each of the 23 commits on its own | compiles, with the tests that it touches |
| PHP formatted by the base and by this branch, 31 projects with 7,424 files | not one byte differs, same exit codes |

The full run found a mistake of this branch: the repair "fmt names a file twice" had changed `failed broken.go:2:6: ...` of gofmt, google-java-format and the shell formatter, which tests ask for. A first correction then changed the form `failed a.rs  3:1: ...` of all others, which `rustfmt_parity` noticed. Now both forms are as they were, and only the repeated path is gone.

`go.dev` cannot be reached from here, so the Go of the container (1.27.5, the version that CI pins) was used. The `dnf` of the container does not start with its default Python and was started with Python 3.12. macOS and Windows were not run.

## Compared with other tools

| What | Result |
| ---- | ------ |
| 5 Rust projects against `cargo clippy` and `cargo fmt --check` | the same findings and the same files; a second `lint --fix` changes nothing |
| 4 Go projects against `go vet` and `gofmt -l` | the same |
| `deadcode` against knip 6.59.0 on 5 projects | the same findings |
| `lint` on 20 shell scripts that source a library of 6,400 lines (bevry/dorothy) | 56 s, ShellCheck with followed sources 65 s |
| `lint` on 30 C++ files without `compile_commands.json` (Corvusoft/restbed) | 7.4 s, clang-tidy with the right include folder 5.6 s |
| `fmt` on a SQL file of 600 KB (lerocha/chinook-database) | 5.0 s, sqruff 0.46.0 refuses the file |
| `fmt --check` on the PHP files of 3 projects, without a cache (Shopify/shopify-api-php, elastic/elasticsearch-php, yiisoft/yii) | 3.8, 0.21 and 2.1 s; before this branch 4.5, 0.24 and 2.5 s; mago 1.66.3 alone 0.82, 0.04 and 0.35 s |

## Open

- **PHP formatting is still about five times slower than mago alone** when nothing is cached and every file changes. rasp compares the meaning of both versions of each file, which mago does not do; that is half of the formatting process where mago rewrites code such as `array(...)`. In the other process, 44% goes into counting the `+N -M` of each file. A project that is formatted already comes from the cache.
- **C and C++ without `compile_commands.json`, first run:** rasp starts clang-tidy twice for a file whose headers it has to find in the project. The first start costs about 30% on top of a clang-tidy that has the right folders. Guessing the headers before the first start would save it, but changes what `__has_include` sees, so it was not done here. A second run comes from the cache (20 ms).
- **Projects that take minutes:** bevry/dorothy (656 scripts that source one large library), lerocha/chinook-database and dbkangaroo/kangaroo (SQL files of 0.6 to 16 MB), vinniefalco/DSPFilters (merged C++ files of 1 to 4 MB). The time is in the tool and grows with the size of the file. A newcomer sees no hint which file takes so long when the output is not a terminal.
- **`deadcode --fix` needs another run** when a removed export was the only user of another one (naufaldi/viralkan-app: 4 more exports). It is documented now. Repeating until nothing is left would remove more than the report showed, so it needs a decision.
- **Swift:** `fmt` refuses 4 projects because swift-format would print a `/**` comment twice. The refusal is right; the fault is in the other tool.
- **`json-syntax`** reports the comments in the `pages.json` and `manifest.json` of a uni-app project (1 project). The names are too common to allow comments everywhere.
- **`.json` files that are templates** with placeholders are reported as broken JSON.
- **C files with `__LINE__`** are not formatted, because another line number changes what the program does (4 projects). That is on purpose.
- **Rust and Go need their dependencies:** without `cargo fetch` or `go mod download`, rasp names the files that it could not check. That is documented.

## Decisions

- `{staged_files}` keeps its meaning with `--all-files`, as the documentation says. With all files, a migrated `git add {staged_files}` would stage edits that nobody asked for. Only the message changed.
- `rasp init --local-ci` keeps exit code 1 when nothing of the CI can run, because a test of the project asks for it.
- The skills that `init --agents` writes are recognised without white space and table rules, so that a formatted one can still be updated and taken out. Any other change of a word still makes it a file of the user.

## For the release notes

- `rasp init --ci github` can run twice, and its workflow follows the format settings of the project. So do the skills that `rasp init --agents` writes.
- The link check no longer reports pages that a site builds from Markdown, links to other hosts, links that a template fills in and mail addresses after Chinese text.
- `rasp i18n check` knows strings that Android and Swift projects define outside their catalogs, and the notes in browser extensions.
- Files that cannot be formatted or parsed are named once, without the absolute path, with line and reason: shell, MDX, PHP, JSON, Python, CSS, GraphQL and components.
- `rasp fmt` and `rasp spell` no longer warn about large videos, archives and spreadsheets.
- `json-syntax` accepts comments in `nx.json`, `launchSettings.json` and `.zed/*.json`.
- Formatting PHP takes 14 to 18% less processor time.

READY 7f7e569d63219143df47af37252e846d18f7c681
