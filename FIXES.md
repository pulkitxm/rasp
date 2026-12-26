# rasp ci with real projects

Branch `local-ci-real`. Base is `cc179d003`: it was already on the remote and has exactly the two parents of the order (`c1f7ce467` of train-ci-parts and `773a93ce3` of agents-truthful), with the form of the base in `tests/watch/unix.rs`. A merge of my own had other conflicts than the announced one, so I took this one.

How it was tested: the CI files of 119 GitHub projects and 10 GitLab projects were imported with rasp before and after the fixes. A script reads each workflow on its own and looks for every step, action, job and file in the tasks and in the text that `rasp ci import` prints. What is in neither place is "in silence". Then 35 smaller projects were really run.

## Result

| | Before | After |
|---|---:|---:|
| GitHub: steps, actions, jobs and files taken over | 3296 | 3366 |
| GitHub: left out, and the import says so | 3443 | 3536 |
| GitHub: left out in silence | 69 | 38 |
| GitLab: jobs taken over (382 jobs) | 82 | 149 |
| GitLab: left out, and the import says so | 191 | 233 |
| GitLab: left out in silence | 109 | 0 |
| Targets of a Makefile, justfile, Taskfile or package.json that look like a check (508), not named | 158 | 113 |

The 38 that remain in the GitHub row are not lost: they are steps of a matrix run whose job the import names as a whole ("10 of its 11 matrix runs, only the first is imported", "its macOS runs need that system", "builds in the folder bld that ... builds in with another compiler"). 29 of them are in curl. I looked at each of them. Most of the 113 targets of the last row change files or keep running (`fix`, `format`, `watch`, `serve`), which the page on local CI leaves out by its rule, or only list other targets. Some are checks in a file from which nothing could be imported (`sds-test`, `test-docker` of gitlab-runner).

## Faults and fixes

One commit each, each with a test that fails with the old program.

