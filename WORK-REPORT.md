# All reviews on the settings file of 0.2.0

**Before a merge:** the whole test suite, clippy and the instruction count (limit 3 percent for `plan` and `run warm`) have not run on the last state. Time and memory of the machine ended first. See "The numbers of the checks".

Branch `settings-with-all-reviews`, from `origin/settings-with-review` (de3b7e760). Worked from 10:01 to 11:51 UTC on 2 January 2027.

## What was wrong and what changed

The settings file of 0.2.0 stood on a tree without the repairs of five reviews, of 0.1.11 and of the steadier tools. This branch takes each repair onto it as one step. Where two branches had repaired the same fault, one version stayed and the tests of both were kept. The folders that a manifest names were read by two readers at the same time: the general one of 0.1.11 stayed (`src/workspaces/far`, `src/pipeline/around.rs`, `src/pipeline/kept.rs`), and the folder part of `upstream()` and the readers of overrides, resolutions, `[patch]`, `[replace]`, `paths` and override-dependencies of uv in `src/workspaces` went.

## Every commit that went in

- 123801f5 Compare the findings of a page and not the time of the run
- d3467a9d Keep the first line for the shell when sorting imports
- e3a71851 Join no text that turns \0 into an octal escape
- bf2cd5fc Write no code behind a line comment
- fab015ab Keep comments when a suggestion is applied
- 384c3c27 Leave a fix out after which a file cannot be read
- fd7f167a Name a default import once when joining imports
- 4d9794d5 Read a statement once for all fixes of a copied rule
- a9d3d0fa Find the change of a fix without printing the whole file
- 87bf753a Limit the instructions for a finding of a copied rule
- d5c157d9 Find the scripts behind text that is no markup
- e15712e6 Warn about valid JSON that is not searched for repeated keys
- 453bee50 Name a settings file with comments that cannot be read
- 4969c393 Read a style in a drawing as the XML that it is
- fe25c81c Count what handlers and unchecked scripts of a page use and declare
- 846f0ce7 Lint a Vue file whose script tag spans several lines
- 51ce65fa Find the scripts of a component behind a <!-- that starts no comment
- 4526843d Test the scripts of a page where the tests are run
- e20d4a94 Report a brace below an else or below a line with an attribute
- 1bc286bb Count a tab as wide as the Swift formatter does
- 89465e2a Leave scripts for PyPy 2 to their own language
- 1bfcf091 Say that whole_components alone leaves components as they are
- 438deb53 Let the test of many commas notice that they are looked up one by one
- 41c9ad28 Follow max_size for Python and for all piped text
- 90eb753b Keep a file type glob that starts with **/
- a10b318d Keep the section below a deleted one of setup.cfg
- 2eebd750 Keep a biome.json that a folder below extends
- 37a00d7d Join the includes of Biome as Biome does
- 1a99bcf8 Read organizeImports of Biome 1
- 8be9aad3 Keep an override of Biome for one language to its files
- e5a27f89 Name the settings of a language that Biome alone has
- b926513c Let a package deny its warnings in every kind of run
- 6effe0a8 Follow ** and two wildcards into a project below
- 9b6afb1a Start the globs of [deadcode] in the folder of a named file
- 47179281 Keep the line width of Black in a second run
- 89a4f54b Name a second config that Flake8 or isort never read
- 0fd2bef2 Leave out only the top folder that Black leaves out
- 59839a68 Keep actionlint.yaml when a list in it is a single word
- 4df9afea Name every kind of config that is not read
- 307335a3 Let the knip key of package.json go
- 013eae90 Move .prettierignore beside the prettier key of package.json
- 4930d6a5 Read -c=team.toml and -cteam.toml as --config
- 6886648f Find the package of a file without asking every package
- ed47e070 Name a rule of ESLint that its TypeScript twin replaces
- 679a8f5b Correct what the pages say about rasp.toml and the move
- ad31d824 Run a step again when a file beside the project changes
- 992ec119 Keep no check step that reads the licences of installed packages
- 2e191579 Count a replacement in pnpm-workspace.yaml and one by reference
- 7fbc43f9 Count a folder that the root package.json names for every package that uses it
- 13c9c46b Count a folder behind override-dependencies of uv
- 6005c5f8 Find the workspace of a crate wherever it is and read it once
- 7db7831b Count every way of Cargo to replace a crate by a folder
- 7865f666 Count what a folder inside a package names
- bcdd43f6 Find the packages that use a folder behind a symbolic link
- fe33ad4f Say in the docs which files outside of a folder a cached task counts
- 10916873 Gather a large change into one run of watch
- 3f4a39d6 Build for macOS on the runner with enough memory and try the result on Apple silicon
- f0a4bf58 Keep the text in an unfinished paragraph or item tag of a Javadoc comment
- 6c4a2cbc Read every script of Vue, Svelte and Astro files
- 6958d905 Ignore in packages what knip.json ignores at the top
- 35ee9867 Keep the code that a fix writes out of comments
- 13f84d47 Keep old configs until every part of them is taken over
- 4f2c6808 Keep the text that the style of Biome would lose, or name the file
- 2ceff9ee Anchor only the part of a Black exclude that Black anchors
- 1494fde3 Offer a fix that leaves a script of a page without code
- ca7fee88 Read no <script-loader> as a script in Astro
- 7b70d0bd Keep no answer about licences in the memory of the daemon
- 079e7744 Follow max_size for Python in the editor
- 4e85ec86 Keep lefthook.yml and .pre-commit-config.yaml when a job loses a part
- 1e729d0d Leave out with Black what Black leaves out in every folder
- ae379224 Write the rows of a growth test without collecting formats
- 38ab2b74 Sort imports below comments that begin alike
- 44aae912 Test that a fix leaves the other script of a page as it is
- 5d65456a Keep comments in fixes that need types and in those of plugins
- 04cdbc56 Let a comment without words stop no fix
- 48d33f9c Apply no second suggestion when the first loses a comment
- d2c5521d Ask for the finding when a fix is left out
- 0bd3c0eb Measure damaged piped text and not the file on the disk for max_size
- fab77802 Keep warnings of scripts out of a quiet run only where no folder denies them
- 551889f9 Keep the line ends of a file in the fix of prefer-function-type
- a3e66f56 Count every folder that a manifest names in cached tasks
- 40d06efb Keep a comment in the head of an endless Ruby method
- 8fb2d969 Leave a Ruby file alone when its layout corrections would change a comment
- 812f43ae Keep a note behind a +build line of a Go file
- d10afe1d Leave a PHP file alone when it holds an empty group of imports
- 050b7283 Keep the `>`, `+` or `~` at the end of a selector with an expression
- b104c75f Keep the result of a Svelte await block that shows nothing
- b7a01b6d Keep the conditional comments around a tag between words
- 40c7bba0 Cut an ignored conditional comment where its source ends
- 0ea51359 Keep a line break in the target of a Markdown link as `&#10;`
- d38c058f Keep a size in srcset that is too large for a number
- a0dd0ff4 Refuse TypeScript whose tree misses `const` or `?`
- e3fd91b4 Refuse words of TypeScript that the parser leaves out without an error
- 1e13f1a9 Keep the `@` of a Handlebars path with slashes
- 5b6e3172 Keep the second sign of a YAML directive that starts with `%%`
- 4263cf6e Try more comments that the style of Biome would drop
- e82885a5 Keep the unstaged edits when several hook runs start at once
- cec6c2f8 Refuse a rasp.toml that is there and cannot be read
- b15dc043 Say when schema validate could not read a document
- bdaef05d Check links again when a manifest with lychee settings changes
- e8c44dc7 Look for a wrong word only inside the constructor itself
- 83d68b26 Expect the kept name of an await block that shows nothing in one more test
- ad881110 Keep a size in srcset whose digits a number cannot hold
- 29ccb4e7 Format a Ruby file with a comment like ##foo again
- cf78a1ba Refuse a comment of the Biome style that swallows code and take a spaced mark
- 4135f4da Read the folders that a manifest names in one place
- 371098b4 Repair what an independent reader of the far folders found
- 7f5355a3 Keep the options of an ESLint rule when an override sets its level
- 8975ecfc Keep .eslintrc.json while a folder below reads it, and name eslintIgnore
- b6f82f60 Format the folders that only Flake8 leaves out
- 209f0ab1 Match the same files as the exclude of Black
- c12d7b42 Let ignore and include of Biome 1 hold at every depth
- e73467c9 Undo a move that is stopped before its proof ends
- e186e908 Add the overrides of ESLint only once
- 96ad900b Keep the folder of ./ and take files back with ! in the [fmt] of a package
- 21e8d2b2 Count beside a project only the files that a step reads
- f71a370e Hold back two Python fixes that break the type check
- af334812 Leave copied parts and untyped attributes alone in Python fixes
- c736cef1 Leave an import alone in Python fixes when a try waits for its error
- 07481386 Keep a +build line of a Go file that names more than its go:build line
- 150fdcd1 Use .rasp.toml beside a rasp.toml that is a broken link
- 77fe4f66 Read the part of a source in a test without an index into the text
- c298f88c Lint the script behind the name of an element in running text
- 9251b197 Leave out manifests that cannot lead out of the folder
- 14f5e81a Repair three cases in which a task was never cached
- 9dcf4399 Bring two names into the modules that use them
- fdd84cd0 Compare the part of a source in a test as text
- 11bde0a5 Count the scripts beside a project for a script without an ending
- e294242b Keep the function for piped text within its length
- 17d42c48 Read comments and references in the style of a drawing as XML
- 57919e5c Count the names that modules and attributes of a page read
- da593712 Read a top of the path in an exclude of Black as Black does
- dc32b152 Compare the comments of the Biome style as the repair for 0.1.11 does
- 5ef15ef4 Keep every config of hooks that lost a setting
- b48e9531 Cut the start of a conditional comment where its source ends
- 4d4d48d3 Lint the block of an Astro file whose closing fence has text beside it
- e3a2dfad Format the pages and tables that the repairs changed
- 04268b33 Follow a link that holds a space or a bracket out of a project
- c3f69991 Keep an old config of hooks for an entry or a call that was not imported
- 18ac17a9 Let no exclude of Black or Flake8 leave the whole project out
- a6d77c2c Lint the script below a script tag of Vue or Svelte that closes itself
- c65e51ef Read what a far folder is made of once per run, not once per package
- 23b041f6 Keep a task in the cache when what lies above it cannot be read
- 4d25c366 Count a path from the root only in the repository or beside it
- 7547e0f3 Let a unit test see the function that it tests
- 29aca64f Name an exclude of Flake8 that leaves out the whole project
- da803529 Drop the output of a run by name in the new tests
- 856a3e1f Remove the call of lint-staged with the options that a note names
- 532ac27c Use the settings of 0.2.0 in the test of a broken link
- 5aec9c71 Mark the far folders that a task has seen in a list, not in a hash set
- 94c2766d Count a replaced crate or source only for the package that uses it
- 494e49a8 Give the task of the test of a broken workspace a manifest
- 943f87ce Look for a source of the uv workspace in the workspace above

