# Dead code in JavaScript and TypeScript: rasp against knip

`rasp deadcode` was run on public projects and compared, finding by finding, with knip 6.56.2, the version that rasp names. Each project was cloned, installed with its own lock file and checked with its own knip configuration, where it has one. Every finding of the kinds that `--fix` acts on (files, packages, exports) that only rasp had was read, and its cause was fixed or is listed below.

77 projects were compared; 58 of them are monorepos and 12 have a knip configuration of their own (the others run with the defaults of knip). "Before" is commit c1f7ce4, "after" is the branch.

Sum over the projects where knip runs:

| Findings that only rasp has | Before | After |
|---|---|---|
| files | 401 | 13 |
| dependencies and devDependencies | 160 | 9 |
| exports | 184 | 70 |
| types | 61 | 19 |
| unresolved | 287 | 287 |
| unlisted | 106 | 102 |
| duplicates (never changed by `--fix`) | 348 | 350 |
| other | 36 | 36 |
| all | 1583 | 886 |

## Results per project


| Project | Commit | knip | rasp before | rasp after | only rasp before | only rasp after | files and packages only rasp before | after |
|---|---|---|---|---|---|---|---|---|
| TanStack/form | 2b46221c71 | 0 | 3 | 0 | 3 | 0 | 0 | 0 |
| TanStack/query | 591530f522 | 1 | 2 | 1 | 1 | 0 | 1 | 0 |
| TanStack/virtual | 98eb1a5f97 | 0 | 1 | 0 | 1 | 0 | 1 | 0 |
| actions/checkout | f548e57e54 | 13 | 30 | 28 | 18 | 16 | 0 | 0 |
| actions/toolkit | 01538f29fb | 273 | 3 | 3 | 1 | 1 | 0 | 0 |
| antfu-collective/ni | fdb3c29918 | 5 | 3 | 3 | 0 | 0 | 0 | 0 |
| antfu-collective/taze | 4014b1dde3 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| antfu/eslint-config | bb2013690a | 95 | 85 | 85 | 0 | 0 | 0 | 0 |
| apollographql/apollo-client | 20ccba6ee6 | 32 | 7 | 5 | 5 | 3 | 4 | 3 |
| axios/axios | 336118113b | 215 | 19 | 19 | 8 | 8 | 0 | 0 |
| chalk/chalk | 96a79b9fd8 | 9 | 15 | 10 | 8 | 3 | 1 | 1 |
| colinhacks/zod | 43ef1883df | 413 | 213 | 198 | 25 | 11 | 14 | 1 |
| cypress-io/github-action | 4b13f6349a | 95 | 24 | 24 | 2 | 2 | 0 | 0 |
| date-fns/date-fns | a9739fb3e5 | 141 | 90 | 84 | 7 | 2 | 5 | 0 |
| documenso/documenso | 1af8027891 | 2421 | 1211 | 1193 | 210 | 184 | 1 | 0 |
| drizzle-team/drizzle-orm | 3bcb6a27ec | 1134 | 577 | 306 | 9 | 1 | 8 | 1 |
| electron-react-boilerplate/electron-react-boilerplate | e5b8242d8b | 48 | 13 | 10 | 2 | 0 | 2 | 0 |
| electron/forge | 54e44ac04e | 107 | 44 | 28 | 44 | 28 | 17 | 0 |
| element-plus/element-plus | e15833238d | 1190 | 1137 | 1132 | 7 | 1 | 3 | 0 |
| elysiajs/elysia | 80f63b9ec0 | 106 | 4 | 4 | 3 | 3 | 0 | 0 |
| eslint/eslint | 1f911d79da | 29 | 21 | 19 | 3 | 1 | 1 | 0 |
| excalidraw/excalidraw | c2afe49b0c | 86 | 147 | 59 | 88 | 0 | 9 | 0 |
| expressjs/express | 43fca52d28 | 33 | 20 | 20 | 0 | 0 | 0 | 0 |
| fastify/fastify | 683453c473 | 59 | 34 | 32 | 1 | 0 | 1 | 0 |
| honojs/hono | e5918fd32b | 62 | 32 | 25 | 8 | 1 | 7 | 0 |
| iamkun/dayjs | 5dbb6d880b | 143 | 153 | 143 | 10 | 0 | 10 | 0 |
| kysely-org/kysely | c1880f26df | 393 | 36 | 34 | 3 | 1 | 2 | 0 |
| lit/lit | 42d7d267df | 1090 | 754 | 586 | 152 | 21 | 126 | 3 |
| mobxjs/mobx | 2f18fc80e1 | 26 | 19 | 17 | 2 | 0 | 2 | 0 |
| moment/luxon | f427515a38 | 23 | 17 | 17 | 0 | 0 | 0 | 0 |
| nestjs/nest | ae947f4d26 | 1404 | 751 | 740 | 16 | 5 | 11 | 0 |
| nodemailer/nodemailer | 90363ad0cb | 189 | 64 | 64 | 46 | 46 | 0 | 0 |
| nuxt/image | cca19450be | 0 | 1 | 1 | 1 | 1 | 1 | 1 |
| nuxt/ui | e44cb12dea | 1347 | 90 | 90 | 40 | 40 | 0 | 0 |
| octokit/octokit.js | fa21b9e783 | 3 | 2 | 2 | 0 | 0 | 0 | 0 |
| octokit/webhooks.js | cc2c8f388e | 34 | 2 | 2 | 0 | 0 | 0 | 0 |
| pmndrs/jotai | 75a9043288 | 75 | 19 | 16 | 3 | 0 | 2 | 0 |
| pmndrs/valtio | 1ba9a31cf9 | 35 | 12 | 12 | 1 | 0 | 1 | 0 |
| pmndrs/zustand | 6fd8b3920f | 29 | 2 | 1 | 1 | 0 | 1 | 0 |
| preactjs/preact | c3867676f1 | 86 | 45 | 43 | 26 | 24 | 2 | 0 |
| preactjs/signals | 75a56dac47 | 101 | 73 | 77 | 4 | 2 | 4 | 2 |
| radix-ui/primitives | fb7f2bc1c3 | 60 | 281 | 279 | 231 | 230 | 1 | 0 |
| reduxjs/redux | 82edd722b2 | 103 | 9 | 8 | 1 | 0 | 1 | 0 |
| reduxjs/redux-toolkit | 69820b1eeb | 1352 | 1017 | 1041 | 12 | 2 | 10 | 1 |
| release-it/release-it | 12c6a5923e | 0 | 3 | 3 | 3 | 3 | 0 | 0 |
| remix-run/react-router | be57755bcc | 422 | 185 | 168 | 58 | 42 | 8 | 0 |
| rolldown/tsdown | 9e09997c9c | 53 | 27 | 27 | 1 | 1 | 0 | 0 |
| sequelize/sequelize | 7a3a28f809 | 127 | 120 | 110 | 10 | 1 | 9 | 0 |
| sindresorhus/got | 4167819633 | 19 | 21 | 21 | 5 | 5 | 0 | 0 |
| sindresorhus/ky | 1feef4d077 | 58 | 24 | 39 | 0 | 0 | 0 | 0 |
| slidevjs/slidev | d6246eaf50 | 287 | 216 | 194 | 9 | 10 | 0 | 0 |
| statelyai/xstate | 6abebb41f7 | 0 | 18 | 6 | 18 | 6 | 13 | 6 |
| supabase/supabase-js | 1da566e46d | 211 | 113 | 111 | 10 | 1 | 8 | 0 |
| sveltejs/kit | 023ad0dab3 | 802 | 812 | 782 | 146 | 127 | 12 | 0 |
| sveltejs/language-tools | 2bbd2c077a | 1675 | 1657 | 1647 | 13 | 0 | 8 | 0 |
| tailwindlabs/headlessui | eea57cf46f | 189 | 179 | 178 | 2 | 0 | 2 | 0 |
| tailwindlabs/tailwindcss | 4a74dde2ee | 86 | 78 | 66 | 12 | 0 | 12 | 0 |
| trpc/trpc | cc244082da | 565 | 366 | 365 | 20 | 11 | 9 | 0 |
| unjs/citty | 3e342fe7b3 | 9 | 7 | 7 | 0 | 0 | 0 | 0 |
| unjs/h3 | 238aa8ae9e | 116 | 42 | 42 | 0 | 0 | 0 | 0 |
| unjs/nitro | f247103a3b | 750 | 537 | 537 | 7 | 8 | 0 | 0 |
| unjs/ofetch | 1dbc37fd1c | 13 | 10 | 10 | 0 | 0 | 0 | 0 |
| unjs/unstorage | 5781aae96f | 68 | 2 | 2 | 0 | 0 | 0 | 0 |
| unocss/unocss | f325006f6f | 731 | 342 | 331 | 26 | 15 | 11 | 2 |
| urql-graphql/urql | e8c80b4609 | 138 | 99 | 101 | 1 | 2 | 0 | 0 |
| vercel/swr | 8148ef012f | 114 | 26 | 26 | 1 | 0 | 1 | 0 |
| vitejs/vite | 744c1c3c6a | cannot run | | | | | | |
| vitest-dev/vitest | 6dcac14e55 | 16 | 12 | 12 | 12 | 12 | 0 | 0 |
| vuejs/core | 2f58b13776 | 163 | 139 | 140 | 3 | 2 | 1 | 0 |
| vuejs/pinia | 963a3cf4ec | 75 | 72 | 67 | 6 | 1 | 4 | 0 |
| vuejs/router | 4a7a9514ae | 299 | 38 | 38 | 1 | 1 | 0 | 0 |
| vueuse/vueuse | 84d6a53b04 | 153 | 299 | 108 | 191 | 0 | 191 | 0 |
| webpack-contrib/css-loader | be04ec290e | 198 | 185 | 184 | 2 | 1 | 1 | 1 |
| webpack-contrib/sass-loader | edce2b5c59 | 312 | 9 | 9 | 0 | 0 | 0 | 0 |
| webtorrent/webtorrent | dd9f8ae030 | 79 | 72 | 72 | 0 | 0 | 0 | 0 |
| withastro/starlight | 4958a7d780 | 12 | 25 | 3 | 23 | 0 | 22 | 0 |

