# Work report: deployments and local CI (DPL5)

Base: `one-settings-file-and-more-rules` at `5a9b02bf`. One commit per fault.

Nothing here used a real account. Stand-ins: a `wrangler` of my own in a local package (its help was compared with the real wrangler 4.177), a Docker registry, an npm registry (verdaccio), an ssh server, a web server and bare git repositories, all on this machine.

## 1. Ten kinds of projects, set up by the docs alone

| project | way out | result |
|---|---|---|
| Workers, npm | recipe `cloudflare-workers` | deploy, `--status`, `--rollback` work |
| Pages, pnpm | recipe `cloudflare-pages` | way back failed: no `node_modules` in the clean checkout; docs and plan repaired |
| static site, bun | recipe `cloudflare-pages` | works |
| site, yarn | `run` | works |
| Docker image | `docker build` and `push` to a registry here | works, both ways |
| rsync over ssh | `rsync` to an ssh server here | works, both ways |
| npm package | `npm publish` to a registry here | docs had nothing; example added; publish twice and go back with `npm dist-tag` works |
| GitHub Pages | `gh-pages` to a bare repository here | docs had nothing; example added |
| several targets and environments | four tables | rollback went to the wrong worker; repaired; docs section added |
| monorepo | `cwd` and `args` | docs had nothing; section added |

## 2. Faults of deployments, each with a test in `tests/deploy.rs`

- `rasp deploy --rollback` ran `wrangler rollback` without `--env`, `--config` or `--name` of the table, so another worker would have gone back.
- A second `--rollback` put the release out again that the first one had left. After a failed way back, or a later deployment that failed before its command, `--rollback` led to an older release than the good one. A release whose check failed after going back was called good.
- Ctrl-C in the middle of an upload ended without a word. Now rasp says whether a part may be out and how to go back. A stopped way back left an entry in `git worktree list`.
- `run = ""` was reported as out. The check gave up two seconds before the time it named. A commit that was taken back was called "out already". The plan lost the lines of a long command.
- Two targets at once: the second one could build into the folder that the first one was still uploading.
- Going back needs a task that installs; no message said so before it failed.
- The suggested `[deploy]` table kept `${{ secrets.NAME }}`, which no shell understands, asked for every secret of the file, and left out arguments, folders and the `docker build`.

Each of these eight commits was built alone, and all of `tests/deploy.rs` passed in each: 32, 35, 37, 38, 39, 40, 41 and 41 tests.

Also tried and right before the change: a page that answers 404 or 500, hangs, closes the line, turns in a circle, is 400 MB long or has a broken certificate; a host that does not exist; a closed port; a missing tool; a failing build; a killed rasp with a second one waiting; two deployments of one target at once.

## 3. .env files

Found in order: BOM, CRLF, quotes, values of several lines and the order of files are read as the docs say. A missing variable is named before anything starts. A file that is in git is refused, also in a subfolder, through a link, in a worktree and in a submodule.

- A secret stayed readable when a tool wrote it in hex, with colors inside, with `+` or lower case percent encoding, with `\/`, `\u00e9` or `\u0026` in JSON, quoted by a shell, in HTML, or in base64 cut into lines. All are hidden now. A token, a token with special characters and a private key were printed in about 20 spellings through run, ci, deploy, GitHub output, 5 report formats, `.rasp` and `.git/rasp`: the old program leaked, the new one leaked none.
- `"pa\$word"` became another password, values in single quotes were replaced when another variable used them, and `${X:-d}` was empty when X was empty.
- A folder, a null byte or UTF-16 in place of an env file got a message that did not help, or failed only after the deployment had begun.
- On macOS and Windows a tracked `.ENV` next to a named `.env` was not seen. Not seen failing here, because Linux keeps the two apart; only read and tested for no harm.
- The kept log of a server could begin in the middle of a secret.

Cost of the masks, debug build, a whole `rasp run`, best of 3: a 4 KB key 81 ms before and 98 ms after, 8 KB 69 and 148 ms, 100 KB in lines 867 and 1113 ms. Above 16 KB of encoded text only whole spellings and whole lines are known.

