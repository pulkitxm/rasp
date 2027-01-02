# What an independent reader found in the docs

For the session that writes the docs of 0.2.0 (this branch). Found by reading settings-with-review (de3b7e760): check each against the program, correct the ones that are still wrong here, and delete this file. Point 1 is better repaired in the code: a Prettier key that rasp does not know, `plugins` above all, has to keep the file, as it does for the other tools; if wip-review-config-and-migrate-1 has not done it, do it here with a test. Two more: pipelines.astro says in one paragraph that folders outside of the workspace do not count and in the next that they do (overrides, resolutions and [patch] count too), and the README still says that rasp config migrate covers only ESLint, Black, isort and Flake8. After that go through the pages and guides that the reader lists as not read, in the same way.

Checked by reading only, on `origin/settings-with-review` (de3b7e76). Paths are relative to `the repository`. Short names: pages are in `site/src/pages/docs/`, guides (`*.ts`) in `site/src/data/guides/`, skills in `plugin/skills/`.

## Can lose settings or break a run

1. **switching.astro:44, 155; config.ts:98, 130.** "Left out" means nothing needs to carry over, and a config with an unimported setting is kept.
   - Code: an unsupported Prettier key, `plugins` included, counts as "left out" (src/migrate/format.rs:255-257; key list at src/fmt/options.rs:281-311). `--remove-sources` can then delete the `.prettierrc`.
   - Correct: "Prettier options rasp never supported, such as `plugins`, are listed as left out and do not keep the file. Read those lines before `--remove-sources`."

2. **configuration.astro:133-135; maintaining-config.astro:511-513, 539-542; monorepos.astro:138, 141, 157.** Every table in a nested `rasp.toml` merges key by key.
   - `[lint.javascript]` is read from one file only (src/lint_javascript.rs:254-264, src/config.rs:1255-1274). A package that changes one rule loses the root's rules. lint.ts:293 says this correctly.
   - `[deadcode]` comes only from the nearest file that has it (src/config.rs:1234-1253). deadcode.ts:372 agrees.
   - Correct: add "Two tables do not merge: `[lint.javascript]` stands alone unless it has `extends = ["../rasp.toml"]` (repeat `exclude`), and `[deadcode]` comes from the nearest file that has it."

3. **deadcode.ts:649.** "Set `includeEntryExports` per workspace" when a framework's export is reported.
   - `rasp.toml` refuses that spelling (src/deadcode/settings.rs:53, 76). Setting it to true also reports more, not less.
   - Correct: "Add the file to `entry`. If `include_entry_exports = true` is set, set it to `false` under `[deadcode.workspaces."<folder>"]`."

4. **switching.astro:191.** Options in `.prettierrc` "and the other prettier config files" are imported.
   - Only six non-code names and the `package.json` key are (format.rs:26-33, 188-210). A top-level `prettier.config.js` is neither moved nor named (src/migrate/mod.rs:386-392).
   - Contradicts config.ts:50.
   - Correct: "Prettier configs in JSON, YAML or TOML; move a JavaScript or TypeScript one by hand."

5. **config.ts:50.** "A table that is already in `rasp.toml` is never changed."
   - `[fmt]` holding only `off`, `strict`, `shell`, `go`, `java`, `python` or `swift` gets new keys (format.rs:13; src/migrate/own.rs:108-115, 148-166). Biome rules are added to existing `[rules]` and `[[overrides]]` (src/migrate/native.rs:117-160).
   - Correct: "No value you set is overwritten; missing keys and rules can be added beside it."

## Wrong

6. **configuration.astro:33-35; overview.astro:309-310; rasp-config/SKILL.md:66.** Under `strict`, the `css-`, `html-` and `json-` rules stay off.
   - `json-syntax` and `json-duplicate-keys` are errors in both presets (src/rules.rs:271-284).
   - Contradicts configuration.astro:345 and rules/index.astro:81 ("most").
   - Correct: "Most `css-`, `html-` and `json-` rules stay off; `json-syntax` and `json-duplicate-keys` are errors in both presets."

7. **configuration.astro:214-215; maintaining-config.astro:372-374.** In `rasp lint`, `exclude` covers ruff.
   - It covers every linter (src/oxlint.rs:473, src/tools/mod.rs:2679-2687).
   - Contradicts configuration.astro:492 and raspignore.astro:244.
   - Correct: "…and `rasp lint`, for every language."