## Types before and after `rasp deadcode --fix --allow-remove-files`

`tsc --noEmit` over up to six tsconfig files of each project, before and after the fix. "New" leaves out the messages about names that are now visibly unused (TS6133, TS6192, TS6196, TS6198, TS6199): they appear because the word `export` is gone, and they are what `--fix` is for.

The new messages that remain do not come from code that lost something it uses. ky (1), swr (2), preact signals (1) and redux-toolkit (1): "No inputs were found", because a folder held only files that went; knip calls them unused too, except `mockFs.js` and `nodeGlobals.js` in signals and `check-no-immer-types.mjs` in redux-toolkit, which are among the known differences. nuxt/ui (1): a global name inside node_modules, after files of the docs went that knip also calls unused. In nuxt/ui that includes `docs/content.config.ts` and `docs/server/mcp/`, which modules of Nuxt read by their place: a wrong finding that rasp shares with knip, and a reason to look at the list before `--allow-remove-files`. The one of actions/toolkit was a line cut in two by my script. Without `--allow-remove-files` an earlier build of this branch gave no such message in any of the 49 projects.

| Project | Errors before | Errors after | New | Exports removed | Packages removed | Files removed |
|---|---|---|---|---|---|---|
| TanStack/form | 18 | 18 | 0 | 0 | 0 | 0 |
| TanStack/query | 7 | 7 | 0 | 0 | 0 | 0 |
| TanStack/virtual | 30 | 30 | 0 | 0 | 0 | 0 |
| actions/toolkit | 202 | 201 | 0 | 0 | 2 | 0 |
| antfu-collective/ni | 0 | 0 | 0 | 2 | 0 | 1 |
| antfu-collective/taze | 0 | 0 | 0 | 0 | 0 | 0 |
| antfu/eslint-config | 2 | 2 | 0 | 1 | 0 | 12 |
| documenso/documenso | 31 | 31 | 0 | 684 | 1 | 43 |
| drizzle-team/drizzle-orm | 438 | 432 | 0 | 115 | 50 | 140 |
| electron/forge | 769 | 769 | 0 | 0 | 0 | 0 |
| elysiajs/elysia | 31 | 31 | 0 | 0 | 0 | 0 |
| eslint/eslint | 10 | 10 | 0 | 0 | 0 | 16 |
| excalidraw/excalidraw | 15 | 15 | 0 | 14 | 36 | 4 |
| honojs/hono | 144 | 141 | 0 | 0 | 2 | 12 |
| kysely-org/kysely | 40 | 40 | 0 | 14 | 14 | 4 |
| mobxjs/mobx | 20 | 20 | 0 | 0 | 3 | 12 |
| nestjs/nest | 630 | 627 | 0 | 115 | 32 | 47 |
| nuxt/ui | 1146 | 1089 | 1 | 0 | 11 | 25 |
| octokit/octokit.js | 1 | 1 | 0 | 0 | 1 | 1 |
| octokit/webhooks.js | 4 | 4 | 0 | 2 | 0 | 0 |
| pmndrs/jotai | 0 | 0 | 0 | 1 | 5 | 8 |
| pmndrs/valtio | 1 | 1 | 0 | 7 | 1 | 1 |
| pmndrs/zustand | 0 | 0 | 0 | 0 | 1 | 0 |
| preactjs/signals | 8 | 10 | 1 | 17 | 38 | 13 |
| radix-ui/primitives | 1 | 1 | 0 | 4 | 44 | 0 |
| reduxjs/redux | 1 | 1 | 0 | 1 | 2 | 1 |
| reduxjs/redux-toolkit | 11 | 3 | 1 | 97 | 36 | 45 |
| remix-run/react-router | 46 | 46 | 0 | 62 | 46 | 14 |
| rolldown/tsdown | 71 | 72 | 0 | 5 | 0 | 13 |
| sequelize/sequelize | 1076 | 895 | 0 | 13 | 8 | 49 |
| sindresorhus/ky | 46 | 1 | 1 | 2 | 0 | 21 |
| slidevjs/slidev | 23 | 29 | 0 | 23 | 0 | 105 |
| statelyai/xstate | 99 | 99 | 0 | 0 | 6 | 0 |
| supabase/supabase-js | 8 | 0 | 0 | 63 | 9 | 27 |
| sveltejs/kit | 6 | 6 | 0 | 28 | 21 | 352 |
| tailwindlabs/headlessui | 4 | 8 | 0 | 37 | 15 | 107 |
| trpc/trpc | 61 | 61 | 0 | 94 | 127 | 18 |
| unjs/citty | 0 | 0 | 0 | 5 | 0 | 2 |
| unjs/h3 | 1 | 1 | 0 | 10 | 0 | 32 |
| unjs/nitro | 1040 | 785 | 0 | 38 | 0 | 304 |
| unjs/ofetch | 1 | 1 | 0 | 1 | 0 | 9 |
| unjs/unstorage | 1 | 1 | 0 | 1 | 0 | 1 |
| unocss/unocss | 99 | 99 | 0 | 39 | 0 | 203 |
| urql-graphql/urql | 0 | 3 | 0 | 18 | 51 | 28 |
| vercel/swr | 101 | 52 | 2 | 2 | 4 | 19 |
| vuejs/core | 362 | 358 | 0 | 17 | 13 | 5 |
| vuejs/router | 112 | 112 | 0 | 13 | 7 | 14 |
| vueuse/vueuse | 8 | 13 | 0 | 16 | 0 | 91 |
| webtorrent/webtorrent | 0 | 0 | 0 | 5 | 16 | 48 |