## 4. Hooks, agents and MCP

- The docs did not say that git starts no `post-merge` hook after a squash, a merge with conflicts or a pull that rebases own commits.
- `--follow` printed the raw errors of git every round and its own line had no reason. It now says the reason once.
- `rasp run NAME`, `rasp deploy` without git and `--follow` without a remote did not name the next step.
- The section for agents and the skill did not name `rasp run` and `rasp tasks`.

Tried and right: fast-forward, merge, both kinds of pull, worktree, other branch, dirty tree, failing deployment, missing secret; a force push, a deleted branch, a remote that goes away and comes back; MCP without a deployment, with `agents = false`, a broken config, wrong types, a cancelled call, a killed client and parallel calls.

## 5. `rasp ci import` on public projects

Every project was imported, its workflow was run by hand without rasp, then `rasp ci` ran twice. No tracked file changed in any project.

68 projects were run (30 in JavaScript, TypeScript and Python, 34 in other languages on GitHub, 4 on GitLab), 3 more were only imported:

| result | projects |
|---|---|
| same verdict by hand and with rasp | 48 |
| differs only because a tool or a virtual environment is missing on this machine | 8 (tinybench, log, anyhow, gson, jq, hiredis, lz4, client-go) |
| differs because `rasp.toml` is a new file | 3 (ni, smallvec, commons-csv) |
| nothing of the workflow can run here, each reason named | 3 (jsonschema, rbenv, psmisc) |
| undecided: too slow, too much memory or not run by hand | 6 (tsup, pyjwt, pytest-asyncio, urllib3, hashbrown, sqlite) |

"Same" means the jobs that were taken over. Jobs that were left out are named with a reason. The workflow was run by hand on this machine; the results that GitHub shows were not read. Projects that fail both ways on this machine count as the same.

Differences that stay:

- ni: the project's own eslint also checks TOML and wants other spaces in `rasp.toml`.
- commons-csv: its licence check refuses `rasp.toml`, as hosted CI would once it is committed. smallvec: `cargo package` refuses a tree with a file that is not committed.
- Many jobs need a tool that is not on this machine (deno, nightly, miri, meson, buf). rasp names it.

Faults of the import, each repaired with a test in `tests/ci_import.rs` that fails with the old program:

- Keep the folder when an imported command names a variable with two values
- Take over composer update when composer.lock is not in git
- Leave out downloads into a folder outside the project
- Count a job that only downloads as a job without a check
- Say that git clone clones another repository
- Keep a job out of the pipeline when its autogen.sh is left out
- Know compgen, cygpath and greadlink in imported steps
- Read the command of nick-fields/retry
- Read only the code of a makefile when looking for a compiler
- Use the fallback that an expression gives for a secret
- Run a job on the toolchain that rustup default or override set chooses
- Take over the rustup commands that only ask
- Show the whole shell when a step runs in another one
- Say nothing about the checkout of a job that is left out
- Take over cmake --install with a prefix inside the project
- Know the type and documentation checks of Ruby projects
- Know a script from the network behind variables and options
- Say in one sentence why a script several levels deep is left out
- Follow a clean script of the project
- Do not take the script of sed for a file
- Know pnpm/setup and alls-green
- Follow bun, deno and python however they are called
- Follow the scripts of hatch and pdm
- Know newer builders and checkers
- Say when an imported step would use an account
- Follow the scripts that an expression of pnpm names
- Name only the steps of the run that is taken over
- Let an imported step ask this machine for its system
- Leave out a job that needs what a left out build makes
- Do not take a job that works out values for a check
- Take over parallel steps and name the ones in the background
- Do not take a script that makes test data again for a check
- Do not take a built folder for a template of settings
- Read a script that has no first line as a shell does
- Keep a job apart that installs older versions