| Commit | What went wrong before |
|---|---|
| `ce3a2fa23` Read a GitLab file that names a key or a merge twice | `rasp ci import` stopped with an error on the GitLab files of fdroidserver and graphviz, because a key or a `<<` stood there twice; GitLab reads them. 109 jobs were not looked at. Now the last key counts, as on GitLab. |
| `aa1cbe4c4` Follow the goal that a Makefile names for a bare make | `make` without a target was judged by the first target, also when `.DEFAULT_GOAL` names another one that publishes. |
| `20f08d666` Leave out tools that publish without a word rasp looked for | `goreleaser`, `rebar3 hex cut`, `yarn npm tag add`, `mix run priv/deploy.exs`, `asv gh-pages`, `xcrun notarytool submit` and others were taken over; `goreleaser check` and `--snapshot` still are, they send nothing. |
| `35efffc09` Leave out a container that publishes | `docker run image npm publish` and `docker compose run x git push` were taken over. |
| `b5e2de567` Follow what c8, nyc, coverage, conda and valgrind run | The command behind these wrappers was not read. |
| `e2beba12b` Look at the address of a request and at every way to name an output | A request that sends data was taken as local when any word named localhost; `--output=`, `-ofile` and their kind wrote over tracked files. |
| `56c9af9f5` Read a command inside a variable, node --run= and awk | `CMD='git push'; bash -c "$CMD"`, `node --run=ship` and `awk 'BEGIN{system("git push")}'` were taken over. |
| `b5f16490a` Leave out an install whose own scripts publish | A `postinstall` or `prepare` that publishes ran with the shared install. |
| `fb6e2facf` Read the actions and workflows a project names from its root | `uses: $/...` (junit5, prometheus) was not followed. |
| `427670172` Give a local action the env and continue-on-error of its step | Both were lost, so the step ran with other values or failed the job. |
| `b5ad6b3f8` Import the install that pnpm/action-setup and setup-ruby do | `run_install` and `bundler-cache` install on hosted CI; here the later steps failed without it, and nothing said so. |
| `03c8a64d7` Name a step that no run of the matrix reaches | Such a step disappeared without a word. |
| `1b10ae3b4` Name the installs of a job whose steps are all left out | The job was named, its installs were not. |
| `0828bdd12` Name a reusable workflow that nothing imported calls | The whole file disappeared without a word (six files of aiohttp, celery, googletest, poetry and tokio). |
| `92f867f2b` Do not pass over an action for the word cache or checkout in its name | `x/purge-cdn-cache` or `x/checkout-deploy` was taken for something not needed here and dropped without a word. |
| `cc1f7cb46` Say that a job which checks out one ref runs on your files here | A job that tests another ref (`with: ref:`) runs on the working tree here; nothing said so. |
| `b488a010f` Read a shell that comes from the matrix | `shell: ${{ matrix.shell }}` left the step out although the value is known. |
| `c818adba4` Share an install that leaves out nothing a job needs | Two jobs that install different parts in one folder shared the smaller install, so one of them failed. |
| `0950bb3f9` Follow what tox, nox, rake and cargo aliases run | An environment, session, task or alias that publishes ran without being asked. Only the environments asked for are read. `git -C dir push` inside such a file is seen too. |
| `d3821bee1` Keep the files of the cache out of the way of tools that read the project | `prettier --check .` failed on the files of `.rasp/cache` (pmndrs/zustand was red here and green on hosted CI). Records have no `.json` ending any more and kept outputs end in `~`. Old records are not read again: one run without cache. |
| `22d5343ff` Keep a job out of the pipeline that works in a folder of another checkout | The checkout with `path:` was left out, but the job that needs its folder stayed in the pipeline and could only fail (labstack/echo, eslint, ohmyzsh). |
| `a8621c5f6` Give an install the variables that its Gemfile reads | `bundle install` ran without the matrix variables, so the wrong gems were installed for the job (sinatra: 4 red jobs, now 1). |
| `48b15be71` See a build in the package script of a left out step | A left out `npm test` that also builds was not counted as a build, so the job stayed in the pipeline and failed (immer, uuid). |
| `096247720` Say that a task replaced a hook of rasp | A `prepare` script that installs its own hooks took the pre-push hook of rasp away. Pushes were not checked any more and nothing said so. |
| `e11eaf7b2` Import the parts of a left out target and name the checks not imported | With a Makefile, justfile, Taskfile or package.json, a left out `test` took its harmless parts with it (fastify: `lint` was neither taken nor named), and checks that rasp does not choose were not named. |
| `7450e5932` Name the check of the Gradle wrapper | `gradle/actions/wrapper-validation` is a check, but was dropped as not needed. |
| `d718f0744` Read a command inside an option and a project program with a known name | `git -c core.pager='git push' log`, `GIT_EXTERNAL_DIFF=...`, `tar --checkpoint-action=exec=...`, `rg --pre`, `curl --request=DELETE`, `curl -K file`, and a program such as `bin/jest` that a changed PATH puts before the known tool were taken over. |
| `98aa89beb` Leave out a job that only shows help when its checks are left out | uber-go/zap: the only step left was `golangci-lint run --help`, so `rasp ci` was green in 0.3 s and had checked nothing. |
| `6e46edd25` Name an action of the project that a condition skips | With `cache` or `setup-` in its folder name it was dropped without a word (jazzband/pip-tools). |

## Attempts to get a publishing step past the check

491 made-up steps (scripts called by scripts, make, just, task, npm, tox, nox, rake, variables, line continuations, aliases, functions, here documents, wrappers, options that start a command, files written first and run later, programs on the PATH) that publish, push, deploy, send data or write over tracked files. Taken over before: 56. After: 16. Of the 16, `goreleaser check`, `goreleaser release --snapshot`, `cargo publish --dry-run`, `twine check` and `composer run ship` without a composer.json do nothing outside. The others are under "What is left".

No task that was imported from the 129 projects contains a command that publishes, pushes, deploys or needs a secret (found by searching all imported tasks for the usual words, not by reading each task).

I did not try made-up steps that delete the home folder or the root folder, not even as text for the import; the unit tests of the project cover those.

## Real runs against the hosted result for the same commit

`rasp ci import`, then `rasp ci`, on a fresh clone in this container. The container has one Python, Node, Go and Ruby version, works as root and reaches the network only through a proxy.

