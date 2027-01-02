# What an independent reader found

For the session that works on this branch. Found by reading only: prove each point first. Repair 1, 2, 3 and 5, each with a test that fails without it, and write 4 into the paragraph for the release notes; 6 and 7 when there is time. For 2 decide for a warning. Then move the work onto origin/wip-settings-with-all-reviews (later settings-with-all-reviews), the new base of 0.2.0. Delete this file, finish with your report and READY. The contents of 0.2.0 freeze on Sunday at 06:30.

**Yes, it can go into 0.2.0 once findings 1, 2, 3 and 5 are repaired and finding 4 is in the release notes.**

This comes from reading only; nothing was built or run. I ran `git merge-tree --write-tree` twice, which adds unreferenced objects to the git store but changes no ref, index or file. Paths are relative to `the repository`. The base is `5a9b02bf9`.

## Findings by weight

**1. Broken YAML containing a template mark ends green (category 4)**
- **Where:** `src/tools/yaml/check.rs:76`, `src/tools/yaml.rs:74`
- **Input:** a composite `action.yml` with `run: echo ${{ inputs.name }}` and an unclosed quote elsewhere. Ansible playbooks and Taskfiles with quoted `"{{ x }}"` are the same.
- **What happens:** any parse error becomes "template", skipped by design, so it passes even with `--strict`. The embedded shell check also swallows the error (`src/tools/shell/embedded/pipelines.rs:65`), and actionlint reads only `.github/workflows`.
- **Sure:** very.
- **Repair:** Accept a file as a template only if the mark stands outside quotes and comments and is not `${{`. Otherwise report `yaml/syntax`, and add a broken `action.yml` as a test.

**2. `yaml/syntax`, on by default as an error, refuses files that other tools accept (category 2)**
- **Where:** `src/tools/yaml/check.rs:79-87`. The repo's own exception list shows it at `src/tools/yaml/parity.rs:164-170`.
- **Input:** `- args: [\n  "a"\n]`, with the closing bracket under the dash. Quoted text whose later lines are indented too little is the same.
- **What happens:** error, exit 1. The recorded yamllint run accepts the bracket case. `rasp fmt` repairs the quoted case (`crates/rasp-oxc-formatter-yaml/src/format.rs:66`), so fmt reads a file that lint calls invalid.
- **Sure:** very for the report. That PyYAML and kubectl accept these files is my own knowledge, not tested.
- **Repair:** Report these two indentation cases as `warn`, or under a separate rule that is off by default. Add both inputs as tests.

**3. `comments` and `braces` contradict `rasp fmt` (category 3)**
- **Where:** `src/tools/yaml/config.rs:235` wants two spaces before `#`, but `crates/rasp-oxc-formatter-yaml/src/comments.rs:245` writes one. `config.rs:162-173` allows no space inside braces, but fmt writes `{ a: 1 }`.
- **Input:** `a: 1  # c`
- **What happens:** fmt writes one space and lint reports it every time. Both rules are off by default, but `rasp config migrate` from `extends: default` turns them on, `braces` as an error. The docs mention only `braces`.
- **Sure:** very.
- **Repair:** Default both values to 1, or have the migration write them and name both in the docs. Add a test that fmt output passes the rules, as Markdown has.

**4. Existing projects can fail after the update (category 5)**
- **Where:** `src/tools/yaml/config.rs:321-351`
- **Input:** a duplicate key in any YAML file, or a deliberately broken `tests/fixtures/invalid.yaml`.
- **What happens:** exit 1 where 0.1 was green. Files rasp cannot read or nested over 500 levels now also fail `--strict`. Only `syntax` and `duplicate-keys` are on; the other 27 YAML rules and all Markdown rules are off.
- **Sure:** very.
- **Repair:** Name both rules and their off switch in the release notes. Or ship them as `warn` in 0.2.0.

**5. Conflicts with `origin/settings-with-review` (category 8)**
- **Text conflicts:** `src/cli.rs` (~203), `tests/config_migrate.rs` (~815), `site/src/pages/docs/overview.astro` (~163).
- **Silent conflict:** that branch names nested configs it did not import, from a list in its `src/migrate/mod.rs:36-45`. The list lacks yamllint and markdownlint.
- **Input:** `apps/x/.yamllint`
- **What happens:** the file is ignored without a word.
- **Sure:** very for the text conflicts, fairly for the silent one. I did not check that the merged tree compiles.
- **Repair:** Keep both sides, with the tool names in the same order in the help, the overview and the "Found no" message, because a test there compares them. Add both tools' file names to that list.

**6. One marker turns off checks for the whole file (category 4)**
- **Where:** `src/tools/yaml/check.rs:92-95`, `337-338`
- **Input:** `# {{ if .X }}` plus a duplicate key.
- **What happens:** green, duplicate not reported. This is intended and tested.
- **Sure:** very.
- **Repair:** Keep reporting duplicates outside the control blocks. This can wait.

**7. Small quadratic spots, only with Markdown rules on (category 6)**
- **Where:** `src/tools/markdown/links.rs:221-256`, `src/tools/markdown/names.rs:86`, `crates/rasp-markdown/src/record.rs:621`
- **Input:** thousands of unclosed `<br>` with bare URLs (MD034).
- **What happens:** each tag scans all later siblings.
- **Sure:** medium, not measured.
- **Repair:** Index closing tags once per parent. Add a growth test.

## No fault found

- **(1) Fixes:** no YAML or Markdown rule has a fix, so `--fix` changes nothing.
- **(2) Everyday files:** `pnpm-lock.yaml` and Helm templates are skipped, and repeated `<<` is allowed. Markdown rules do not read `.mdx`.
- **(6) Recursion and multi-byte text:** I found no unlimited recursion and no multi-byte panic.
- **(7) GPL:** nothing looks copied. Rule names and defaults follow yamllint, while the messages are worded independently. The origin of the test inputs cannot be proven from the repository.