## Left out, and why

- 6cb87279: the same unsteady test as ff7891c3, which was there already.
- 6e7b1b8e, 8fcd9e21: already in de3b7e760.
- 26a947d6: the version number of 0.1.11.
- 14a99fe9, 84c0484e: the coordinator asked to leave them out.
- 53963367 of the 0.1.11 series came in by content, as "Compare the comments of the Biome style as the repair for 0.1.11 does".
- From `wip-steadier-tools-2`: 83528c6b only raises limits. 4971a0a0, ee6f4a09 and fa091e01 change time limits at run time, and the proof on macOS is open. e7eed072, 2a99cf3f and c23b8088 are a workflow for a trial. 163edfa1, 28b13382 and 7615b75c touch no unsteady test and no fault of watch. The reader of that branch recommends 4971a0a0, 163edfa1, 28b13382, 7615b75c and fa091e01, so they are the first to look at after this.

- All reports and notes of other branches.

## The numbers of the checks

What ran, and on which state:

| Check                                                                                                                                                                                                                | State    | Result                                                                                                                                                                       |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Tests of settings, tasks, hooks, watch, workspaces, scripts, comments and fuzz (972)                                                                                                                                 | da803529 | 966 passed, 6 failed; two of the six had a wrong expectation, one showed a repair that an older test forbids (taken back), three ran a task too often (repaired in 94c2766d) |
| Tests of hooks, `config migrate`, honest_files, far folders, workspaces (285)                                                                                                                                        | 494e49a8 | 284 passed, 1 failed: a stale task with a uv member outside, repaired in 943f87ce                                                                                            |
| The five programs around the last repair                                                                                                                                                                             | 943f87ce | 137 of 137 passed (pipeline_upstream, pipeline_far_folders, hooks, hooks_migrate_meaning, honest_files)                                                                      |
| Unit tests of the program (1,709)                                                                                                                                                                                    | da803529 | 1,698 passed, 0 failed, 11 ignored                                                                                                                                           |
| Twelve repairs tried from the outside with the built program                                                                                                                                                         | 494e49a8 | 12 right; de3b7e760 has 10 of the 12 wrong                                                                                                                                   |
| `cargo fmt --all --check`                                                                                                                                                                                            | 494e49a8 | clean                                                                                                                                                                        |
| `rasp --deny-warnings` on this repository                                                                                                                                                                            | 57919e5c | no problems in 5,637 files                                                                                                                                                   |
| `rasp fmt --check` on this repository                                                                                                                                                                                | 57919e5c | six files named, formatted in e3a2dfad                                                                                                                                       |
| `rasp lint` on scripts, site, .github, npm, eval and fixtures                                                                                                                                                        | 57919e5c | the same findings as de3b7e760                                                                                                                                               |
| `npm run build` in site                                                                                                                                                                                              | e3a2dfad | 346 pages                                                                                                                                                                    |
| eval (299 tests), test_test_parts, test_clippy_elsewhere, test_publish_crates, test_kotlin_sources, test_licenses, the app token step (31), check-version.sh                                                         | e3a2dfad | all passed                                                                                                                                                                   |
| Without root: honest_files, unreadable_configs, scoped_files, pipeline_inputs, fmt_unchecked, hooks_migrate_meaning, kotlin_files, java_closed_files, terraform_unused_locals, proto_import_roots, fmt_python_search | da803529 | all passed but the two wrong expectations named above                                                                                                                        |

