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

## Repaired

One commit each, oldest first. Each test fails without its repair.

| commit | what | new test |
| --- | --- | --- |
| 396650f5 | Refuse a file type glob with a folder before braces | - |
| e378b8f0 | Format a file with many comments about constructors in the time it needs | - |
| 9a99bf8c | Read ./ in the exclude of every [fmt] table as the folder of its file | `an_exclude_with_a_dot_holds_for_the_folder_of_its_table` in tests/fmt_own_table.rs, `a_line_that_prettierignore_never_matches_is_not_moved` in tests/fmt_own_table.rs |
| bb797b52 | Count the text in the editor for the max_size of a Python file | `max_size_counts_the_text_in_the_editor` in tests/lsp.rs |
| f729932a | Name the new places where the formatters print something else on purpose | - |
| 42c04b6d | Keep a Black, isort or Flake8 config that rasp.toml would overrule | `a_setting_for_ruff_that_rasp_toml_beats_keeps_its_old_config` in tests/config_migrate.rs, `a_setting_for_ruff_that_rasp_toml_has_too_is_imported` in tests/config_migrate.rs |
| 027e053c | Read keys that are merged into a hook of pre-commit or lefthook | `keys_that_are_merged_into_a_hook_of_pre_commit_or_lefthook_count` in tests/hooks_migrate_meaning.rs |
| 84d9faba | Leave out only the file at the top for `exclude = ./setup.py` of Flake8 | `a_file_at_the_top_that_flake8_leaves_out_hides_no_other_of_that_name` in tests/config_migrate.rs |
| 5f32bd50 | Keep the mode of a config that a move puts back | `a_config_that_is_put_back_after_its_proof_keeps_its_mode` in tests/config_migrate.rs |
| dcf43267 | Name the lines of .eslintignore that take a file back from ignorePatterns | `an_eslintignore_that_takes_a_file_back_keeps_the_config` in tests/config_migrate.rs |
| 89e87f8f | Let a package deny its warnings in every output format | `a_package_denies_its_warnings_in_every_output_format` in tests/lint_deny_warnings.rs |
| fe9ae663 | Read a config of ruff in each spelling of -c | `a_config_of_ruff_counts_in_each_spelling_of_the_flag` in tests/named_config.rs |
| d663fea0 | Let clippy pass with Rust 1.100.1 | - |
| 5ad8d36f | SQL files are read again when --config names a file without a dialect | `a_named_rasp_file_without_a_dialect_leaves_sql_files_readable` in tests/named_config.rs |
| e18b6997 | The steps of rasp run --config FILE read that file too | `builtin_steps_read_the_config_that_the_run_names` in tests/pipelines.rs |
| 7e79f7dc | A lint report names a Python file that is not UTF-8 and is not complete | `a_report_with_a_python_file_that_is_not_utf8_is_not_complete` in tests/lint_not_utf8.rs |
| a6e32c13 | A missing JavaScript file is refused with exit code 2 in every format | `a_missing_script_is_refused_as_any_other_missing_path_is` in tests/lint_explicit_paths.rs |
| 453ecf08 | A quiet lint run that fails for too many warnings counts them | `a_quiet_run_that_fails_for_too_many_warnings_counts_them` in tests/lint_deny_warnings.rs |
| b1ddb97a | Findings outside of the folder of the named config have paths that exist | `a_named_file_in_another_folder_keeps_the_places_of_all_findings` in tests/named_config.rs |
| d0274b2a | A rule of ruff or oxlint under [rules] is told which table it belongs in | `a_rule_of_another_table_is_told_where_it_belongs` in tests/config_wrong_values.rs |
| df01592c | The help of --config says that it takes a file with settings of rasp | `help_says_that_config_takes_a_file_with_settings_of_rasp` in tests/lint_help.rs |
| e5c58b9a | The pages name every table and list that a package config can hold | `the_pages_name_every_list_that_a_package_adds_to` in tests/docs_match.rs, `the_page_says_for_every_table_which_config_decides` in tests/docs_match.rs |
| 67273fc0 | Keep the backslash in CSS that would otherwise end its style element | `a_fix_does_not_end_the_style_element_it_is_in` in tests/html_and_json_rules.rs |
| 9f3edd55 | Keep a name writable when something beside its script sets it | `a_name_that_is_set_beside_its_script_gets_no_const` in tests/lint_html_scripts.rs |
| fdecfeb6 | Leave a JavaScript fix out that joins two statements | `a_fix_joins_no_statement_to_the_line_above` in tests/js_fix_keeps_meaning.rs |
| bec8f6bc | Keep the semicolon that starts the line after a component | `a_component_keeps_the_semicolon_of_the_next_line` in tests/js_fix_keeps_meaning.rs |
| 9bda292b | Keep an import that a decorated class may need at run time | `an_import_that_a_decorator_may_read_keeps_its_value` in tests/js_fix_keeps_meaning.rs |
| 45b94e4e | Give the named config of a run a name that clippy takes | - |

