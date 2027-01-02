# read-the-new-base (WK4)

Verdict so far (the reading goes on): **not yet**. No code of users is lost by `rasp fmt`. These should be repaired before the merge of #1095:

- `--affected` leaves out packages whose folder was deleted or is reached through a link.
- A CSS fix in a page writes a real `</style>`, and two fixes write `const` for a name that another script or the template changes.
- `--config FILE` breaks every SQL file.
- `rasp run --config FILE` starts its steps without the file and so passes green.
- `rasp config migrate` deletes settings of Flake8, Black and merged YAML keys that it did not move.
- `exclude = ["./*.js"]` under `[fmt]` in the top table leaves nothing out (repaired here).
- One new step of the TypeScript formatter needs time that grows with the square of the file (repaired here).

The repairs are one commit each on this branch. The column for the commit is filled in as they arrive.

Base: 8274f3c7 (`settings-with-all-reviews`), 154 commits on 5a9b02bf9. Five independent readers, one for each area of the order, each with the built program.

## Across the areas

| file:line | input | what happens | expected | how sure | new or old | repaired | before the merge |
| --- | --- | --- | --- | --- | --- | --- | --- |
| src/spell/settings.rs:125 | `files = ["docs/*.{md,txt}"]` in `[spell.types.notes]` | accepted, and no file ever matches, so its words are reported. `docs/*.md` is refused with a message | the same message | proven | new (90eb753b) | yes, being tested | no, but cheap |

The released program 0.1.10 beside the new base on 15 public projects (express, svelte, vue core, starlight, flask, requests, gin, ripgrep, laravel framework, rubocop, gson, jekyll, Alamofire, handlebars.js, base-ui), each with `fmt`, `fmt` again with `--check`, `check`, `lint` and `lint --fix`: the same exit codes and the same files everywhere but for two wanted things. Scripts without an extension are checked and formatted now (7 files in jekyll, 4 in ripgrep, 1 in laravel), and two findings of no-useless-escape about `<\/` in Svelte files are gone.

## (1) lint --fix and the rules

The JavaScript, Python, CSS and page fixes hold up well (no panic, no broken syntax, no lost comment in about 70,000 mutated examples and 900 real files), but two `--fix` faults break web pages and should be repaired before the merge.

| file:line | input | what happens | expected | how sure | new or old | repaired | must be in before the merge |
|---|---|---|---|---|---|---|---|
| crates/rasp-oxc-linter/src/rules/eslint/prefer_const.rs | `html = true`, `prefer-const`, page `<script>let b = 2;</script><p onclick="b++">` or a second `<script>b = 3</script>`, `rasp lint --fix` | writes `const b = 2`, the click then throws a TypeError | leave `let` | proven | the code is old, pages with scripts are new in 0.2.0 | being tested | yes: a safe fix breaks working pages |
| src/rules/by_language/biome.rs `styles` | rule `css-useless-escape-in-string`, page with `<style>a::before{content:"<\/style>"}</style>`, `rasp --fix` | writes `</style>` inside the style element, which ends there; the rest of the CSS becomes page text | leave the backslash | proven | new rule of 0.2.0, older than the range | being tested | yes: small repair, breaks a page |
| crates/rasp-oxc-linter/src/rules/typescript/consistent_type_imports.rs | `import { Dep } from "./dep"` used only in the constructor of an `@Injectable()` class, `--fix` | writes `import type { Dep }`; with `emitDecoratorMetadata` (NestJS, Angular) the class can no longer be injected | not a safe fix there | proven for the text, the run time effect is that of TypeScript | old (upstream names it as open) | being tested | no, but wanted |
| same file | `import A, { type B, C } from "./a" with { type: "json" }`, `--fix` | splits the import and drops the attributes from one half | leave the fix out | proven | old | being tested | no |
| crates/rasp-oxc-linter/src/fixer/readable.rs | code without semicolons: `const a = b` / `console.log(a);` / `[1].map(a)` with no-console and `--fix-dangerously`; `const a = b` / `!!(c ? d : e) ? f() : g()` with no-extra-boolean-cast and `--fix` | the next line becomes part of the line above: `b[1].map(a)`, `b(c ? d : e)` | leave the fix out | proven, 15 rules | old | being tested | no |
| no_var.rs, prefer_const.rs | `var n = 1` in Vue or Svelte with `@click="n = 2"`; `let n = 0` at the top of an Astro file with `{list.map(() => n++)}` | writes `const`, the template can no longer set it | `let` | proven | old | being tested | no |
| fixer/readable.rs | a file with CRLF and one of about 15 rules, such as `import/newline-after-import`, `--fix` | the new lines end with LF, the file has mixed line ends (551889f9 repaired one rule only) | CRLF | proven | old | being tested | no |
| loader/partial_loader/html.rs `length_before_a_script` | Vue file whose template holds `:title="'<script>...</script>'"` above the real scripts | the text in the attribute is linted as the first script, the last real script is not read at all | read the real scripts | proven | old | being tested | no |
| crates/rasp-oxc-linter/src/utils/biome.rs `run` | JavaScript that Biome's parser refuses, such as `if (a) function f() {}` | every `biome/*` rule is silent and the run says `no problems` | name the file as not checked | proven | old | no; 0 of 10,800 real files are hit | no |
| loader/partial_loader/mod.rs `find_script_start` | Vue file with 15,000 times `<b <script-x>` (200 KB) | 33 s in a debug build, grows with the square | linear | proven | known open point | no | no |

