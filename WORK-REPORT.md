# Fuzzing every parser and formatter (FUZ)

Branch `fuzz-all`, from `main` at `ca7944c` (it holds #982, #1007 and #1017).

## What was done

Real files of 413 published packages were changed by grammar (blocks, lines and tokens taken out, doubled, swapped, moved between files, comments and odd characters put between tokens) and by bytes, and given to the program itself:

| Run | Amount | What was compared |
| --- | --- | --- |
| `rasp fmt`, 32 languages | about 3,100,000 changed files | exit code, panic, stack, time, a second run with another number of threads, letters and digits that are lost or new |
| `rasp lint`, 24 languages | 171,240 changed files | the same result with 1 and with 2, 5 or 9 threads, then `lint --fix`, whether the fixed file still parses, a second `lint --fix` |
| `rasp fmt --range-start --range-end`, 28 languages | about 18,000 changed files with chance offsets | exit code, time, letters and digits that are lost or new |
| Settings, 32 kinds of files | about 58,000 runs of `fmt --check`, `lint`, `check`, `deadcode`, `i18n check`, `graphs`, `envs`, `migrate` | exit code, panic, stack, time, a run that says nothing about settings it cannot read |
| Growth | about 130 rounds over all languages | time for one construct repeated n and 2n times |
| Nesting | about 60 shapes, from 400 to 100,000 levels, for `fmt`, `lint`, `check`, `deadcode` and `i18n check` | the stack |
| `tests/fuzz_fmt.rs`, 32 targets and the settings | a minute or more each with new seeds | what the test checks |
| `rasp-rustfmt` `tests/fuzz.rs` | 33,312 cases from 6,020 files | what the test checks |
| `rasp-cfamily` `tests/broken_code.rs` | 8,000 cases from 1,500 files | what the test checks |
| `rasp-infra` example `fuzz` | 3,400 cases, all six kinds | what the example checks |
| `rasp-dart` example `fuzz` | 6,633 cases from 1,200 files | what the example checks |

## Before and after

"Before" is `c1f7ce4`, "after" is this branch. 100,000 levels unless the row says something else.

| Command | Input | Before | After |
| --- | --- | --- | --- |
| `lint` | `((((` in one script beside a sound one | stack overflow, no finding for any file | the script is named as not checked, the others are checked, exit code 2 |
| `lint` | one expression `a + a + ...` | stack overflow | the same |
| `fmt --check` | `biome.json` with `[[[[` | 9.5 s, then an error | "nested more than 500 levels deep" in 0.08 s |
| `deadcode` | `tsconfig.json` with `[[[[` | stack overflow | the file is named, exit code 2 |
| `deadcode` | `a ? b : a ? b : ...` | stack overflow | the file is named, exit code 2 |
| `deadcode` | 45,000 times `a + ` | stack overflow | the script is read |
| `lint` | 9,000 times `else if (a) { b, c; }` | stack overflow | the script is named, exit code 2 |
| `lint` | 1,100 to 6,000 times the same | checked | the script is named, exit code 2 (see fault 9) |
| `i18n check` | `((((` | stack overflow | the keys are read from the text, as for every script that does not parse |
| `i18n check` | 6,000 times `a ? b :` | stack overflow | the same |
| `fmt --check` | Markdown, 50,000 times `> - ` without text | stack overflow | "nested more than 1000 levels deep" |
| `fmt` | Sass, `font: { family: b; } !important;` | `!important` is deleted | kept |
| `fmt --check` | Sass, `a{b:` and 24 times `(a ` | 5.8 s, twice as long for each further bracket | "this bracket is never closed" in 0.02 s |
| `fmt --check` | C, 60,000 lines of `// a` | 45 s, four times as long for twice the lines | 0.13 s |
| `lint --fix` | Ruby, `a do # note` with the parameters on the next line | the comment is deleted | the block stays as written |
| `fmt --range 4-4` | Go, `import` of `"fmt"` and `"errors"` | `"errors"` is written twice, the file does not compile | sorted, each once |
| `fmt --range 1-3` | C and C++, unsorted `#include` | one `#include` is written twice | sorted, each once |

## Faults and fixes

One commit each, in this order:

1. **Deep nesting ended the whole run.** The readers of JSON settings (`tsconfig.json`, `knip.json`, `bun.lock`, `biome.json`, schemas and others) and the parsers of `lint`, `deadcode` and `i18n` went down with the stack, and with them the results of all other files. The readers now stop at 500 levels, the scripts at the limit that `rasp fmt` has. Tests: `tests/nested_files.rs` and `src/deep_json.rs`.
2. **Ruby corrections deleted comments.** Only some cops looked for comments before a correction. Now each correction of a cop that is not about comments is left out when a comment would go. The finding stays. RuboCop has the same fault, so `DIVERGENCES.md` names the difference. Tests: `keep_code.txt`, `keep_code_corrected.txt`.
3. **`!important` behind nested Sass properties was deleted.** Test: `tests/fmt_scss_variable_important.rs`.
4. **CSS, Sass and Less that end within many open brackets took twice as long for each bracket.** The parser reads the rest again for each bracket. More than 16 brackets that are never closed are now refused before. Test: `unclosed_brackets_of_styles_are_named_at_once` in `tests/fmt_growth.rs`.
5. **Many lines of `//` in C and C++ took quadratic time**, in three places. Test: `many_lines_of_c_comments_format_in_linear_time` in `tests/fmt_growth.rs`.
6. **Twelve languages and all settings had no fuzz target.** Objective-C, GraphQL, MDX, JSON5, Go, Rust, Swift, Dart, Terraform, Protobuf, PHP and Ruby have one now in `tests/fuzz_fmt.rs`, with a small seed each, and the test `settings` breaks 15 kinds of settings files.
7. **Markdown with 50,000 markers without text ended the run**, because the guard counted only markers with text behind them. Test: `src/fmt/depth/tests.rs`.
8. **`rasp fmt --range` wrote an import twice.** The search for the lines to change checked that formatting the result gives the formatted file. Formatters that delete equal imports (gofmt, clang-format, swift-format) hide a line that was written twice. Such a result is now refused, and the range grows. Test: `a_range_never_changes_what_the_file_means` in `tests/fmt_range.rs`.
9. **Very long chains of operators ended `lint`, `deadcode` and `i18n`.** A chain such as `a + a + ...` or `else if` is one level for each part.
   - In the release build `deadcode` went down between 12,000 and 45,000 parts, `lint` between 6,000 and 30,000, `i18n check` between 6,000 (or fewer, `a ? b :`) and 100,000, all depending on the operator. A build with other settings goes down earlier (`else if` in `lint` below 3,000 without LTO, a debug build below 2,000).
   - `deadcode` and `i18n` now read a script that may be that deep on the 64 MB stack that `rasp fmt` already uses, and name one with a chain of more than 50,000.
   - `lint` names a script with a chain of more than 12,000 operators, or one that is deeper than 1,000 levels in any other way, which is the limit of `rasp fmt`. **This is a choice with a price:** a script with 1,000 to 6,000 `else if` in one chain, or 12,000 to 20,000 `+`, was checked before by the release build and is now named instead, with exit code 2. The stack that a level needs depends on the platform and on the build, so the safe limit was taken.
   - A script is scanned only when quick counts say that it could be that deep. These counts are an estimate: they cover the 24 shapes below, not every shape that one could invent.
   - None of 18,508 scripts of real packages was refused.
   - Release build, 24 shapes (`a+`, `'a, b;'+`, `a(b, c)||`, `a?b:`, `a=>`, `a:`, `A<`, `a**`, `new`, `else if(a){b,c;}`, `.a(b, c)`, `as A` and others), nine lengths from 2,000 to 100,000, three commands: no crash in 648 runs.

   Tests: `tests/nested_files.rs`, `src/fmt/depth/tests.rs`.

## Known differences and limits, not changed

Results that look like a fault and are not, because the official tool does the same:

- Python: 10 changed files settle only in the second run, all with `# fmt: off` within brackets or `with` and an empty string or a tuple in parentheses. ruff 0.17.7 itself does the same.
- Duplicate imports go away (gofmt, clang-format, swift-format); rustfmt drops an empty `use a::{}` and writes `extern "C"` for `extern`; Terraform rewrites quoted types; gofmt makes `// +build` equal to `//go:build`; clang-format repairs the comment behind the end of a namespace.
- `# fmt: off` between an item and its comma, `t"{b#` and similar only stop a debug build of ruff's formatter.

Slow or refused only for input that nobody writes, left as it is:

- 60,000 casts `<A><A>...` in TypeScript, and 900 nested `declare module "a" {`, still end `lint` and `fmt` with a stack overflow. The second does not compile.
- TypeScript, 22 nested `a extends (infer b ...`: 3.3 s, doubling with each level (oxc parser).
- CSS with a syntax error within more than 20 levels of closed brackets: doubling with each level (oxc-css-parser).
- PHP with 8,000 blocks `?> text <?php` in one file: 11 s, 1,000 blocks 0.25 s (mago).
- C: 4,000 times `public:,` 16 s; 400 nested `?:` 6.5 s; `rational_horner1_20.hpp` of Boost 7 s, where clang-format 18 needs 5.7 s.
- Dart: nine times `. streamWithError = Stream<void>.error(Exception())` in one expression 0.7 s, more of them reach the time limit. `PARITY.md` of the crate names this.
- Markdown with 50 kB of `[^a]: `, `> ` or `[a](`, MDX with 50 kB of `[`, YAML with very deep flow maps, 200 kB of `;` in TypeScript: more than linear, seconds.
- `deadcode` with 6,000 dependencies in one `package.json`: 1.8 s.
- Sass with a comment between a module and its member, `@include a/* */.b` (not valid), does not settle; the file is left unchanged with a warning.
- `lint --fix` on 4 of the changed scripts fixes more in a second run, because oxlint makes one pass.
- Sass `@include l./**/g{}` (not valid) stops a debug build at an assertion; the release build moves the comment in front of the block.
- Astro: junk behind the name of a closing tag, such as `</p x>`, is dropped.
- SQL that no dialect reads takes about 1 s for the first file, because each dialect is loaded once. More files add little.

## For others

- `src/deadcode`: `rasp deadcode` in a project with a `package.json` of 6,000 dependencies takes 1.8 s; the time grows with the square.
- `.editorconfig` with tens of thousands of sections makes `rasp fmt --check` slow; real ones have some dozens.

## Checks

On Linux with 4 cores, as root unless a line says something else.

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `cargo check --no-default-features`: clean.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`: clean. No Microsoft C compiler is here, so a stand-in took the place of `clang-cl` and `llvm-lib`; the C parts were not compiled for Windows.
- Tests of the whole workspace. `cargo test --workspace` takes longer than one command may run here, so it was built with `cargo test --workspace --no-run` and each test file was run by itself, with the official tools in the versions of `.github/actions/parity-tools` where they could be installed. All pass but four tests, each because of the tool that was installed here:
  - `grep_parity`: `errors_and_special_modes` and `patterns_and_matching_modes`. The ripgrep here was built without PCRE2.
  - `oxlint_parity`: `help` and `help_short`. The npm package of oxlint prints its usage line without a name.
- After that run only the quick counts of fault 9 changed (one function group in `src/fmt/depth.rs`). 589 of the test files, the unit tests and the other crates ran again on the last code, with the same result. The files for Ruby, SQL, Protobuf, PHP, Swift, C, Rust and Python linters, `watch` and `grep_parity` did not run again.
- Tests that take a permission away, as a user that is not root: `honest_files` 26, `fmt_unchecked` 23, `ci_unchecked` 17, `mcp_unread` 5, `proto_bare_system` 7, `scoped_files` 5, `left_files_fail` 51, `hostile_trees` 4, `cache_clean_together` 8, `lint_locked_folder` 2, `unchecked_files` 37, `ci_linters` 19, `daemon` 32, `nested_files` 6, `fmt_range` 17 and `buf_folders` 12 of `rasp-infra`, all passed on the last code.
- `watch` as that user: two tests fail because the user has no `cargo`; as root all pass.
- Each new test 30 times with 8 processes on 4 cores: 30 of 30. `tests/nested_files.rs` again on the last code: 30 of 30.
- `scripts/bench.py count --limit 3`, built as in "No command gets slower", the changes of this branch on top of `0f78158` against `0f78158` itself (#1017 came later and is in neither): the largest rise is 0.2% (`lint warm`), the binary grows by 0.0%.
- The same measure on samples that `bench.py` does not have. The highest values are close to the limit, because the scripts of these packages are small to check and long to count:

| Command | Sample | Change |
| --- | --- | --- |
| `lint` | `@astrojs/starlight`, one third is icon data | +2.9% |
| `lint` | 150 files from `dist` folders | +2.7% |
| `lint` | 250 other scripts | +1.6% |
| `deadcode` | `@astrojs/starlight` | +2.0% |
| `i18n check` | `@astrojs/starlight` | +0.3% |
| `fmt --check` | Sass | +0.6% |
| `fmt --check` | C | -1.1% |
| `fmt --check`, `lint` | Ruby | +0.2% |

- `lint`, `deadcode` and `i18n check` on 133 npm packages, and `lint` on 18,508 scripts in one run (71,663 findings): the same findings with `0f78158` and with the last code, and no script refused.

## What could not be tried

- Runs on macOS and Windows. The Windows target was only type-checked.
- Swift, Go, Rust, PHP and Dart files after `fmt` were not compiled; they were compared by letters and digits, and `rasp fmt` compares the tokens itself.
- Projects came from package registries, not from their repositories, because only the repository of rasp can be reached here. So there are versions below and no commits.
- Java and Kotlin, as asked.
- The branch `wip-fuzz-all` could not be deleted: the server refused it with 403. It points at the same work as `fuzz-all` and can go.

## Projects

- npm (133): @angular/cdk 22.3.5, @angular/core 22.3.4, @angular/material 22.3.5, @astrojs/mdx 8.2.1, @astrojs/react 7.1.11, @astrojs/starlight 0.43.4, @blueprintjs/core 6.25.1, @capacitor/ios 9.2.1, @carbon/styles 1.122.0, @chakra-ui/react 3.38.0, @coreui/coreui 5.10.0, @docusaurus/core 3.10.2, @docusaurus/theme-classic 3.10.2, @fluentui/react 8.125.11, @fortawesome/fontawesome-free 7.3.1, @graphql-tools/schema 11.0.11, @iconify/svelte 5.2.5, @ionic/angular 9.1.2, @ionic/core 9.1.2, @material/web 2.5.0, @mdx-js/mdx 3.1.1, @mui/material 9.6.0, @nuxt/ui 4.13.3, @octokit/graphql-schema 16.0.0, @openzeppelin/contracts 5.6.1, @primer/css 22.3.5, @prisma/client 7.10.1, @react-native-community/cli 21.1.2, @salesforce-ux/design-system 2.264.3, @shopify/hydrogen 2026.10.5, @shopify/polaris 13.9.5, @skeletonlabs/skeleton 5.0.7, @smui/button 9.0.6, @storybook/blocks 8.6.14, @storybook/svelte 11.1.0, @sveltejs/kit 3.7.0, @tabler/core 1.8.6, @types/node 26.6.12, @types/react 19.3.4, @wordpress/block-library 12.4.1, @wordpress/components 45.2.1, admin-lte 4.10.5, ant-design-vue 4.2.6, antd 6.7.5, apollo-server-core 3.13.0, astro 7.5.3, astro-expressive-code 0.44.4, astro-icon 1.2.0, astro-seo 1.2.0, bits-ui 2.24.3, bootstrap 5.3.9, bulma 1.0.4, carbon-components 10.58.15, carbon-components-svelte 0.114.15, coreui 0.4.2-alpha2, create-astro 5.3.3, create-docusaurus 3.10.2, create-next-app 16.5.3, create-svelte 7.0.1, create-vite 9.4.2, daisyui 5.8.3, docusaurus 1.14.7, element-plus 2.14.10, ember-source 7.5.0, eslint 10.17.0, expo 58.1.5, expo-modules-core 58.2.4, firebase 13.5.1, flowbite-svelte 1.33.1, font-awesome 4.7.0, foundation-sites 6.9.0, gatsby 5.16.2, govuk-frontend 6.6.0, graphql 17.1.0, graphql-yoga 6.2.1, handlebars 4.7.10, highlight.js 11.13.0, jquery 4.1.0, katex 0.19.2, less 4.9.1, lodash 4.18.1, lwc 9.7.2, material-components-web 14.0.0, materialize-css 1.0.0, mdx-bundler 10.1.1, mermaid 13.0.0, milligram 1.4.1, naive-ui 2.45.3, normalize.css 8.0.1, nuxt 4.7.1, openapi-types 13.1.1, postcss-preset-env 11.6.3, preline 5.1.0, primeng 22.1.6, primevue 5.0.6, prismjs 1.30.0, pug 3.0.4, purecss 3.1.0, quasar 2.37.0, react-native 0.89.1, react-native-maps 1.29.11, react-native-reanimated 4.9.0, react-native-svg 15.16.2, renovate 45.54.6, reveal.js 6.0.2, rollup 5.2.1, rxjs 7.8.2, sass-embedded 2.3.0, semantic-release 26.0.3, semantic-ui-less 2.5.0, serverless 4.50.0, spectre.css 0.5.9, starlight-theme-rapide 0.7.0, storybook 11.1.0, svelecte 5.4.1, svelte 5.63.0, svelte-check 4.8.2, svelte-material-ui 9.0.6, svelte-select 6.0.0, sveltestrap 5.11.3, swagger-parser 10.0.3, swagger-ui-dist 5.36.0, tachyons 4.12.0, tailwindcss 4.3.5, three 0.188.0, typescript 7.1.2, uikit 3.25.34, vant 4.10.2, vite 8.4.6, vitepress 1.6.4, vue 3.5.48, vuetify 4.4.2, webpack 5.114.4.
- PyPI (68): airflow 0.6, ansible 15.1.0, ansible-core 2.22.1, apache-airflow 3.4.1, attrs 26.1.0, awscli 1.46.3, black 26.12.0, bokeh 3.10.2, celery 5.7.0, cfn-lint 1.64.0, checkov 3.4.17, cookiecutter 2.7.1, cryptography 51.0.1, cython 3.3.2, dbt-core 1.12.8, dbt-postgres 1.11.0, django 6.1.4, duckdb 2.0.1, flask 3.1.3, gevent 26.9.0, gradio 6.34.0, greenlet 3.5.6, grpcio 1.86.1, hatch 1.18.2, home-assistant-frontend 20261223.0, hypothesis 6.179.0, ipython 9.19.1, jupyterlab 4.7.0, localstack 2026.8.2, lxml 6.2.1, matplotlib 3.11.2, mkdocs 1.6.1, mkdocs-material 9.8.3, molecule 26.12.0, mypy 2.5.0, nbconvert 7.18.0, nbformat 5.11.1, notebook 7.7.0, numpy 2.5.5, pandas 3.1.2, pdm 2.30.0, pelican 4.12.0, pillow 13.0.0, plotly 7.3.0, poetry 2.5.3, pre-commit 4.7.0, protobuf 7.37.1, psutil 7.2.2, pydantic 2.14.4, pygments 2.21.1, pytest 9.2.0, ruff 0.17.8, salt 3008.7, scikit-learn 1.10.0, scipy 1.18.1, seaborn 0.13.2, sphinx 9.2.0, sqlalchemy 2.1.10, sqlfluff 4.6.1, sqlglot 30.41.0, statsmodels 0.15.0, streamlit 1.69.0, sympy 1.14.0, twisted 26.10.0, uvloop 0.24.0, wagtail 8.1.1, yamllint 1.38.0, zulip 0.9.1.
- crates.io (52): actix-web 4.25.0, axum 0.8.9, bevy_ecs 0.20.1, cargo 0.102.0, chrono 0.4.46, clap 4.6.10, clippy_lints 0.0.212, cranelift-codegen 0.139.1, curl-sys 0.4.91+curl-8.22.0, diesel 2.4.1, hyper 1.13.1, image 0.25.10, itertools 0.16.0, libc 0.2.192, libgit2-sys 0.19.0+2.0.0, librocksdb-sys 6.20.3, libsqlite3-sys 0.41.0, macro_rules_attribute 0.2.3, mlua 0.12.3, nix 0.32.0, nom 8.0.0, onig_sys 69.9.3, openssl-src 400.1.0+4.1.0, oxc_parser 0.164.0, polars-core 0.55.2, proc-macro2 1.0.109, prost 0.14.6, quote 1.0.47, rand 0.10.5, rayon 1.12.0, regex 1.13.2, ring 0.17.14, rustfmt-nightly 1.4.21, rustls 0.23.49, serde 1.0.230, sqlx 0.9.1, swc_ecma_parser 48.1.1, syn 3.0.10, tokio 1.55.0, tonic 0.14.11, tracing 0.1.45, tree-sitter-bash 0.25.1, tree-sitter-c 0.24.2, tree-sitter-cpp 0.23.4, tree-sitter-dart 0.3.0, tree-sitter-go 0.25.0, tree-sitter-php 0.26.0, tree-sitter-ruby 0.23.1, tree-sitter-swift 0.7.4, wasmtime 52.0.1, windows 0.101.0, zstd-sys 2.2.1+zstd.1.6.0.
- Go modules (70): github.com/AFNetworking/AFNetworking v0.0.0-20230117193002-d9f589cc2c1f, github.com/Alamofire/Alamofire v0.0.0-20260910012449-bda9ed57d729, github.com/SDWebImage/SDWebImage v0.0.0-20260415033616-c3ad5e1a9bf5, github.com/WordPress/WordPress v0.0.0-20261014220754-786cb6a46467, github.com/actions/starter-workflows v0.0.0-20260803140632-e3c451d60f11, github.com/apple/swift-argument-parser v0.0.0-20261005042517-efd239f0055b, github.com/apple/swift-collections v0.0.0-20261012203552-35a1edcb8ebd, github.com/apple/swift-nio v0.0.0-20261012122518-48554ed8a998, github.com/apple/swift-protobuf v0.0.0-20261012183703-3d537cb81aef, github.com/argoproj/argo-cd/v2 v2.14.21, github.com/bufbuild/buf v1.76.0, github.com/bufbuild/protovalidate v1.2.2, github.com/caddyserver/caddy/v2 v2.11.9, github.com/cli/cli/v2 v2.108.0, github.com/cockroachdb/cockroach v19.2.12+incompatible, github.com/composer/composer v0.0.0-20261008231040-43f74517021a, github.com/docker-library/official-images v0.0.0-20261224223620-fb68f6f191ab, github.com/docker/cli v29.10.2+incompatible, github.com/docker/compose/v2 v2.40.3, github.com/envoyproxy/go-control-plane v0.15.0, github.com/etcd-io/etcd v2.3.8+incompatible, github.com/gogo/protobuf v1.3.2, github.com/gohugoio/hugo v0.173.1, github.com/golang-migrate/migrate/v4 v4.20.1, github.com/golangci/golangci-lint v1.64.8, github.com/googleapis/googleapis v0.0.0-20261014221013-9fe792aa92a6, github.com/goreleaser/goreleaser v1.26.2, github.com/grafana/grafana v5.4.5+incompatible, github.com/gruntwork-io/terragrunt v1.2.4, github.com/gruntwork-io/terratest v1.0.1, github.com/hadolint/hadolint v2.15.1+incompatible, github.com/hashicorp/consul v1.22.7, github.com/hashicorp/hcl/v2 v2.26.0, github.com/hashicorp/nomad v1.11.3, github.com/hashicorp/packer v1.16.3, github.com/hashicorp/terraform v1.17.3, github.com/hashicorp/terraform-provider-aws v1.60.0, github.com/hashicorp/terraform-provider-google v1.20.0, github.com/hashicorp/vault v1.21.4, github.com/helm/helm/v3 v3.22.2, github.com/jqlang/jq v0.0.0-20261013074758-6b53f8031161, github.com/koalaman/shellcheck v0.11.0, github.com/kubernetes/kubernetes v1.38.0, github.com/laravel/framework v13.36.0+incompatible, github.com/moby/moby v28.5.2+incompatible, github.com/nginx/nginx v0.0.0-20260930161754-2b5c2b605b5d, github.com/nlohmann/json v3.12.0+incompatible, github.com/ohmyzsh/ohmyzsh v0.0.0-20261013092224-964ddf789b02, github.com/pingcap/tidb v1.0.9, github.com/prometheus/prometheus v0.317.0, github.com/pulumi/pulumi/pkg/v3 v3.283.0, github.com/realm/SwiftLint v0.0.0-20260928073250-ec4691d9e813, github.com/redis/redis v1.3.12, github.com/rhysd/actionlint v1.7.12, github.com/sebastianbergmann/phpunit v0.0.0-20261002044103-1804d0a9b179, github.com/sqlc-dev/sqlc v1.32.0, github.com/swiftlang/swift-format v0.0.0-20260916205127-b15dd59fad21, github.com/swiftlang/swift-syntax v0.0.0-20261012220835-367a0bb219e5, github.com/symfony/symfony v8.1.9+incompatible, github.com/terraform-aws-modules/terraform-aws-eks v21.29.0+incompatible, github.com/terraform-aws-modules/terraform-aws-vpc v6.7.3+incompatible, github.com/terraform-linters/tflint v0.66.0, github.com/vapor/vapor v0.0.0-20261013114842-88754c79b3bb, go.etcd.io/etcd/api/v3 v3.7.5, golang.org/x/net v0.65.0, golang.org/x/tools v0.54.0, helm.sh/helm/v3 v3.22.2, k8s.io/api v0.38.0, k8s.io/kubernetes v1.38.0, mvdan.cc/sh/v3 v3.15.0.
- RubyGems (55): actionpack 8.1.4.1, actionview 8.1.4.1, activeadmin 3.5.2, activerecord 8.1.4.1, activesupport 8.1.4.1, administrate 1.0.0, asciidoctor 2.0.26, brakeman 8.1.1, bundler 4.1.4, capybara 3.40.0, chef 19.4.46, cocoapods 1.17.0, devise 5.0.4, discourse_theme 2.1.6, dry-types 1.9.2, factory_bot 6.7.0, faker 3.8.0, fastlane 2.243.0, gitlab-styles 15.0.0, grape 4.3.1, graphql 2.6.17, haml 7.5.2, hanami 3.1.0, jekyll 4.4.1, kaminari 1.3.3, minitest 6.1.0, mongoid 9.1.3, nokogiri 1.20.0, parser 3.3.14.0, prism 2.3.0, pry 0.16.1, puma 8.2.1, pundit 2.5.2, puppet 8.10.0, rack 3.2.9, rails 8.1.4.1, railties 8.1.4.1, rake 13.4.2, rspec-core 3.13.7, rspec-expectations 3.13.6, rspec-mocks 3.13.9, rubocop 1.93.0, rubocop-ast 1.54.0, rubocop-rails 2.38.0, sequel 5.111.1, sidekiq 8.1.8, simple_form 5.4.1, sinatra 4.2.2, slim 5.2.2, solargraph 0.63.0, sorbet-runtime 0.6.13817, spree_api 6.1.1, spree_core 6.1.1, thor 1.5.0, vagrant 2.4.9.
- pub.dev (35): analyzer 14.8.0, args 2.7.0, auto_route 11.2.0, build_runner_core 9.3.2, built_value 8.13.1, cached_network_image 4.1.2, characters 1.4.1, collection 1.19.1, crypto 3.0.8, dart_style 3.1.14, dartdoc 10.0.0, dio 5.11.1, drift 2.36.0, flame 1.38.2, flutter_bloc 9.1.4, flutter_svg 2.6.0, freezed 4.0.3, get 4.7.3, go_router 18.2.1, google_fonts 9.0.0, http 1.7.0, intl 0.20.3, json_serializable 6.15.2, lints 6.1.0, mockito 5.9.1, path 1.9.1, petitparser 7.4.0, protobuf 6.1.0, provider 6.1.6, riverpod 3.5.0, rxdart 0.28.0, shelf 1.4.3, sqflite 2.4.8, test_core 0.6.22, yaml 3.1.4.

FIX READY 3a2d1fe5ae9fbe35b7baa646dfbabf539b724b61