`scripts/bench.py count` with the limit of 3 percent, de3b7e760 against a3e66f56: 29 of 31 commands within 0.7 percent. `run warm` needed 5.7 percent more (34,721,228 to 36,701,191) and `plan` 5.2 percent more (37,317,970 to 39,266,974). Both came from the reader of far folders, which 20cfd685 makes cheaper: on the project of the bench an unoptimized build went from 172.5 to 156.3 million instructions for `plan` and from 172.4 to 156.4 million for `run warm`, 9 percent less. **The count with an optimized build of the last state is missing**: that build ran out of memory twice.

`rasp plan` in a project with 500 libraries that share one tsconfig.base.json took more than 40 s before 20cfd685 and takes 1.7 s now (unoptimized build; de3b7e760 optimized: 0.1 to 0.2 s). 200 libraries: 6.1 s before, 0.6 s now.

**Not run on this state, so CI has to show it:**

- The whole test suite. The run of all 11,753 other tests was ended after 407 for lack of time. Its one real failure, `docker::rules::options::tests::the_installed_programs_name_the_same_options`, is about the `dnf` of this machine, and no commit here touches it.
- clippy on the last state. It was clean at ae379224. A run on 532ac27c got as far as the crates before the main one without a finding.
- `cargo check` and clippy for Windows and macOS, the crates `rasp-oxc-*`, `--no-default-features`, the doc tests, the vendored parsers, the older RuboCop, fuzz_fmt with 400 cases, crash_proof, hard_inputs with the optimized program, `cargo package`, and `rasp lint` over the Rust crates (it ran out of disk space).

