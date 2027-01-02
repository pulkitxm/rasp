# What an independent reader found

Your part is F2, origin/wip-fuzz-the-programs: points A, B and C in any case, then D, E and I. Found by reading only: prove each point first, then one commit for each repair with a test that fails without it. Afterwards move the work onto origin/wip-settings-with-all-reviews (later settings-with-all-reviews), the new base of 0.2.0. Delete this file, finish with your report and READY. The contents of 0.2.0 freeze on Sunday at 06:30.

By reading only; nothing was run. Base of both branches: 5a9b02bf9. F1 = `wip-fuzz-before-0-2-0`, F2 = `wip-fuzz-the-programs`, N = `wip-settings-with-all-reviews`.

## In v0.1.10: candidates for tonight

I did not test whether these apply to the tag.

**Lose or change text**
1. **setup.cfg:** `config migrate --remove-sources` with `[flake8]` then `[metadata] # mine` deletes `[metadata]`. Take N's a10b318db or F2's a0a7a7569.
2. **Biome style:** `import { a } /* tea */ from "a"` loses the comment, exit 0. Take N's 4f2c6808d, which also covers CSS, JSON and GraphQL; F1's 7235a755c covers only scripts.
3. **Hooks:** simultaneous runs lose unstaged edits. F2 409c821c4.
4. **Javadoc (neighbour, in neither branch):** `/// a</p b <i>c` loses text. N f0a4bf582.

**Stay green**

5. **Task cache:** truncated or mixed outputs are called cached. F2 b06bfb481, 123bb8e9f, 419b54a29; see finding A.
6. **Dangling `rasp.toml` link:** ignored, exit 0. F2 d87fd06a1.
7. **`schema validate`:** an unreadable document is passed over. F2 74c469db5.
8. **Lychee settings in a manifest:** old results are reused. F2 e750aa3d2.

Also released: a second deploy runs beside an orphaned one (c671a8214). Not released: the HTML/JSX attribute fault and the migration proofs.

## Findings

**A. F2 123bb8e9f/419b54a29, `src/pipeline/mod.rs:1430`** (high; also in 0.1.10)
- Cached outputs are restored before the turn is taken (line 1447).
- Input: `pass_env = ["MODE"]`. `MODE=a rasp run build` is running; `MODE=b rasp run build` hits the cache and overwrites `out.txt`. The first run can then store b's output under a's key. A cache hit beside an orphaned command has the same gap.
- Repair: take the turn and check for an orphan before `cached()` for every task with outputs. Release it after the restore.

**B. F2 fd9c8d8e7/6bb26b91c merged with N, `src/migrate/mod.rs:279`, `src/migrate/stopped.rs:84`** (high)
- N writes CRLF files through `engine::like`, but F2 compares the disk with the unconverted text.
- Input: a CRLF `rasp.toml` and a failing proof. Restore says "changed in the meantime" and leaves the unproven settings. `stopped.rs` also puts a symlinked config back as a plain file, while N restores the link.
- Repair: store the converted text in `after`, and the link target in both structures. Test CRLF and symlinks with a failed and a stopped proof.

**C. F2 6bb26b91c, `src/migrate/biome.rs:916,933`** (high)
- `turn_off` rewrites the config after the guard noted its text. SIGTERM after that leaves the half-moved settings; `biome.json` survives.
- Repair: renew the guard's `after` text following `turn_off`. Add a stop test at that point.

**D. F2 d87fd06a1, only `rasp.toml` repaired** (high; also in 0.1.10)
- A dangling `.prettierrc` is still skipped at `src/fmt/discover.rs:708`, so `rasp fmt` rewrites files with other settings. Dangling `.editorconfig` and `ruff.toml` look the same (medium).
- Repair: use `has_entry` there and report the missing target. Share one helper.

**E. F2 409c821c4, `src/hooks/run.rs:1174-1176`** (medium, narrow race)
- If another run puts its edits back between the two checks, this run sees nothing partial and `stage_fixed` may stage unstaged edits.
- Repair: hold one file lock from before `partly_staged` until put-back. Keep the folder only for crash recovery.

**F. F1 d3ed45cc7, `crates/rasp-biome-rules/src/html.rs:98`** (medium-high)
- `<input class=s⏎ autofocus/>` becomes `<input class=s/>`, so the class is `s/`. Both texts end in `s`, which switches the space off.
- Repair: apply that exception only when the shared character is a quote. Add this input to the test.

**G. F1 7235a755c, `src/fmt/biome.rs:125`** (high)
- Line ends are now detected on normalised text. With `end_of_line = "auto"`, a CRLF file with one lone CR becomes LF throughout.
- Repair: drop the commit for N's version, which reads the original text. Keep its tests where N's output agrees.

**H. F1 42815cad7, `crates/rasp-java/src/check.rs:374`** (high)
- `/// a</p b⏎/// c> d`: the check skips everything up to `>`, so lost words go unseen.
- Repair: take N's `tag_end` and keep F1's joining of lines. Add this input.

**I. F2 d61ae04e2, `crates/rasp-write/src/pipe.rs`** (high, minor)
- A pipe whose writer needs over two seconds is now refused.
- Repair: document it or lengthen the wait.

## Other commits

- **Cause repaired, no further fault seen:** F1 b65680c23, fcd1ad663, 3beeeeeb4; F2 bcabb58e5, 77f657159, b380eb139, d8b0fbe85, d8602fdf2, c8c677122, 2c16579b6, cd3064f92, ddbd50a52.
- **Partial:** 84c0484ea: non-ASCII C strings and long comments still hit the time limit. a9fb2ab4d: a changed override is still appended.
- **Tests:** most should fail without their repair. The hook and SIGTERM tests depend on timing, the "cannot remove" test passes silently as root, and `Edited::between` has no direct test.

## Overlap with N

- **Repaired twice, take N:** 7235a755c (4f2c6808d), d430f4ef6 with its fixup 694270ae1 (a9d3d0fa0), and the `ini.rs` part of a0a7a7569 (a10b318db).
- **Still needed:** d3ed45cc7. N's parse check misses `<imgid="a"/>`; refit it into `change_between`.
- **Merge by hand:** `src/migrate/mod.rs`, `own.rs`, `biome.rs`, `eslint.rs`, and Java `check.rs`.
- **Lighter:** `config.rs`, `engine.rs`, `pipeline/mod.rs`, `watch/depends.rs`, `hooks/migrate.rs`.

## Verdict for 0.2.0

- **F1: yes**, after F and H, with 7235a755c and d430f4ef6/694270ae1 dropped.
- **F2: yes**, after A, B and C. D and E can follow. Its report says the full checks (clippy, Windows, all tests) are unfinished; they must pass first.