| Project | Commit | Here | Hosted | Why they differ |
|---|---|---|---|---|
| chalk/chalk | `96a79b9fd859` | green | green |  |
| tj/commander.js | `6d7d1143f1a6` | green | green |  |
| koajs/koa | `87a110705c2e` | green | green |  |
| gorilla/mux | `db9d1d0073d2` | red | none for this commit | the installed golangci-lint is newer and finds 5 more things, the tests pass |
| sirupsen/logrus | `4d34fabd0cba` | green | cancelled | hosted run was cancelled |
| spf13/cobra | `7e347144575b` | red | green | one task needs a docker daemon, which this container has not; the other passes |
| go-chi/chi | `7a71d40988a6` | green | green |  |
| rust-lang/log | `38d4dd42bac9` | red | green | cargo-hack, a nightly toolchain and a no_std target are missing here; the import names the first two |
| dtolnay/anyhow | `cc48547d550d` | red | green | miri, clippy for nightly, docs-rs and cargo-outdated are missing here; test, build and minimal pass |
| pallets/click | `fb0a8e1a6283` | green | green |  |
| pallets/jinja | `b09c8735acaa` | green | red | see below |
| pallets/flask | `49943b5a9441` | green | green |  |
| expressjs/express | `43fca52d28a4` | green | green |  |
| rack/rack | `9ea4721aa55c` | red | green | 1 test expects a folder that cannot be read; the container is root |
| pmndrs/zustand | `6fd8b3920fcf` | red, now green | green | prettier read the cache of rasp: fixed |
| sindresorhus/got | `4167819633e1` | red | green | tests of DNS and https timeouts fail behind the proxy |
| immerjs/immer | `06364d1444eb` | red, now not in the pipeline | green | the left out step built what the others need: fixed, `rasp ci` says that no pipeline is there and runs its own checks |
| uuidjs/uuid | `4337511b5539` | red, now not in the pipeline | green | as immer |
| stretchr/testify | `87a7b9d57689` | green | green |  |
| yargs/yargs | `c2304a432bc7` | red | green | deno is missing here; the import names it, the other 4 tasks pass |
| uber-go/zap | `4892335e05f1` | green, now not in the pipeline | not on the page | showed only a help text: fixed |
| spf13/viper | `15bdf584bbf4` | red | green | the installed golangci-lint is newer and finds 1 more thing; the other 6 tasks pass |
| gin-gonic/gin | `27797b155561` | red | green | 1 test expects a folder that cannot be written; the container is root |
| serde-rs/json | `fb0e0849a5f3` | red | hash not shown; newest scheduled run green | miri, docs-rs, cargo-fuzz, cargo-outdated and a bare-metal target are missing here; the tests and clippy pass |
| dtolnay/thiserror | `6e9c3187672d` | red | green | as anyhow |
| marshmallow-code/marshmallow | `91094c2c2ce0` | red | green | the task for Python 3.15 needs a newer pre-release than the installed one; the other 3 pass |
| sharkdp/fd | `d5e53849ce96` | green | not on the page | the page of hosted runs did not show this commit |
| python-attrs/attrs | `bc28ba9b9903` | red | green | as marshmallow: building the package fails on that pre-release; ci-lint passes |
| hynek/structlog | `3403c4e52671` | red | green | as attrs |
| tqdm/tqdm | `58cfdc637a73` | green | green (test.yml) |  |
| pypa/packaging | `219904a1428b` | red | green (tests and lint) | pipx and asv are missing here, so 6 tasks end with exit 127; the other 2 pass |
| labstack/echo | `207d69645f7c` | red | not on the page | golint is missing here; the benchmark job failed for a missing folder: fixed |
| BurntSushi/memchr | `9a179612d1a5` | stopped by me after 420 s | green | the tests pass; the tasks for other processors miss their target or emulator |
| sinatra/sinatra | `2e3f79139154` | 4 red, now 1 red | not on the page | wrong gems installed: fixed; 2 tests of the last one compare an encoding comment and depend on the locale of the container |
| psf/requests | `76dfda3dbbe3` | red | tests red, lint and typecheck green | tests are red on hosted CI too; typecheck is red only here, see "What is left" |

