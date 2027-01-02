# read-the-new-base (WK4)

Verdict so far (the reading goes on): **not yet**. No code of users is lost by `rasp fmt`. These should be repaired before the merge of #1095: `--affected` leaves out packages whose folder was deleted or is reached through a link, a CSS fix in a page writes a real `</style>`, `--config FILE` breaks the SQL files, and one new step of the TypeScript formatter needs time that grows with the square of the file.

Base: 8274f3c7 (`settings-with-all-reviews`), 154 commits on 5a9b02bf9. Five independent readers, one for each area of the order, each with the built program.

## (1) lint --fix and the rules

Work in progress: two proven faults so far that change what a page or a script means after --fix.

| file:line | input | what happens | expected | sure | new/old | repaired | before merge |
|---|---|---|---|---|---|---|---|
| src/rules/by_language/biome.rs `styles` | page with `<style>a::before{content:"<\/style>"}</style>` and rule css-useless-escape-in-string, `rasp --fix` | writes `</style>` into the style element, the element ends there and the rest of the style becomes page text | the finding may stay, the backslash must stay | proven | to check | open | yes, breaks a page |
| crates/rasp-oxc-linter/src/fixer/readable.rs | code without semicolons, e.g. `zza = zzb` + newline + `Boolean(a \|\| b) ? c() : d()` with no-extra-boolean-cast, `--fix` | writes `(a \|\| b) ? ...` on a line that now continues the line above: `zzb(a \|\| b)` is called | leave the fix out | proven | old | open | no |

## (2) fmt and the languages

No lost or changed code found so far in about 75,000 formatted files and mutants; one new quadratic step in the TypeScript formatter.

| file:line | input | what happens | expected | how sure | new or old | repaired | before the merge |
| --- | --- | --- | --- | --- | --- | --- | --- |
| crates/rasp-oxc-formatter/src/unread.rs:16 and :51 | a .ts file with many `// constructor` comments (16,000 lines, 240 KB) | `rasp fmt` needs more than 25 s (debug build), 2.0 s for 4,000 lines; 0.1.10 (release build) 0.05 s. Every such word in a comment walks back over all comments above it | time in proportion to the size | proven | new (file is new in the range) | in work | yes, cheap |

## (3) cache, plan, affected, far folders, watch and the daemon

The daemon, watch, changes during a run and the common npm, pnpm, yarn, Cargo, Go, uv, Gradle and Maven forms held in about 200 tries; `--affected` leaves packages out after a deletion and behind links, and several usual forms of .NET, CMake, tsconfig, Python and package.json scripts stay "cached" after a change.

Each row was run as: run, run (cached), change, run, revert, run. "new" = the line came in with 5a9b02bf9..8274f3c7, "old" = it was so before. Repairs are added as they are done.

| file:line | input | what happens | expected | sure | new/old | repaired | before merge |
| --- | --- | --- | --- | --- | --- | --- | --- |
| src/workspaces/far/mod.rs `Users::of` | app has `link:../ext/lib` (or `extends: ../conf/base.json`), ext/lib is deleted, renamed or unreadable | `--affected` lists no package, CI is green although app is broken | app | proven | new reader, old gap | open | yes, the worst of the affected faults |
| src/workspaces/far/mod.rs `Users::of` | app/src is a symbolic link to ../shared, shared/a.js changes; also a linked file, a link inside a far folder, a link that gets another target | the cached task runs again, but `--affected` leaves app out | app | proven | old gap | open | yes |
| src/workspaces/mod.rs `affected` | packages/lib is deleted, app still needs `lib: workspace:*` | `--affected` lists nothing | app | proven | old | open | yes |
| src/pipeline/step.rs HOME_CONFIGS | `rasp run fmt`, then ~/.rustfmt.toml or ~/.config/mago.toml changes | cached, with --force it fails | runs again | proven | old | open | no, rare |
| src/workspaces/far/above.rs OF_DOT_NET | NuGet.Config (the usual spelling) or .editorconfig above a project | cached | runs again | proven | new | open | cheap |
| src/workspaces/far/manifests.rs `attributes` | `<ProjectReference Include='..\lib\lib.csproj' />` in single quotes | cached | runs again | proven | new | open | cheap |
| src/workspaces/far/manifests.rs `with_properties` | `<Import Project="$([MSBuild]::GetPathOfFileAbove('x.props', ...))"/>` | cached and no doubt | runs again | proven | new | open | cheap |
| src/workspaces/far/manifests.rs `cmake` | `get_filename_component(ROOT ${CMAKE_CURRENT_SOURCE_DIR}/.. ABSOLUTE)` then `add_subdirectory(${ROOT}/lib lib)`; `${CMAKE_SOURCE_DIR}/../x` in a folder below; `list(APPEND CMAKE_MODULE_PATH ../cmake)` | cached | runs again | proven | new | open | cheap |
| src/workspaces/far/manifests.rs `type_script` | `extends: "../conf/base"` with a folder conf/base beside conf/base.json; `baseUrl: ".."` with imports from there | cached | runs again | proven | new | open | cheap |
| src/workspaces/far/manifests.rs `of_python`, `toml_path` | Hatch `lib @ {root:parent:uri}/lib`, `[tool.ruff] extend = "../r.toml"`, `packages = [{include, from = "../src"}]`, `where`, `pythonpath`, force-include | cached | runs again | proven | new | open | cheap |
| src/workspaces/far/above.rs `crates_above` | rust-toolchain.toml above a crate that is in no workspace | cached after another channel | runs again | proven | old | open | cheap |
| package.json `"build": "node ../scripts/b.mjs"`, or `run = "sh ../scripts/b.sh"` | the script changes | cached | runs again | proven | old, the page says only that paths which no manifest names are not seen | open | no |
| src/workspaces/far/above.rs `expanded` | pnpm member `../libs/**` with 3,000 folders in target, 200 packages | `plan` 6.4 s, with `../libs/*` 0.5 s: packages times folders | once per run, without hidden and built folders | proven | new | open | no |

## (4) rasp.toml, config migrate, hooks, rasp schema

Nothing written down yet.

## (5) docs, messages, exit codes, report formats

No page has an untrue sentence that hides a broken project, but `--config FILE` of `rasp lint` and `rasp fmt` breaks every SQL file (older than the range), and some messages and reports of 0.2.0 name the wrong place. (Work goes on.)

| file:line | input | what happens | expected | how sure | new or old | repaired | before the merge |
| --- | --- | --- | --- | --- | --- | --- | --- |
| src/tools/sql_config.rs:11 | `rasp lint --config team.toml` or `rasp fmt --config team.toml` in a folder with any `.sql` file, where team.toml has no `[sql] dialect` | `sqruff crashed: it ended with exit status: 1`, no SQL file is checked or formatted, exit 2. The helper process is sent `"dialect": null`, which its reader refuses | the file is linted | proven | old (df56548f and before, so in 0.1.10) | being repaired | yes: 0.2.0 makes `--config` the one way to name settings |
| src/cli.rs:1582 | `rasp lint nope.js --output-format json` (or sarif, gitlab, junit, github) in a folder | prints `No files found to lint. ...` and then half a report of oxlint, exit 1 | `rasp: no such path nope.js`, exit 2, as for `nope.py`, `nope.sh` and a folder, and as the page of lint says | proven | old | planned | no, but cheap |
| src/rules.rs:749 | `"ruff/F401" = "off"` under `[rules]` | "is not set by rasp.toml; use [lint.python] or ruff.toml for it", although [lint.python] is in rasp.toml | the message names the table in rasp.toml and does not deny it | proven | old words, untrue since 0.2.0 | planned | no, but cheap |
