# What an independent reader found

For the session that writes the docs of 0.2.0. Second list, same rules: check each against the program, correct it here, delete this file. Points 1 to 5 first: there an example of the docs fails or passes without checking. Repair in the code instead where the program is at fault: 2 (say that no env file was there, so no value was checked) and 4 (every format says that no locale files were found).

Read-only comparison at `de3b7e760`; nothing was built or run. Ordered by harm.

**Examples and gates that fail, or pass without checking**

1. **`site/src/pages/docs/ci.astro:232-246`, text `:662-680`**: the `doctor: true` workflow, "check out two commits… give the job the permissions".
   - Code: in CI, doctor stops with exit 2 when `.rasp/doctor.lock` is missing, even with only the default packs (`src/doctor/update.rs:64-71`). The page never mentions the lock.
   - Correct: "First run `rasp doctor update` and commit `.rasp/doctor.lock`; without it the step exits `2`."

2. **`site/src/pages/docs/env.astro:598-609`, `site/src/data/guides/env.ts:176`**: the built-in `env` task in `[pipelines.ci]`.
   - Code: without `--process`, only env files that exist are validated (`src/env/mod.rs:541-574`). Hosted CI normally has no `.env`, so a missing required variable passes.
   - Correct: "Where there is no `.env`, this checks no values. Use `rasp env check --process` there."

3. **`site/src/pages/docs/ci.astro:87`**: `rasp env check .env.example`.
   - Code: a named file is validated as a real env file (`src/env/mod.rs:508-559`). A required variable left empty is an error (`src/env/spec.rs:153-157`), so an example with blank secrets exits 1.
   - Correct: `rasp env check`, or `--process`.

4. **`site/src/pages/docs/i18n.astro:710`, `site/src/data/guides/i18n.ts:440` and table `:349-354`, `plugin/skills/rasp-i18n/SKILL.md:22`**: "no locale files found".
   - Code: this exits 0. The message appears only in the pretty format (`src/i18n/mod.rs:318-328`), so a GitHub Actions gate can pass without saying so.
   - Correct: add "The exit code is `0`; other formats do not print this message."

5. **`site/src/pages/docs/audit.astro:39`, `:1247`**: the example sets `baseline`; the text gives only the default.
   - Code: a baseline named in `rasp.toml` must exist, or the run exits 2 (`src/audit/mod.rs:608-626`). Only `site/src/data/guides/audit.ts:161` says so.
   - Correct: "A file named here must exist; create it with `--update-baseline`."

**Promises too much**

6. **`site/src/pages/docs/hooks.astro:81`, lead `:457-458`**: commands "see exactly what you are about to commit", "only staged content".
   - Code: only files that are both staged and edited again are set aside (`src/hooks/run.rs:1147-1157`). Untracked files and edits to unstaged files stay, so `tsc` or tests see them.
   - Correct: "Staged files are seen as staged. Other unstaged edits and new files stay in the work tree."

7. **`site/src/pages/docs/deployments.astro:119`, `site/src/data/guides/deploy.ts:84`**: a failure "says what is out now".
   - Code: only a failure before the deploy command does. Later failures say how to go back, or that no earlier release is known (`src/deploy/mod.rs:674-694`).
   - Correct: "A failure before the command says what is still out; a later one says how to go back, if rasp knows a way."

8. **`plugin/skills/rasp-deploy/references/hosts.md:80`**: `rollback` default is "the last good commit again".
   - Code: with `cloudflare-workers` and a known version, it is `wrangler rollback` (`src/deploy/mod.rs:737-744`). This contradicts `deployments.astro:136-140`.
   - Correct: "`wrangler rollback` for `cloudflare-workers`, otherwise the last good commit."

9. **`site/src/data/guides/ci.ts:39`**: `record = true` "does the same on every run".
   - Code: not inside GitHub Actions (`src/ci/record.rs:281-283`).
   - Correct: "…on every run outside GitHub Actions."

10. **`site/src/pages/docs/hooks.astro:35`, `site/src/data/guides/hooks.ts:10`**: tries `$RASP_BIN`, then the install path, then `PATH`.
    - Code: when set, `$RASP_BIN` is run with `exec` and no check (`src/hooks/install.rs:25`), so a wrong path fails the hook.
    - Correct: "When `$RASP_BIN` is set, only that is used."

**Undocumented behaviour**

11. **`site/src/pages/docs/pipelines.astro:530-533`, `site/src/pages/docs/deployments.astro:215-217`**: `serves`.
    - Code:
      - It fails when something already answers at the address (`src/pipeline/serve.rs:73-77`) and gives up after 120 s (`:12`).
      - It refuses `setup`, `inputs`, `outputs` and `cache = true` (`src/pipeline/graph.rs:143-153`).
      - It and its dependents are never cached (`src/pipeline/mod.rs:500-507`).
    - Correct: add these limits.

12. **`site/src/data/guides/deploy.ts:47`, `site/src/pages/docs/deployments.astro:234-236`**: `--if-new`, "safe in a hook or a script".
    - Code: a new commit with an unclean work tree exits 2 (`src/deploy/mod.rs:577-596`). In an agent session without `agents = true`, it deploys nothing and exits 0 (`:335-342`).
    - Correct: add both cases.

13. **`site/src/data/guides/deploy.ts:51`**: `--follow`.
    - Code: it refuses `branch = "*"` and needs a remote (`src/deploy/follow.rs:160-166`).
    - Correct: add "Needs one named branch and a git remote."

**Contradictions and smaller errors**

14. **`site/src/pages/docs/env.astro:22-23`**: without a schema, rasp checks "syntax and duplicate keys only".
    - Code: it also compares with `.env.example` (`src/env/mod.rs:591-631`), as `guides/env.ts:20` says.
    - Correct: "…syntax, duplicate keys and `.env.example`."

15. **`site/src/pages/docs/ci.astro:293-294`, `site/src/data/guides/init.ts:20`**: the workflow runs on pushes to `main`.
    - Code: it uses the default branch of `origin`; `main` is the fallback (`src/pipeline/init.rs:16-26`).
    - Correct: "…to your default branch."

16. **`site/src/data/guides/init.ts:154`**: exit `1` when `--local-ci` "finds no CI it can import".
    - Code: with no CI file at all it installs the hooks and can exit 0. It is 1 when a CI file exists but the import fails (`src/ci/mod.rs:114-132`).
    - Correct: "…when it finds CI files but cannot import them."

17. **`site/src/data/guides/init.ts:17`, `:45`, `site/src/pages/docs/agents.astro:192-196`**: the agent section is described as being about `rasp ci`.
    - Code: it also says to deploy only with `rasp deploy`, and only when asked (`src/agents/section.rs:18`).
    - Correct: name both rules.

**Coverage**

- **Read fully:**
  - Pages: `start`, `hooks`, `env`, `i18n`, `audit`, `ci`, `local-ci`, `deployments`, `pipelines`, `agents`, `doctor/index`.
  - Guides: `hooks`, `hook`, `env`, `i18n`, `audit`, `ci`, `deploy`, `tasks`, `run`, `plan`, `doctor`, `mcp`, `lsp`, `init`.
  - Skills: all six, with their references.
- **Only searched:** guides `grep`, `files`, `loc`.
- **Not read:** `doctor/rules/[...slug].astro`, `commands/[name].astro`. There is no separate editors page.
- **Read but not compared with code:** the `lsp` guide, most CI import rules, `doctor packs show/verify`, and most `rasp-search` flags.
- MCP tool names and arguments matched the code.