## Across the areas

| file:line | input | what happens | expected | how sure | new or old | repaired | before the merge |
| --- | --- | --- | --- | --- | --- | --- | --- |
| src/spell/settings.rs:125 | `files = ["docs/*.{md,txt}"]` in `[spell.types.notes]` | accepted, and no file ever matches, so its words are reported. `docs/*.md` is refused with a message | the same message | proven | new (90eb753b) | 396650f5 | no, but cheap |
| src/fmt/biome/kept.rs:177, :189, :241 and src/workspaces/far/manifests.rs:172, :176 | `cargo clippy --all-targets -- -D warnings` with 1.100.1, the version that CI takes | 6 errors (one more in tests/pipeline_far.rs), so the CI job for clippy is red | clean | proven | new | d663fea0 | yes, CI would be red |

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
| crates/rasp-ruff/src/careful.rs | the usual module `try: from tomllib import loads` / `except ImportError: from tomli import loads`, default rules, `rasp lint --fix` | removes the fallback and leaves `pass`; other modules that import `loads` from it fail on an older Python | leave it unless --unsafe-fixes | proven | old (ruff 0.16.9 does the same) | being tested | no, but wanted: default rules and a very common file |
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

Verdict: no case loses code, unstaged edits or staged content; seven proven faults in migrate, hooks migrate and lint are repaired in seven commits, and the three marked yes should be in before the merge.

| file:line | input | what happens | expected | how sure | new or old | repaired in commit | must be in before the merge |
|---|---|---|---|---|---|---|---|
| src/migrate/python.rs `Writer::set`, `extend` | rasp.toml with `[lint.python.lint] select = ["F"]` and `.flake8` with `select = F,E501`; or `[fmt] print_width = 80` and `[tool.black] line-length = 120`; `rasp config migrate --remove-sources` | says "imported", deletes the old config, but rasp.toml wins: E501 of Flake8 is no longer found, Python is wrapped at 80 | named as not imported, the old config stays | proven beside flake8 and black | old | 37f7104b | yes: findings vanish without a word |
| src/cli.rs `lint_with` (the call of `oxlint::run`) | `[lint] deny_warnings = true` only in web/rasp.toml, a warning in web/index.js, `rasp lint --format stylish` (also default, checkstyle, agent) | ends with 0; json, github, unix, sarif, gitlab, junit end with 1 | 1 in every format, as b926513c says ("in every kind of run") | proven | new (the setting of a package came in the range) | a9197894 | yes: CI stays green |
| src/hooks/migrate.rs:1476, 1009 | `.pre-commit-config.yaml` with `<<: *common` that holds `files` and `exclude` | the filters are lost without a note and the file is deleted; lefthook names `<<` and keeps its file | the merged keys count, as in pre-commit | proven | old | b988deba | yes: cheap, and the hook runs on other files |
| src/migrate/python.rs `"exclude"` of Flake8, line 794 | `exclude = ./setup.py` (and `**/setup.py`) | becomes `setup.py`: sub/setup.py is no longer linted (and with `**/`, the file at the top) | only the files that Flake8 leaves out | proven beside flake8 | new (b6f82f605) | 5b31f1d9 | no, but it hides findings |
| src/write.rs `put_back`, src/migrate/mod.rs `Originals::put_back` | `.prettierrc` with mode 0600; Ctrl-C during the proof, or a plain run whose proof fails | the file comes back with mode 0644 | the mode stays | proven (18 of 60 random Ctrl-C, and each failed proof) | new (the putting back came in the range) | 3446f1bb | no, small |
| src/migrate/eslint.rs `import` | `ignorePatterns: ["src/*"]` and `.eslintignore` with `!src/a.js` | src/a.js is no longer linted, nothing is named, .eslintrc.json is deleted | named as not imported | proven beside ESLint 8 | old | d86c07ce | no, rare |
| src/cli.rs `engine_args` | `rasp lint -cruff.toml`, `-c=ruff.toml`, or `-c gone.toml` in a project with only Python | the flag is dropped without a word, other rules are used | as `--config ruff.toml`; exit 2 for a missing file | proven | the two spellings were dropped before too, `-c FILE` for ruff is new | 5fa0b004 | no, cheap |

