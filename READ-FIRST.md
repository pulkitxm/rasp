# What an independent reader found

Your part is U, origin/wip-upgrade-to-0-2-0-5: points 7 and 8, and the results that are missing in the report: updating real projects from 0.1.9, 0.1.10 and, from tonight on, 0.1.11. Found by reading only: prove each point first, then one commit for each repair with a test that fails without it. Afterwards move the work onto origin/wip-settings-with-all-reviews (later settings-with-all-reviews), the new base of 0.2.0, and follow the reader's table where both repair the same. Delete this file, finish with your report and READY. The contents of 0.2.0 freeze on Sunday at 06:30.

Read by code only; nothing was built or run. READ-FIRST.md arrived on review-config-and-migrate-1 while I was reading, and the new base moved to `778f0d058`. I used both.

One slip: I ran `git merge-tree --write-tree` twice. It left unreferenced objects in `.git`, but changed no file or ref.

B = migrate-battle-5, U = upgrade-to-0-2-0-5, R = review-config-and-migrate-1, N = settings-with-all-reviews. N already holds R's migrate repairs and improves on them, so take R's side from N.

## Verdict
- **B: yes**, after 1–6 and the merge list. As it stands, no.
- **U: yes**, after 7–8 and the merge. Its report has no results yet, so "the update is safe" is unproven.

## B
**1. A failed ESLint step blocks its own retry.** `src/migrate/eslint.rs:738`, `:821`. Certain.
- Input: `eslint.config.js` with packages not installed, plus `.oxlintrc.json`, `--remove-sources`.
- `.oxlintrc.json` still moves and is deleted. After installing and rerunning as advised, rasp refuses because `[lint.javascript]` has other settings. Comments in `.oxlintrc.json` are lost too.
- Repair: When the ESLint step fails, hold back the oxlint move. Let the other tools go on.

**2. Flake8's excludes still switch the formatter off.** `src/migrate/python.rs:159`. Certain.
- Input: `.flake8` with `exclude = tests`, no `[tool.black]`.
- It becomes `extend-exclude`, so `rasp fmt` skips `tests`. This is only "left out", and `.flake8` goes.
- Repair: With no config for the other tool, write `lint.exclude` or `format.exclude`. Use the top level only for globs both tools list.

**3. A Prettier config with a plugin parser is deleted.** `src/migrate/format.rs:297`. Certain.
- Input: `plugins` plus an override with `parser: "go-template"`. The base kept this file.
- Repair: Count unknown parsers and `plugins` as lost. The test should assert that the file stays.

**4. The way back can restore the wrong file.** `src/migrate/mod.rs:292-312`. Certain.
- Input: committed `package.json` with `eslintConfig` and `knip`. The second step stores the half-edited file, and its command restores it without `eslintConfig`.
- From a subfolder, `> .prettierrc` writes into that subfolder.
- Repair: Store the originals once, before the first step. Print a command with `git -C` and a full path.

**5. Copies in git.**
- They hold whole files, so uncommitted tokens in `pyproject.toml`, `tox.ini` or `package.json` stay in `.git`, also when the proof then fails.
- A normal push does not send them; copying `.git` does. Each is stored once per content, and git by default prunes them after about two weeks.
- Repair: Store only after the proof. Say in the docs that copies expire and may hold secrets.

**6. Docs.** `site/src/data/guides/config.ts:163` says rasp stops when `.oxlintrc.json` has comments; B goes on. "git still has them" (`switching.astro:53`) is true only until pruning.

## U
**7. Checks silently less.** `src/rules.rs`. Certain.
- `:1017`: `//#include "old.h"` or `//#if DEBUG` in C, C++ or Swift now passes `no-comments`. Limit this to markup, scripts and styles.
- `:1005`: `// ignore:old` passes in every language. Limit it to Dart.
- `:1987`: a locale file with `"comment"` twice as text loses one silently. Allow only `//` and the `_`/`$` names.

**8. Wrong file and line named.** `src/config/place.rs:134`. Likely.
- Input: root `[[overrides]]` with `secrets = 3`, package `[[overrides]]` with `secrets = "off"`. The package line is blamed.
- Repair: Without an exact match, name a line only if one file matches. Add a two-file test.

The added skill hashes match v0.1.9 and v0.1.10.

## Same repair, two ways

| Input | Right | Take |
| --- | --- | --- |
| `[mypy]  # strict` below `[flake8]` | N; B deletes mypy | N's `ini.rs` |
| Comment, blank line, next section | N; B drops the comment | N |
| Black `^/docs/`, `_pb2\.py$` | N | N's `exclude_globs` |
| Black-only or Flake8-only excludes | B | B's `exclude`, with 2 |
| `[flake8]` in `setup.cfg` and `.flake8` | N; B's second run imports the unread one | `the_one_in_use`, plus B's local-plugins loop |
| Only `pycodestyle.max-line-length` set, second run | N | both width checks |
| `prettier` key plus `.prettierignore` | N | `KeyAndFiles` |
| `prettier.config.mjs`, missing shared config | B | B's `prettier_config` |
| knip key, knip code | both | B's filter, then N's position stripping |

## Conflicts with N
**B, text:**
- `config.ts`: B's exit codes plus N's `.swift-format` sentence.
- `src/fmt/mod.rs`: all names.
- `format.rs` (4 places): B's structure, N's `notes`, `KeyAndFiles`; drop `CODE_OF_PRETTIER`.
- `ini.rs` (2), `knip.rs` (2), `python.rs` (1): as in the table.

**B, silent:**
- `mod.rs` will not compile: `remove_source` lacks a `KeyAndFiles` arm, and `taken_out` calls it with two arguments.
- "kept [section]… cannot tell where it ends" would gain a false "brings it back".
- These tests will go red: B's `ini.rs` comment test, B's `not read .flake8` line, N's `a_prettier_config_in_javascript_is_named`.

**U, text:** only `src/comments/every.rs`. Take N's, drop `is_data`, keep U's tests.

B and U also both add `WORK-REPORT.md`.

## Rest
- **Update from 0.1.10:** `json-duplicate-keys` is a new error in `recommended`, so a green project can fail, with a clear message. I found no removed setting, but did not compare every table.
- **Panics:** none found. B's exit 2 can now follow a partial move; the docs say so.
- **Tests:** none loosened. B's copy test covers one tool from the top folder, so it misses 4.
- **Still open in B and N:** R's READ-FIRST points 1, 4, 5, 6, 7 and 9. Repair 1 and 6 before the freeze: 1 loses rule options, 6 leaves an unproven move after Ctrl-C.