## (2) fmt and the languages

The formatters kept code and text in all of about 115,000 formatted files and mutants; I found one new quadratic step, one setting that leaves nothing out, one wrong size in the editor and missing entries in DIVERGENCES.md, and repaired all four.

| file:line | input | what happens | expected | how sure | new or old | repaired in commit | before the merge |
| --- | --- | --- | --- | --- | --- | --- | --- |
| src/fmt/discover.rs:1237 | `[fmt] exclude = ["./*.js"]` in the top rasp.toml, or in web/rasp.toml when there is no rasp.toml above | a.js is rewritten although it is excluded. With a rasp.toml above web the same table works. `!./keep.js` has the same fault | the same meaning everywhere; the release notes say that paths such as ./*.js work in the [fmt] of a package | proven | the top table is old, the half repair 96ad900b is new | 8168c21d | yes: files that the table leaves out are rewritten |
| crates/rasp-oxc-formatter/src/unread.rs:16 and :51 | a .ts file with many `// constructor` comments (16,000 lines, 240 KB) | more than 25 s in a debug build; 15.1 billion instructions for 4,916 lines | time in proportion to the size (now 0.084 billion) | proven | new | 89b8408c | yes, small and safe |
| src/fmt/discover.rs:375, src/lsp/worker.rs:500 | editor, Python, `max_size = 30`, file on disk 100 bytes, text in the editor 10 bytes | the text is not formatted, the size on disk counts. Other languages count the text in the editor | the text in the editor counts | proven | new (079e7744) | tests running | no, but cheap |
| DIVERGENCES.md | Go `// +build` notes, `srcset`, Markdown `&#10;`, Javadoc `</p b`, comments that Biome drops, `{#await p then v}{/await}` | rasp prints something else than the original tool on purpose, and the page does not say so | an entry for each | proven with the original programs | new | to be committed | no |

## (3) cache, plan, affected, far folders, watch and the daemon

Nothing in the range is worse than 0.1.10, but `--affected` left packages out after a deletion and behind symbolic links, a step that creates what a dependency reads was followed by a wrong "cached", and several usual forms of .NET, CMake, tsconfig and Python stayed cached after a change.

What held, in about 200 tries: the common forms of npm, pnpm, yarn, Cargo, Go, uv, Poetry, Gradle, Maven, SwiftPM, Dart and Composer; odd file names; same size and time; cycles and link loops; files that change during the run; four runs at once; files that cannot be read (also not as root); the daemon against a cold run (26 comparisons); up to 400 packages. Each row was run as: run, run (cached), change, run, revert, run.

| file:line | input | what happens | expected | sure | new/old | repaired | before merge |
| --- | --- | --- | --- | --- | --- | --- | --- |
| src/pipeline/kept.rs `direct` | one `rasp run` with several steps, app needs the package lib; a step in the middle creates the far folder, the extended config, go.work, Directory.Build.props or .cargo/config.toml that lib reads, and its content differs in the next run | the step after it is cached under the old key | runs again | proven (pnpm overrides were right) | the kept answer is new in the range; 0.1.10 had the same result because it did not read these forms | in work, commit follows | yes, a wrong cached in the code that the range adds |
| src/workspaces/far/mod.rs `Users::of` | app has `link:../ext/lib` or `extends: ../conf/base.json`; the folder or file is deleted, renamed or cannot be reached | `--affected` lists no package, so CI is green although app is broken | app | proven | old, also in 0.1.10 | in work, commit follows | yes, a broken project is green |
| src/workspaces/far/mod.rs `Users::of` | app/src is a symbolic link to ../shared and shared/a.js changes; a linked file; a link inside a far folder; a link that now leads elsewhere | the cached task runs again, but `--affected` leaves app out | app | proven | old, also in 0.1.10 | in work, commit follows | yes |
| src/workspaces/mod.rs `affected` | a whole package is deleted and others still need it (tried in the public projects vuejs/core, base-ui, svelte and ripgrep: @vue/runtime-core, @base-ui/utils, svelte, grep-matcher) | `--affected` lists nothing, in ripgrep only the root | the packages that need it | proven | old | in work, commit follows | yes |
| src/workspaces/far/above.rs `expanded` | pnpm member `../libs/**`, and a copy of the package in libs/l/target or in a hidden folder | the copy takes the place of the real package, the task is cached after a change in libs/l. Also slow: 200 packages and 3,000 folders in target take 3.3 to 6.4 s, with `../libs/*` 0.2 to 0.5 s | runs again, folders are listed once | proven, 3.26 s before and 0.15 s after | new | in work, commit follows | no, but cheap |
| src/workspaces/far/above.rs OF_DOT_NET, manifests.rs `attributes`, `with_properties`, `dot_net` | NuGet.Config in its usual spelling or .editorconfig above a project; `<ProjectReference Include='..\lib\lib.csproj' />`; `GetPathOfFileAbove('x.props', ...)`; a key file or rule set | cached | runs again | proven | the reader is new, 0.1.10 did not see it either | in work, commit follows | no, but cheap |
| src/workspaces/far/manifests.rs `cmake` | `get_filename_component(ROOT ${CMAKE_CURRENT_SOURCE_DIR}/.. ABSOLUTE)` and `${ROOT}/lib`; `${CMAKE_SOURCE_DIR}/../x` in a folder below; `list(APPEND CMAKE_MODULE_PATH ...)` | cached | runs again | proven | as above | in work, commit follows | no, but cheap |
| src/workspaces/far/manifests.rs `type_script` | `extends: "../conf/base"` with a folder conf/base beside conf/base.json; `baseUrl: ".."`, own or inherited, with imports such as libs/shared/x | cached | runs again | proven | as above | in work, commit follows | no, but cheap |
| src/workspaces/far/manifests.rs `of_python`, `toml_path`, `format_of` | Hatch `{root:parent:uri}` and `{root:uri}/..`; `[tool.ruff] extend`; Poetry `from`; Hatch force-include; setuptools `where`; requirements/dev.txt and requirements.in | cached | runs again | proven | as above | in work, commit follows | no, but cheap |
| src/workspaces/far/above.rs `crates_above`; manifests.rs | rust-toolchain.toml above a crate without a workspace; Composer autoload `../src/`; `cd ../lib` in a Makefile; `file:../my%20lib` | cached | runs again | proven | as above | in work, commit follows | no, but cheap |
| src/pipeline/step.rs HOME_CONFIGS | `rasp run fmt`, then ~/.rustfmt.toml, ~/.config/rustfmt/rustfmt.toml or ~/.config/mago.toml changes | cached, with --force it fails. The page Pipelines says that configs in the home directory count | runs again | proven; ~/.cargo/config.toml is a guess and was added too | old | in work, commit follows | no, rare |
| src/workspaces/far/code.rs `expression` | `gem "x", path: "../x" if Dir.exist?("../x")` and ../x is not there, as in the Gemfiles of rubocop and jekyll | the task is never cached: "names a folder above the repository", because the condition is read as a part of the path | cached, and ../x counts as soon as it is there | proven | new in the range | in work, commit follows | no, but it hits well-known projects |
| package.json scripts and `run` | `"build": "node ../scripts/b.mjs"`, `run = "sh ../scripts/b.sh"`, and the script changes | cached | the page Pipelines says that only paths which a manifest names are seen, so this is a wish | proven | old | no | no |
| src/workspaces/far | overrides `react: "workspace:lib@*"`; `${configDir}/../x` in tsconfig; CMakePresets `include`; setup.cfg `file: ../x`; uv.toml above; `include` in .cargo/config.toml and a vendored source; Deno, just and Bazel; jest or tsup config that names `../x` | cached | runs again | proven | old gap | no | no, rare |
| src/selection.rs `untracked` | a new file that git does not track inside a submodule | `--affected` does not list the package | the package | proven | old | no | no, rare |
| src/pipeline/scene.rs | an `extends` file that is missing, appears and vanishes again while the task runs | the result is stored | not cached | proven | old | no | no, contrived |

## (4) rasp.toml, config migrate, hooks, rasp schema

Verdict: nothing found that loses code or unstaged edits; five settings or modes are lost by the two migrate commands, each proven (repairs under way).

| file:line | input | what happens | expected | how sure | new or old | repaired | before the merge |
|---|---|---|---|---|---|---|---|
| src/migrate/python.rs `Writer::set` | rasp.toml with `[lint.python.lint] select = ["F"]` and `.flake8` with `select = F,E501`, or `[fmt] print_width = 80` and `[tool.black] line-length = 120` | migrate says "imported", deletes the old config, but rasp.toml wins: the E501 finding of Flake8 is gone, Python is wrapped at 80 | name the setting as not imported and keep the old config | proven (flake8 and black beside rasp) | old | being written | yes: findings vanish without a word |
| src/hooks/migrate.rs:1476 | `.pre-commit-config.yaml` with `<<: *common` holding `files` and `exclude` | the filters are lost without a note and the file is deleted | the merged keys are read, as pre-commit does | proven | old | being written | yes, cheap |
| src/migrate/python.rs `"exclude"` of Flake8 | `exclude = ./foo.py` | `lint.exclude = ["foo.py"]`: sub/foo.py is no longer linted | only the file at the top is left out | proven (flake8 beside rasp) | new (range) | being written | yes: green although broken |
| src/write.rs `put_back`, src/migrate/mod.rs `Originals::put_back` | `.prettierrc` with mode 0600, Ctrl-C during the proof | the file comes back with mode 0644 | the mode stays | proven | new (range) | being written | no, small |
| src/migrate/eslint.rs `import` | `ignorePatterns: ["src/*"]` and `.eslintignore` with `!src/a.js` | src/a.js is no longer linted, nothing is named, .eslintrc.json is deleted | named as not imported | proven (ESLint 8 beside rasp) | old | being written | no, rare |
| src/cli.rs `lint_with` (the call of `oxlint::run`) | `web/rasp.toml` with `[lint] deny_warnings = true`, a warning in web/index.js, `rasp lint --format stylish` (also default, checkstyle, agent) | ends with 0; json, github, unix, sarif end with 1 | 1 in every format, as "Let a package deny its warnings in every kind of run" says | proven | new (range) | being written | yes: CI stays green |
| src/cli.rs `engine_args` | `rasp lint -cruff.toml`, `-c=ruff.toml`, `-c gone.toml` in a project with only Python | the flag is dropped without a word, other rules are used | same as `--config ruff.toml`; exit 2 for a file that is not there | proven | `-c FILE` is new, the silent rest old | being written | no, cheap |

## (5) docs, messages, exit codes, report formats

No page has an untrue sentence that hides a broken project, but `--config FILE` of `rasp lint` and `rasp fmt` breaks every SQL file (older than the range), and some messages and reports of 0.2.0 name the wrong place. (Work goes on.)

| file:line | input | what happens | expected | how sure | new or old | repaired | before the merge |
| --- | --- | --- | --- | --- | --- | --- | --- |
| src/tools/sql_config.rs:11 | `rasp lint --config team.toml` or `rasp fmt --config team.toml` in a folder with any `.sql` file, where team.toml has no `[sql] dialect` | `sqruff crashed: it ended with exit status: 1`, no SQL file is checked or formatted, exit 2. The helper process is sent `"dialect": null`, which its reader refuses | the file is linted | proven | old (df56548f and before, so in 0.1.10) | being repaired | yes: 0.2.0 makes `--config` the one way to name settings |
| src/pipeline/exec.rs:429 (`builtin`) | `rasp run --config team.toml` (also `rasp ci`) where team.toml sets `debug-leftovers = "error"` and `no-debugger = "error"`, and `a.js` holds `debugger;` | the steps are started without the file, so `check` and `lint` pass green and are stored in the cache, while `rasp check --config team.toml` and `rasp lint --config team.toml` exit 1 | the steps read the named file ("Read this `rasp.toml` instead of searching for one") | proven | old | being repaired | yes if cheap: a broken project is green, and `--config` carries all settings since 0.2.0 |
| src/cli.rs:1582 | `rasp lint nope.js --output-format json` (or sarif, gitlab, junit, github) in a folder | prints `No files found to lint. ...` and then half a report of oxlint, exit 1 | `rasp: no such path nope.js`, exit 2, as for `nope.py`, `nope.sh` and a folder, and as the page of lint says | proven | old | planned | no, but cheap |
| src/cli.rs:2447 | `rasp lint --quiet --max-warnings 0 a.js` with one warning | prints `✓ no problems` and exits 1 | the number of warnings that made it fail | proven | old | planned | no |
| src/cli.rs:2622 | `rasp lint --output-format json` with a Python file that is not UTF-8 | exit 2, but `"complete": true`, `"failed": []` and SARIF `executionSuccessful: true`; the same with a JavaScript file says complete false | complete false and the file named in `failed` | proven | old | planned | no, but a report that says complete is wrong |
| src/pipeline/exec.rs:592 | `rasp lint --config s/team.toml --output-format json` from the folder above `s` | `"root"` is `.../s` and the path of a JavaScript finding is `a.js`, which is not there; other linters give the full path | the full path | proven | old | planned | no |
| src/rules.rs:749 | `"ruff/F401" = "off"` under `[rules]` | "is not set by rasp.toml; use [lint.python] or ruff.toml for it", although [lint.python] is in rasp.toml | the message names the table in rasp.toml and does not deny it | proven | old words, untrue since 0.2.0 | planned | no, but cheap |