## Faults and fixes

Each fix is one commit with a test that fails without it.

1. `--fix` left broken or changed code: it took the export of `const a = 1, b = 2` away although one name is used, left the export of the other declarations of an overloaded function (TS2383), rewrote `export { }` lists that it had no business with (also inside strings), and turned a module into a script when its last export went.
2. `--fix` also changed what the report did not show: findings hidden by `ignoreIssues` or `--workspace`.
3. `--fix` took the export of a name that a re-export statement or an unused file still names, so the project no longer compiled.
4. Names that a file only passes on under the same name were not reported, and enums were reported as values.
5. A tsconfig was read without the files it extends, and only in the folder of a workspace: `tslib`, `types`, `plugins` and `jsxImportSource` looked unused.
6. Test configurations: vitest `projects`, a shared jest, vitest or bundler configuration that another one imports or passes on, setup files without an extension or joined with `__dirname`, and `@vitest-environment` comments.
7. Packages that a tool knows by a short name: eslint import resolvers, `postcss` in package.json, `@size-limit/*`, `@iconify-json/*`, `@prisma/client`.
8. Custom elements, exports of `.astro` files, `require.resolve` and `import()` types in type arguments were reported although they are used.
9. Commands in `$` templates (zx, execa, bun) were not read, and `declare module 'x'` did not count as a use of x.
10. A name in `ignoreDependencies` and its siblings that is a regular expression without `*` was compared as plain text.
11. `optionalDependencies` were reported.
12. Declaration files that export nothing, or only with `export =`, were reported as unused files, and so were the files that they import.
13. `.vue` files were reported in projects without a vue compiler.
14. Commands and files in package.json that a tool reads: wireit, gitHooks, pre-commit, prisma seed, preconstruct, oclif, msw, electron-builder, `publishConfig`, `typescript.contentMapper`; commands with `--dir`, `-C`, `--prefix`, `--cwd`; scripts inside node_modules; mise.toml of a workspace; vercel.json and netlify.toml without their package.
15. Composite actions under `.github/actions` were not read, and a workflow counted only for the root package.
16. `imports` of package.json with conditions: the files of the other conditions were reported. The same for a `.js` file beside the `.ts` file of an import.
17. An import or a command that names built output (`outDir`, also `"."`, or a `rootDir` above the package) did not reach its source.
18. `pkg/sub` of a workspace whose exports do not name it did not reach `src/sub`.
19. Workspaces that git ignores were not found.
20. Files of a nested project that is no workspace did not count as users of what they import, nor did `link:` and `file:` packages.
21. Folders of pages and components that a vue plugin reads were reported.