Green here and red on hosted CI happened once: jinja, job "typing". Its command `tox run -e typing` also passes here when it is run by hand, so rasp does not hide a failure; why it failed on the hosted machine I could not see.

## Exit codes, hooks, a cancelled run, two runs, changed files

| Checked | Result |
|---|---|
| Exit codes | 0 all passed, 1 a task failed, 2 nothing to import, a bad file or a wrong argument |
| Hook before a commit | `rasp hooks install --local-ci`: a badly formatted commit was refused, exit 1, nothing committed |
| Hook before a push | ran `rasp ci --push`, said that files differ from the commit, and pushed to a local bare repository after it passed; a failing check stopped the push |
| Hook that another program had already installed | kept, and rasp says so |
| Hooks replaced while a task runs | was silent, fixed |
| Cancelled with Ctrl-C | the run and all its children end, no process left; rasp ends by the signal, which a shell shows as 130 |
| Two runs at once | the second says that another run is going on, waits, and passes |
| Changes that are not committed | checked as they are, and still there afterwards |
| Files left behind | only `rasp.toml`, and what the commands of the project leave on hosted CI too: gorilla/mux `coverage`, labstack/echo `coverage.coverprofile`, pypa/packaging `uv.lock`, psf/requests `report.xml` |

## What is left

- Not recognised, harmless or far-fetched: `sed` with an `e` command, `node -e` with a `fetch` that sends, `nc` and `openssl s_client`, `BASH_ENV=file`, a container that mounts `~/.ssh`, `xcodebuild -exportArchive -allowProvisioningUpdates`, `mvn install` (writes to `~/.m2`), `uniq a b`, `tsc --outDir` and `esbuild --outdir` into a tracked folder.
- Jobs of one project share one virtual environment. In psf/requests the job that installs `urllib3<2` changes what the typecheck job sees, so that job is red here and green on hosted CI. `rasp ci import` says that the jobs share one folder.
- `rasp ci` itself does not repeat which steps the import had left out; only the import says it.
- A Makefile, justfile, Taskfile or package.json without any target that is named after a check is reported as "found no CI to import", without a list of the other targets (antirez/sds has only `sds-test`).
- Old records in `.rasp/cache` are not read any more and not removed. `rasp cache` commands remove them with the rest.

## Checks

All in this container (Linux, 4 cores), Rust 1.101.0.

| Check | Result |
|---|---|
| `cargo fmt --all --check` | clean |
| `cargo clippy --all-targets -- -D warnings` | clean |
| Windows (`x86_64-pc-windows-msvc`) and macOS, all targets | `cargo check --all-targets --target x86_64-pc-windows-msvc` and `scripts/clippy-elsewhere.py`: clean. The C and assembler parts are replaced by empty objects, as in that script, because this container has no MSVC compiler |
| `cargo test --workspace --no-fail-fast` | 8873 passed, 98 failed, 13 ignored |
| The 98, repeated | all pass. 97 compare rasp with official tools (knip, vulture, oxlint, ripgrep, ruff, prettier) that were missing here or had another version than `.github/actions/parity-tools` pins; with the pinned ones they pass. The last one found an old rubocop that the run of sinatra had installed in this container; without it, it passes. |
| New tests with the program before the fixes | every one fails |
| New tests, 30 times each, 8 at once on 4 cores with other builds running | 900 of 900 pass |
| Tests that take a permission away, as a user that is not root | honest_files 26, daemon 31, watch 79, ruby_built_in 50, sql_dialects 165, fmt_unchecked 23, scoped_files 5, hostile_trees 4, java_closed_files 4, ci_linters 19, and the crates rasp-write and rasp-infra: all pass. Also ci_import 124, ci_hooks 33, pipelines 23. |
| `scripts/bench.py count`, built as in the job "No command gets slower" | 20 commands between -0.3 % and +1.3 % (`lint warm`), size +0.1 % |

Not run: macOS and Windows themselves.

## Projects

Files is the number of workflow files. Numbers are steps, actions, jobs and files. "Taken over" includes actions that need nothing here (checkout, cache) and tools that the machine has to provide, which the import names.