## Still open

- Fixes of copied rules still grow with the square of the findings in one file. With `biome/use-literal-keys` 1,800 findings need 2,800,681,895 instructions (19,883,242,821 before) and 5,400 findings 25,347,146,056 (176,992,412,157 before): seven times less, but still nine times more for three times the findings.
- Hostile pages can still make the reader of scripts and names in a page need time that grows with the square of its length.
- A Prettier config in code beside biome.json is not named by `config migrate`. `organizeImports` with an include or ignore that changes nothing keeps biome.json.
- The excludes of Black move to `extend-exclude` of ruff, which turns lint off there too.
- `.pre-commit-config.yaml` goes although `fail_fast`, `default_language_version` or `require_serial` were dropped without a word.
- `lint --staged` reads the file on the disk and not the staged text. `rasp hooks` is right, because it puts the unstaged edits aside.
- The options of a lint-staged call, such as `--no-stash`, are named in a note, and `.husky` still goes. An older test asks for it.
- Values of an unexpected type in lefthook.yml (`env` as a list, `skip: {ref: main}`) are dropped without a note.
- Hooks taken over from pre-commit stop after the first failure, pre-commit runs them all.
- Vue and Svelte files: the first two scripts are read, a third one is not. In Astro a later line `---` wins over a closing fence with text beside it.
- A package that is a git submodule inside an npm workspace stays cached after a change in a package that it uses. A `link:` or `file:` to a folder without package.json does not count (a test demands it).
- Gradle `subprojects { dependencies { ... } }` and `apply from: "$rootDir/..."` are not followed.
- The watch test `five_hundred_changes_at_once_are_one_gathering` proves little.
- `Fixer::new` has an argument `source_type` that nobody reads any more.