8. **configuration.astro:110-111.** "All globs in the config are relative to" the nearest config's folder.
   - Most are anchored to the file that holds them (src/config.rs:1043-1069), as lines 157-164 say.
   - Correct: "Paths in the output are relative to it; most globs start at the folder of the config that holds them."

9. **fmt.ts:479.** The first run "downloads its formatter", and a failed download exits 2.
   - Contradicts fmt.ts:64 and languages.astro:253. All managed tools I found are linters (src/tools/mod.rs:2510-2537).
   - Correct: delete the bullet.

10. **languages.astro:19.** `[fmt]`, and "without" it a Prettier config or `biome.json`.
    - Those files are still read under `[fmt]`, which only overrides the keys it sets (src/fmt/discover.rs:937-1040).
    - Correct: "`[fmt]` on top of a Prettier config, `biome.json` or `.editorconfig`."

11. **maintaining-config.astro:73; deadcode.astro:73-74; rasp-migrate/SKILL.md:14.** One `rasp.toml` replaces or holds every tool's config.
    - Black, isort and Flake8 go to ruff's config (src/migrate/python.rs:73-82). Python and Rust dead-code settings stay in `pyproject.toml` and `Cargo.toml` (deadcode.astro:130-132).
    - Correct: "holds most settings; ruff and the Python and Rust dead-code checks keep their own files."

12. **rasp-migrate/SKILL.md:17; references/tools.md:7, 18.** Biome's lint rules go to `[lint.javascript]`.
    - CSS, HTML and JSON rules go to `[rules]` and `[[overrides]]` (native.rs:117-160; config.ts:65).
    - Correct: add that.

13. **fmt.ts:194-195** (list in `site/src/data/fmt.ts`:38-45). The precedence list puts Prettier above Oxfmt.
    - In one folder, Oxfmt is tried first (discover.rs:717), as its own entry says.
    - Correct: swap them.

14. **configuration.astro:1295; lint.ts:289.** `[lint.python]` is "the one open table".
    - `lint.javascript.settings` is open too (lint_javascript.rs:70-72).
    - Correct: "The open tables are `[lint.python]` and `[lint.javascript.settings]`."

15. **configuration.astro:1286.** Suppressions apply to native rules.
    - Not to `max-file-size` or `lockfile-conflict`, as `rules/[id].astro`:21, 106 says.
    - Correct: add "except these two".

16. **config.ts:90.** Configs in lower folders "are named in the output".
    - Only five are, then a count (mod.rs:34, 393-399).
    - Correct: "The first five are named, the rest counted."

## Missing

17. **`[deploy]`** is a top-level table (src/config.rs:335) but is absent from configuration.astro:310-317 and 1054-1270. Add it with a link to Deployments.
18. **monorepos.astro:142-143** omits `fmt.exclude` and the `[spell]` lists (src/config.rs:1559-1584), which configuration.astro:152-164 has.
19. **maintaining-config.astro:539-550** does not place `[spell]`, `[deadcode]`, `[check]` or `[deploy]`.
20. **configuration.astro:1099** omits `deny_warnings` under `[lint]` (src/config.rs:425); only lint.ts:217 has it.

Apart from item 3, I found no example the code refuses. The "21 rules take options" figure is right.

## Coverage

- **Read fully:**
  - Pages: configuration, maintaining-config, raspignore, switching, deadcode, monorepos, overview, schemas, rules/index, rules/[id], examples (not its fixture files).
  - Guides: config, rules, spell, deadcode, lint, fmt, schema.
  - README, nine skills (rasp, -config, -migrate, -deadcode, -monorepo, -setup, -ci, -hooks, -tasks).
- **Read in part:** languages (the end only for settings), index (a few lines skipped), check.ts (almost all), init.ts (opening), `data/rules.ts` (no-comments and the start of secrets).
- **Not read:** start, hooks, env, i18n, audit, ci, deployments, pipelines and doctor pages; the remaining guides; skills rasp-audit, -deploy, -doctor, -env, -i18n, -search.
- **Code not fully read:** src/python.rs, src/migrate/biome.rs, src/tools. Engine-specific claims in lint.ts, fmt.ts and languages are mostly unchecked.