| Project | Commit | Files | Taken over, before / after | Left out with a word, before / after | Left out in silence, before / after |
|---|---|---:|---:|---:|---:|
| actions/checkout | `f548e57e544e` | 4 | 31 / 30 | 52 / 53 | 0 / 0 |
| agronholm/anyio | `ba743cfc2eba` | 1 | 18 / 18 | 11 / 11 | 0 / 0 |
| aio-libs/aiohttp | `8d67a9e4d5ab` | 5 | 48 / 44 | 57 / 62 | 1 / 0 |
| ajeetdsouza/zoxide | `155acd3c8363` | 2 | 6 / 6 | 19 / 19 | 0 / 0 |
| apache/commons-lang | `9f8fbc028f3d` | 4 | 9 / 9 | 6 / 6 | 0 / 0 |
| axios/axios | `336118113ba9` | 5 | 54 / 53 | 18 / 19 | 0 / 0 |
| BurntSushi/memchr | `9a179612d1a5` | 1 | 40 / 40 | 9 / 9 | 0 / 0 |
| BurntSushi/ripgrep | `496a9db8afad` | 1 | 22 / 22 | 11 / 11 | 1 / 1 |
| caddyserver/caddy | `5d7ae8cad659` | 5 | 25 / 25 | 20 / 20 | 0 / 0 |
| casey/just | `d3ddfb5f461a` | 1 | 16 / 16 | 6 / 6 | 0 / 0 |
| celery/celery | `a81ddb86eb84` | 6 | 25 / 25 | 13 / 13 | 0 / 0 |
| chalk/chalk | `96a79b9fd859` | 1 | 4 / 4 | 0 / 0 | 0 / 0 |
| charmbracelet/bubbletea | `5fa601554ac5` | 4 | 12 / 12 | 16 / 16 | 0 / 0 |
| clap-rs/clap | `275db34ea9ac` | 5 | 47 / 47 | 29 / 29 | 0 / 0 |
| cli/cli | `0c8853fe5d5b` | 4 | 26 / 26 | 21 / 21 | 0 / 0 |
| colinhacks/zod | `43ef1883df72` | 2 | 5 / 5 | 23 / 23 | 0 / 0 |
| composer/composer | `d188823570c1` | 7 | 21 / 21 | 30 / 30 | 0 / 0 |
| curl/curl | `e31d22f8650c` | 14 | 84 / 84 | 349 / 376 | 30 / 29 |
| date-fns/date-fns | `a9739fb3e538` | 5 | 5 / 5 | 15 / 20 | 5 / 0 |
| denoland/std | `e2aa1cc84730` | 2 | 17 / 17 | 14 / 14 | 0 / 0 |
| docker/compose | `051fa5e1c71b` | 7 | 26 / 26 | 49 / 49 | 0 / 0 |
| dotnet/command-line-api | `3e1964c8b12e` | 1 | 0 / 0 | 3 / 3 | 0 / 0 |
| dtolnay/anyhow | `cc48547d550d` | 1 | 34 / 34 | 2 / 2 | 0 / 0 |
| dtolnay/thiserror | `6e9c3187672d` | 1 | 30 / 30 | 2 / 2 | 0 / 0 |
| elixir-lang/elixir | `3e5c396f9fba` | 6 | 22 / 22 | 55 / 55 | 0 / 0 |
| encode/httpx | `e347fb5e93b9` | 1 | 3 / 3 | 5 / 5 | 0 / 0 |
| encode/starlette | `a82d6354056b` | 3 | 11 / 11 | 14 / 14 | 0 / 0 |
| eslint/eslint | `1f911d79da73` | 6 | 72 / 70 | 62 / 64 | 0 / 0 |
| expressjs/express | `43fca52d28a4` | 4 | 18 / 18 | 18 / 18 | 0 / 0 |
| fastapi/typer | `6841296f6950` | 7 | 37 / 37 | 38 / 38 | 0 / 0 |
| fastify/fastify | `683453c4734e` | 13 | 46 / 46 | 55 / 57 | 2 / 0 |
| fmtlib/fmt | `ec3aa082b5df` | 8 | 13 / 13 | 39 / 40 | 1 / 0 |
| gin-gonic/gin | `27797b155561` | 3 | 9 / 9 | 7 / 7 | 0 / 0 |
| go-chi/chi | `7a71d40988a6` | 1 | 0 / 0 | 4 / 4 | 0 / 0 |
| go-task/task | `4c185856d69c` | 1 | 24 / 24 | 17 / 17 | 0 / 0 |
| gohugoio/hugo | `6db7f67a95e7` | 2 | 7 / 7 | 24 / 26 | 2 / 0 |
| google/googletest | `784e0bed0964` | 1 | 0 / 0 | 18 / 18 | 0 / 0 |
| google/gson | `e44a74aa3147` | 6 | 22 / 22 | 13 / 13 | 0 / 0 |
| gorilla/mux | `db9d1d0073d2` | 3 | 8 / 8 | 4 / 4 | 0 / 0 |
| guzzle/guzzle | `dfbaf6b37927` | 2 | 23 / 23 | 23 / 23 | 0 / 0 |
| honojs/hono | `e5918fd32b51` | 5 | 57 / 57 | 44 / 44 | 0 / 0 |
| hynek/structlog | `3403c4e52671` | 5 | 35 / 35 | 32 / 32 | 0 / 0 |
| hyperium/hyper | `d08c097f4f2a` | 3 | 75 / 75 | 9 / 9 | 0 / 0 |
| immerjs/immer | `06364d1444eb` | 3 | 7 / 7 | 11 / 11 | 0 / 0 |
| isaacs/node-glob | `79618c659377` | 2 | 3 / 3 | 18 / 19 | 1 / 0 |
| JamesNK/Newtonsoft.Json | `52fa3aef1f2c` | 1 | 1 / 1 | 2 / 3 | 1 / 0 |
| jazzband/pip-tools | `882ff3fd282f` | 1 | 16 / 16 | 32 / 33 | 1 / 0 |
| jekyll/jekyll | `97c3bdc822df` | 4 | 4 / 4 | 21 / 21 | 0 / 0 |
| jqlang/jq | `d1b398572f8a` | 8 | 25 / 25 | 70 / 70 | 3 / 3 |
| junegunn/fzf | `1ae21f2e1d85` | 5 | 13 / 13 | 15 / 15 | 0 / 0 |
| junit-team/junit5 | `d33f47993d54` | 3 | 2 / 66 | 30 / 41 | 0 / 0 |
| koajs/koa | `87a110705c2e` | 1 | 16 / 16 | 8 / 8 | 0 / 0 |
| koalaman/shellcheck | `d41442190ed3` | 1 | 15 / 15 | 14 / 14 | 0 / 0 |
| labstack/echo | `207d69645f7c` | 2 | 12 / 12 | 10 / 10 | 0 / 0 |
| laravel/framework | `140cabc12ca4` | 9 | 80 / 80 | 82 / 82 | 0 / 0 |
| libuv/libuv | `44a28327d156` | 10 | 40 / 40 | 54 / 54 | 0 / 0 |
| lodash/lodash | `2b5e6f7399a7` | 7 | 20 / 19 | 13 / 15 | 1 / 0 |
| markedjs/marked | `ccc160aa3bc6` | 1 | 12 / 12 | 10 / 10 | 0 / 0 |
| marshmallow-code/marshmallow | `91094c2c2ce0` | 1 | 8 / 8 | 8 / 8 | 0 / 0 |
| mochajs/mocha | `2276e75ae24b` | 6 | 16 / 16 | 66 / 67 | 1 / 0 |
| nlohmann/json | `f19ae72ba9be` | 13 | 135 / 135 | 86 / 86 | 1 / 1 |
| npm/node-semver | `10745038c12c` | 5 | 15 / 15 | 74 / 78 | 4 / 0 |
| ohmyzsh/ohmyzsh | `85eb471f6088` | 4 | 15 / 15 | 17 / 17 | 0 / 0 |
| oven-sh/setup-bun | `0c5077e51419` | 2 | 12 / 11 | 20 / 21 | 0 / 0 |
| pallets/click | `fb0a8e1a6283` | 3 | 14 / 14 | 5 / 5 | 0 / 0 |
| pallets/flask | `49943b5a9441` | 3 | 14 / 14 | 4 / 4 | 0 / 0 |
| pallets/jinja | `b09c8735acaa` | 2 | 13 / 13 | 4 / 4 | 0 / 0 |
| phoenixframework/phoenix | `5d4037f2bcef` | 3 | 43 / 40 | 16 / 19 | 0 / 0 |
| pmndrs/zustand | `6fd8b3920fcf` | 6 | 29 / 27 | 16 / 19 | 1 / 0 |
| prettier/prettier | `7daf52eaa213` | 10 | 84 / 84 | 20 / 20 | 0 / 0 |
| prometheus/prometheus | `e35825187246` | 8 | 41 / 45 | 89 / 91 | 0 / 0 |
| psf/black | `f958484d6643` | 12 | 57 / 57 | 97 / 98 | 1 / 0 |
| psf/requests | `76dfda3dbbe3` | 5 | 19 / 19 | 10 / 10 | 0 / 0 |
| pydantic/pydantic | `ebc393a05d1a` | 4 | 104 / 104 | 276 / 279 | 3 / 0 |
| pypa/packaging | `219904a1428b` | 5 | 34 / 34 | 9 / 9 | 0 / 0 |
| pypa/pip | `4a5856756699` | 3 | 29 / 29 | 24 / 24 | 1 / 1 |
| pytest-dev/pluggy | `0484f3b0ac17` | 2 | 6 / 6 | 9 / 9 | 0 / 0 |
| pytest-dev/pytest | `b252dc21da10` | 1 | 7 / 7 | 9 / 10 | 1 / 0 |
| python-attrs/attrs | `bc28ba9b9903` | 5 | 31 / 31 | 31 / 31 | 0 / 0 |
| python-poetry/poetry | `2537ed46f941` | 2 | 10 / 18 | 21 / 27 | 0 / 0 |
| rack/rack | `9ea4721aa55c` | 4 | 8 / 8 | 11 / 11 | 0 / 0 |
| rails/rails | `3a4fc24cdeab` | 5 | 16 / 16 | 21 / 21 | 0 / 0 |
| rayon-rs/rayon | `599425d4a4c6` | 3 | 50 / 50 | 4 / 4 | 0 / 0 |
| redis/redis | `a69622cf98a9` | 8 | 75 / 75 | 252 / 252 | 0 / 0 |
| redis/redis-py | `c1cf11f90790` | 5 | 16 / 16 | 51 / 51 | 0 / 0 |
| reduxjs/redux | `82edd722b273` | 3 | 30 / 30 | 31 / 31 | 0 / 0 |
| rubocop/rubocop | `e60a2a5e4485` | 3 | 29 / 29 | 7 / 7 | 0 / 0 |
| rust-lang/log | `38d4dd42bac9` | 2 | 35 / 35 | 13 / 13 | 0 / 0 |
| rust-lang/regex | `fde4946d4a3c` | 1 | 34 / 34 | 11 / 11 | 0 / 0 |
| seanmonstar/reqwest | `34ad16428684` | 1 | 36 / 36 | 10 / 10 | 1 / 1 |
| sebastianbergmann/phpunit | `6041e0fbf502` | 2 | 43 / 43 | 31 / 31 | 0 / 0 |
| serde-rs/json | `fb0e0849a5f3` | 1 | 50 / 50 | 0 / 0 | 0 / 0 |
| serde-rs/serde | `8efca9250535` | 1 | 57 / 57 | 1 / 1 | 0 / 0 |
| sharkdp/bat | `902b7eb37fd4` | 3 | 39 / 39 | 34 / 34 | 0 / 0 |
| sharkdp/fd | `d5e53849ce96` | 1 | 17 / 17 | 16 / 16 | 0 / 0 |
| sinatra/sinatra | `2e3f79139154` | 1 | 12 / 12 | 4 / 4 | 0 / 0 |
| sindresorhus/got | `4167819633e1` | 1 | 4 / 4 | 0 / 0 | 0 / 0 |
| sirupsen/logrus | `4d34fabd0cba` | 1 | 10 / 10 | 4 / 4 | 0 / 0 |
| spf13/cobra | `7e347144575b` | 1 | 10 / 10 | 6 / 6 | 0 / 0 |
| spf13/viper | `15bdf584bbf4` | 2 | 14 / 14 | 6 / 6 | 0 / 0 |
| square/okhttp | `2fe847b8d81f` | 2 | 40 / 40 | 32 / 35 | 3 / 0 |
| starship/starship | `d12b19df5f0d` | 8 | 66 / 66 | 61 / 62 | 3 / 2 |
| stretchr/testify | `87a7b9d57689` | 1 | 8 / 8 | 4 / 4 | 0 / 0 |
| sveltejs/svelte | `2185d00b751f` | 2 | 14 / 29 | 16 / 11 | 0 / 0 |
| Textualize/rich | `7d1483398fac` | 4 | 11 / 11 | 7 / 7 | 0 / 0 |
| tj/commander.js | `6d7d1143f1a6` | 2 | 6 / 6 | 3 / 3 | 0 / 0 |
| tokio-rs/axum | `de3d9b5265bc` | 2 | 51 / 51 | 14 / 14 | 0 / 0 |
| tokio-rs/tokio | `5b726c6fd0b0` | 5 | 218 / 218 | 55 / 55 | 0 / 0 |
| tqdm/tqdm | `58cfdc637a73` | 2 | 8 / 8 | 33 / 33 | 0 / 0 |
| trpc/trpc | `cc244082da13` | 7 | 65 / 65 | 55 / 55 | 0 / 0 |
| uber-go/zap | `4892335e05f1` | 1 | 5 / 2 | 5 / 9 | 0 / 0 |
| urllib3/urllib3 | `31cfc875c52e` | 7 | 35 / 35 | 14 / 14 | 0 / 0 |
| uuidjs/uuid | `4337511b5539` | 3 | 11 / 9 | 14 / 16 | 0 / 0 |
| vitejs/vite | `744c1c3c6a98` | 6 | 21 / 21 | 35 / 35 | 0 / 0 |
| vuejs/core | `2f58b1377667` | 3 | 39 / 38 | 11 / 12 | 0 / 0 |
| yargs/yargs | `c2304a432bc7` | 2 | 24 / 24 | 14 / 14 | 0 / 0 |
| all 116 | | | 3296 / 3366 | 3443 / 3536 | 69 / 38 |