Open, low, not repaired:

| where | input | what happens | how sure | new or old |
|---|---|---|---|---|
| src/schema, `rasp schema` | `[pipelines.ci]` without `tasks`, `print_width = 0`, `[schema] mappings` with empty files, a custom rule with id "", `[deploy]` without recipe or run | the schema accepts it, rasp refuses it with exit 2. Never the other way round | proven | old |
| src/hooks/migrate.rs, simple-git-hooks | package.json with `"prepare": "simple-git-hooks"` | the script stays and prints an error at each npm install (exit 0, the hooks of rasp stay). For husky it is removed, for lefthook it is named | proven | old |
| src/migrate/python.rs, Black | `[tool.black]` without line-length and `[fmt] print_width = 100` | the default width 88 of Black is not named. rasp fmt wraps at 100 before and after the move | proven | old |
| src/migrate/python.rs, Black | committed `build/` folder | Black leaves it out by default, rasp fmt formats it, before and after the move | proven | old |
| src/migrate/python.rs, isort | `force_sort_within_sections = true` and both `from . import a` and `from .. import b` | ruff sorts `..` first, isort `.` first: a loud new finding, not named | proven | old |
| src/hooks/migrate.rs, lefthook | globs such as `*.JS` or `**/*.js` | lefthook ignores the case and needs a folder for `**/`; rasp does not | proven with lefthook 2.3.3 | old |
| src/migrate/biome.rs | overrides with only negated includes, `!**/gen` inside overrides, a language turned off and a later override with a formatter | Biome and rasp read these differently, before and after the move alike | proven | old |
| rasp.toml `[[overrides]] files = ["!src/**"]` | a list with only an excluded pattern | never matches, without a word | proven | old |
| src/hooks/run.rs `set_aside_unstaged` | two runs start at the same moment | the list of partly staged files could be read while another run has the edits aside | GUESS, 225 rounds of three runs at once did not show it | new |

What held: 1700 random hook runs (edits, renames, deletes, links, modes, CRLF, commit -a, commit path, amend, failing, killed), 180 random kills during a commit, 225 rounds of three runs at once, merge commits with conflicts, a linked worktree; 200 random ESLint, 200 Prettier, 300 Biome configs, 34 Black and 26 Flake8 exclude patterns, about 400 isort configs, each beside the original tool; 110 random kills of migrate; second runs; CRLF, BOM and comments.

## (5) docs, messages, exit codes, report formats

No page hides a broken project behind a wrong sentence, but the program did: `rasp run --config FILE` was green on a project that FILE refuses, and `--config FILE` broke every SQL file; both are older than the range and repaired here.

Commits are in wt/docs (detached HEAD), in this order on top of the base: 50a56ec7, f911289b, c3eeebca, 2614416f, b565deb3, cb71daed, 451667b4, 7ee435cc, deadb190.