## Known differences

- A value that is exported, used only in its own file and named in the type of another used export: rasp reports it, knip does not. Only the word `export` goes, so nothing breaks (most of the 70 exports, documenso above all).
- Duplicates: rasp also counts `export { A, A as B }`; knip counts only `export const B = A` and default exports. radix-ui (230) and nodemailer (46) consist of these. `--fix` never touches them.
- `unresolved`: rasp reports imports of files that a tool makes later (`./$types` of SvelteKit, `./+types/...` of React Router, built output). knip leaves out some of them. `--fix` does not act on them.
- knip sees more files (5116) and types (2027) because it goes into nested packages that are no workspace and into fixtures; rasp takes such a package for a project of its own (documented). In drizzle-orm knip reports the public drivers under `src`, which users import by subpath.
- lit: `test-projects/*` have `files` but no `main` or `exports`; two test inputs are read by path from a test.
- apollo-client: `knip.config.js` is computed with `.concat`, which rasp does not run, so three files that the configuration leaves out are shown.
- trpc, redux-toolkit, unocss, preact signals, zod, chalk, css-loader: one or two files each that are named only in a workflow with a matrix folder, a `execSync` text, an alias object or a webpack fixture.
- xstate: `tslib` and `@tsconfig/svelte` in three svelte examples are unused; knip leaves these examples out.
- axios: knip cannot load `vitest.config.js` there, so it misses what the tests use. vite: its configurations need a built vite, knip then stops, so there is no comparison; the numbers of rasp alone are 713 before and 706 after.