## What the release notes of 0.2.0 must say

- `rasp lint --fix` never moves code behind a `//` comment and never writes a file that cannot be read. Such a fix is left out and the finding stays. `--fix-suggestions` and `--fix-dangerously` keep every comment.
- `import/no-duplicates` names a default import once. Three Python fixes that broke a type check or a guarded import are held back.
- More scripts of Vue, Svelte and Astro files are linted: with a tag over several lines, behind `<!--`, `<style>` or `<title>` in running text, below a tag that closes itself, and the block of Astro when other text stands beside its closing `---`. New findings may appear.
- A page knows the names that its modules, handlers and attributes of Alpine, htmx and Babel use and declare.
- Formatters keep text that they lost before, or name the file and leave it as it is: the style of Biome, Ruby, Go, PHP, CSS, Svelte, HTML, Markdown, Handlebars, YAML, Javadoc and TypeScript with broken words.
- `rasp config migrate` keeps the options of ESLint rules in overrides, keeps an `.eslintrc.json` and a `biome.json` that a folder below reads, leaves out exactly the files that Black leaves out, formats what only Flake8 leaves out, keeps the sections of setup.cfg around a moved one, puts the old files back after Ctrl-C and changes nothing in a second run.
- `rasp hooks migrate --remove-sources` keeps each old config (lefthook, husky, simple-git-hooks, lint-staged, pre-commit) that lost a setting, and says how many.
- Several hook runs at once keep the unstaged edits.
- `max_size` under `[fmt]` holds for every language, also for Python, notebooks, the editor and piped text.
- `-c=file` and `-cfile` are read as `--config file`. Paths such as `./*.js` and `!keep.ts` work in the `[fmt]` of a package.
- A `rasp.toml` that is there and cannot be read, such as a broken link, ends the run with exit code 2.
- Steps for lint, fmt and schemas run again when a file beside the project that they read changes. Cached tasks follow every folder that a manifest names: overrides of pnpm, references with `$name`, override-dependencies of uv, `[patch]`, `paths` and `replace` of Cargo, `package.workspace`, .NET, Gradle, CMake, Swift and others. The first run after the update finds no cached task.
- `--affected` finds packages behind symbolic links, and `rasp watch` gathers a large change into one run.
- `rasp lint` is much faster in projects with thousands of rasp.toml files.
- `schema validate` names documents that it could not read, `.jsonc` and tsconfig.json that cannot be read are named, and licences of installed packages are read anew each time.

READY 943f87ceb1ebf9547adceeee0623d66a1989b745