| file:line | input | what happens | expected | how sure | new or old | repaired | before the merge |
| --- | --- | --- | --- | --- | --- | --- | --- |
| src/tools/sql_config.rs:11 | `rasp lint --config team.toml` or `rasp fmt --config team.toml` with any `.sql` file, team.toml has no `[sql] dialect` | `sqruff crashed`, no SQL file is checked or formatted, exit 2. The helper is sent `"dialect": null`, which it refuses | the file is linted | proven | old, in 0.1.10 too | 50a56ec7 | yes: 0.2.0 makes `--config` the one way to name settings |
| src/pipeline/exec.rs:429 | `rasp run --config team.toml` (also `rasp ci`), team.toml sets rules to `error` | the steps start without the file, pass and are cached, while `rasp check --config team.toml` exits 1 | the steps read the named file | proven | old | f911289b (`loc` has no `--config`; the page says so) | yes: a broken project is green |
| src/cli.rs:2622 | `rasp lint --output-format json` with a Python file that is not UTF-8 | exit 2, but `"complete": true`, `"failed": []`, SARIF `executionSuccessful: true` | complete false and the file in `failed` | proven | old | c3eeebca | yes, cheap: a report says complete and is not |
| src/cli.rs:1582 | `rasp lint nope.js --output-format json` (sarif, gitlab, junit, github) | `No files found to lint` and half a report of oxlint, exit 1 | `no such path nope.js`, exit 2, as for `nope.py` | proven | old | 2614416f | no, but cheap |
| src/cli.rs:2447 | `rasp lint --quiet --max-warnings 0 a.js` with one warning | `no problems` and exit 1 | the number of warnings | proven | old | b565deb3 | no |
| src/pipeline/exec.rs:592 | `rasp lint --config s/team.toml --output-format json` from the folder above `s` | `"root"` is `.../s`, the path of a JavaScript finding is `a.js`, which is not there | the full path, as other linters give | proven | old | cb71daed | no |
| src/rules.rs:749 | `"ruff/F401" = "off"` or `no-debugger = "off"` under `[rules]` | "is not set by rasp.toml", or only "unknown rule" | the message names the table in rasp.toml | proven | old words, untrue since 0.2.0 | 451667b4 | no, but cheap |
| src/python.rs, src/deadcode/mod.rs, src/tools/swift.rs | `rasp lint/fmt/deadcode --help`, the SwiftFormat warning | `--config` does not say that it takes a file with settings of rasp, oxlint's formats are missing, the warning asks for a file where `[fmt.swift]` is enough | as the pages say | proven | old words, incomplete since 0.2.0 | 7ee435cc | no |
| site: maintaining-config, monorepos, cache, check, ci, config | read against the program | lists without `[spell]`, `[deadcode]`, `[deploy]`, `fmt.exclude`; "every task that passes" is cached; `files.exclude` relative to the root; a sample without one line | as the program does | proven | partly new | deadb190 | no |
| src/pipeline/exec.rs (`parse_fmt`) | `rasp run fmt --report sarif` with a Python file that fmt cannot read | the run is red, but the SARIF report says `executionSuccessful: true` and GitLab is `[]` | the file is named in the report | proven | old | no | no: the exit code is right |
| src/pipeline/exec.rs (`parse_fmt`) | the `fmt` step of `rasp run` and a file name with a newline | the report names `new/x0Aline.js` | the real name | proven | old | no | no, rare |
| `rasp deadcode --reporter github-actions`, `markdown`, `compact` | a file name with a newline or a control character, or `back\slash.ts` on Linux | raw control characters, a broken list, `back/slash.ts` | the name made visible | proven | old | no | no, rare |
| `rasp run -j 0` | | taken as 1 without a word | an error, or the page says it | proven | old | no | no |
| `rasp lint` with a dangling symlink in a walk | | skipped without a word | named, or the page says it | proven | old | no | no |
| `debug-leftovers` | `console.log(1);debugger` on one line | only the first is found | both | proven | old | no | no: oxlint finds the second |
| `a.py was not checked: is left out by ...` | a named file that `files.exclude` leaves out | the sentence has no subject after the colon | plain words | proven | old | no | no |