### GitLab

| Project | Commit | Jobs | Taken over, before / after | Left out with a word, before / after | Left out in silence, before / after |
|---|---|---:|---:|---:|---:|
| CalcProgrammer1/OpenRGB | `be4e3c0f38e1` | 39 | 7 / 7 | 32 / 32 | 0 / 0 |
| fdroid/fdroidserver | `08c94c9e0062` | 26 | 0 / 14 | 1 / 12 | 25 / 0 |
| gitlab-org/cli | `2aa6d7483ba8` | 34 | 12 / 12 | 22 / 22 | 0 / 0 |
| gitlab-org/gitlab-runner | `27dbb2583888` | 83 | 31 / 31 | 52 / 52 | 0 / 0 |
| gitlab-org/release-cli | `60504a176ac4` | 26 | 6 / 6 | 20 / 20 | 0 / 0 |
| gnutls/gnutls | `09b0893e9c4c` | 48 | 14 / 14 | 34 / 34 | 0 / 0 |
| graphviz/graphviz | `81e85d21db2a` | 84 | 0 / 53 | 0 / 31 | 84 / 0 |
| libtiff/libtiff | `986c92da0e73` | 33 | 3 / 3 | 30 / 30 | 0 / 0 |
| mailman/mailman | `2065c9e202bb` | 6 | 6 / 6 | 0 / 0 | 0 / 0 |
| sequoia-pgp/sequoia | `cc649e77360a` | 3 | 3 / 3 | 0 / 0 | 0 / 0 |

FIX READY 6e46edd254a181625138c19535d8320bf52f69f0