## 6. Tests and measurements

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: clean. `cargo check --all-targets --target x86_64-pc-windows-msvc`: passed, with stand-ins for the compiler of the C sources.
- All 53 commits were built one by one (`rasp` and the tests `ci_import`, `deploy`, `hooks`, `env_files`); none fails to compile.
- 36 test files of this area passed as root and as a user that is not root, `tests/honest_files.rs` (30 tests) among them. `ci_import` has 169 tests, `deploy` 41, `hooks` 47, `agents` 65.
- Instructions, counted as in the job "No command gets slower", against `5a9b02bf`, limit 3%: the largest change is `ci import` with +1.3%, then `watch` +0.2%; `fmt cold` -0.7%; all others within 0.1%. The program grew by 0.1%.
- `hard_inputs` with `RASP_LINEAR_TIME`, as in the same job: passed.
- `cargo test --workspace --no-fail-fast`: 12508 tests passed, 97 failed, 32 ignored, in 959 test programs. All 97 are in 16 files that compare rasp with knip, vulture, prettier, ripgrep, oxlint or ruff, which were missing here or had another version. With the versions of `scripts/install-parity-tools.sh` these 16 files passed whole: 228 tests, 0 failed. SwiftLint and swift-format were not installed.
- Not run again after the last commit: the Windows check. What changed after it is one number in `tests/config_schema.rs` and the words of two skills.

## 7. What is open

Import:

- A matrix that another job works out (`fromJson(needs...)`) cannot be imported. That is the main test job of the ruby/* projects, jsonschema and referencing. fmt (`runner.workspace`), hiredis (the compiler behind a shell line in its makefile) and bats (`script -c "bash {0}"`) also lose their main job. All are named.
- All Python jobs share one virtual environment. Jobs that install older versions on purpose are kept apart; other changes to it are not seen. `flake8 .` also reads the `.tox` folder of the job before, from the second run on. In anyhow an untracked `Cargo.lock` with the oldest versions can reach later jobs; no wrong verdict was seen.
- Two reasons are not exact: `make integration-test-race` in gitlab-org/cli, and `pip uninstall`, which is called unknown.
- Once, on an overloaded machine, `rasp ci` ended 148 s after it was told to stop. It could not be repeated and is not explained.
- `workspaces = true` also starts a task in packages that do not have the script.

Deployments:

- `rasp tasks` does not list the deployments, and a misspelt `rasp depoly` only says that there is no such path.
- After a force push back to an older commit that was deployed before, `rasp deploy --follow` does nothing and does not say so.
- A JSON secret of several lines that a tool formats anew is hidden line by line only.

Tests:

- `tests/pipeline_upstream.rs` writes to `/tmp/notes`, outside its own folder. When another user ran it before, it fails. Not changed.
- Nothing ran on macOS or Windows; Windows was only compiled. The repair for env files whose names differ in case only could not be seen failing here.

Branches: `wip-deploy-and-own-ci-5` is still on GitHub. Deleting it was refused with HTTP 403. It holds the same 53 commits and an older report, and can be deleted.

Choices made without asking: an old release that was brought back and failed its check is not called good again; a leading `\$` in double quotes of an env file is now a plain `$`, as other tools read it.

## 8. What the release notes must say

- `rasp deploy --rollback` with a wrangler recipe now uses the `--env`, `--config` and `--name` of the table, and never goes to a release that failed its check.
- Ctrl-C during a deployment says whether a part may be out and how to go back.
- `run = ""` in a deployment is refused.
- Env files: `\$`, single quotes and `${X:-d}` with an empty `X` are read as other tools read them. Values can change for projects that relied on the old reading.
- Secrets are hidden in more spellings: hex, percent encoding, JSON and HTML escapes, shell quotes, colors and base64 in lines.
- A tracked `.ENV` in place of `.env` is refused on macOS and Windows.
- `rasp ci import` follows bun, deno, python, hatch, pdm, composer, rustup and cmake further, and leaves out jobs that would write outside the project or check nothing. Import again to get this.
- `rasp init --agents` writes a longer section for agents. Run it again.

READY c78662b462c824711917230594ef416acf53c18d