## Choices

- Under `--fix` the export of a name stays when a re-export statement or an unused file still names it, although the report shows it. Taking it away would stop the project from compiling. A second run after the unused files are gone removes it.
- Files of nested projects are read only when their text can reach outside of the project, so that the run does not have to parse every example.
- The word NOTES.md of the brief was left out in favour of this file.

## For others

- `cargo check --no-default-features` does not compile on the base (src/python_lean.rs), as the task says.
- `tests/deadcode_parity.rs::matches_vulture` stops when vulture is not installed; it is not part of the JavaScript side.

## Checks

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `cargo check --all-targets --target x86_64-pc-windows-msvc`: pass, on the branch with the newest train-ci-parts (4773365) merged. origin/main (027838e) did not hold #982 yet.
- `cargo test --workspace --no-fail-fast`: 721 test runs. The first pass had failures in six files outside of this area. `atomic_writes` (my launcher had switched a signal off) and `sql_crash::a_helper_works_with_the_threads_it_can_start` (reason not found, perhaps the load) pass when run again alone; `fmt_js_unformatted` and `ruff_parity` pass with the pinned Prettier 3.10.3 and ruff 0.17.7. Three tests still fail here, and they fail with the unchanged base too: `grep_parity::sorting_threads_and_stdin`, `oxlint_parity::help` and `help_short`.
- All tests of the area pass, `deadcode_parity` with knip 6.56.2 and vulture 2.16.
- Each new test fails without its fix: all 21 commits were built one after another, and every new test turned from failing to passing exactly at its own commit.
- The new tests ran 240 times with ten processes at once on four cores (load 35) without a failure.
- As a user that is not root, every test file that takes a permission away was run once more, with the tool cache of root copied for that user. These pass: `honest_files`, `ruby_built_in`, `daemon`, `sql_dialects`, `fmt_unchecked`, `scoped_files`, `hostile_trees`, `java_closed_files`, `audit_fix`, `ci_linters`, `clang_tidy_sources`, `dart_parity`, `dart_projects`, `rust_parity`, `sql_safety`, `unsaved_fixes` and the two files with the new tests. Five tests fail for that user because of this container, and pass as root: `ci_import::a_build_folder_that_is_already_there_does_not_fail_the_job` and three of `watch` find no cargo (it is installed under /root), and `hard_links::every_later_run_names_a_kept_copy_of_an_old_text` finds no CA certificates for lychee.
- `scripts/bench.py count`: no command above 0.0%, binary 0.2% larger. It was counted with development builds, not release builds, for lack of time, and with the branch as it was before the merge of train-ci-parts. **`rasp deadcode` is not among the commands of the benchmark, and it does need more**: 333 to 588 million instructions in redux, whose examples are nested projects that are now read, and in a build shortly before the last one 365 to 426 million in zustand and 155 to 165 million in citty. This is the price of reading the files that decide whether something is used.

## What could not be tried

- The builds of the projects themselves (bundlers, tests) were not run after `--fix`; the type check stands in for them. Projects without tsconfig files, or with a type check that is broken from the start, are covered less.
- 16 more projects were cloned but not compared, for lack of disk and time: TanStack router and table, chakra-ui, workers-sdk, directus, formbricks, lobe-ui, mantine, prettier, shadcn-ui, solid, svelte, tldraw, typescript-eslint, knip itself and astro.
- macOS and Windows: only `cargo check` for Windows. The two C dependencies that need the assembler of Microsoft were built with stand-ins, which a check does not link.

FIX READY 039dbe6c084f4dfdf75c8edeee695de9a5e8cfcf
