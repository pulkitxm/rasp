# What an independent reader found

For the session that works on this branch. Found by reading only: prove each point first. For 0.1.11 the session of wip-all-repairs-of-0-1-11 makes the repairs 1 and 2 at the same time; look at its state and make yours the same. Here for 0.2.0: 1, 2, 3, 4, 5, 7 and 11, one commit each with a test that fails without it; for 6 write the limit into the docs. Delete this file, finish with your report and READY.

Static reading only; line numbers are from `00f1e0b7a` unless noted. To check conflicts I ran `git merge-tree`, which wrote unreferenced objects into `.git`. No ref or file changed.

**Verdict:** (b) and (c) can ship. Hold (a) until finding 1 is repaired. (a) is not yet on `origin/release-0.1.11`.

## Repair before release

**1. Per-package fmt loses its cache in monorepos.** `src/pipeline/mod.rs:379`, `src/pipeline/around.rs:395`. Certain from the code.
- **Input:** `rasp.toml` at the top, `[tasks.fmt] step="fmt" workspaces=true`, 200 JS packages. Edit one translation `.json`.
- **Result:** fmt runs again in all 200. The comparison is with `node.dir`, so every `.json/.yaml/.toml` in the repository enters each key.
- The repository is also walked again after each round of finished tasks (`mod.rs:1399`).
- If a parallel task writes unignored JSON, the others report "not cached: files it reads changed".
- Lint of Python-only packages gets the same with `.toml` (`around.rs:383`).
- **Repair:** Tonight, compare fmt with `&loaded.root`, as schema does; the new tests should still hold. Later, follow only files that settings name.

**2. Any added, renamed or deleted file reruns lint.** `around.rs:54,59`. Certain.
- **Input:** `app/rasp.toml`, `app/README.md`; create `notes.txt` at the repository top.
- **Result:** every such lint step runs again, because the names of all files count.
- **Repair:** Count only whether link targets outside the project exist. At least limit the names to pages and images.

## Still cached although a file changed (all certain from the code, except as marked)

**3. fmt settings.** `around.rs:61,395-404`. These far changes are missed:
- `biome.json` extending `../far/base.jsonc` (`.jsonc` is not listed)
- `.prettierrc.mjs` importing `../far/base.mjs`
- a CSS-only project whose `biome.json` extends `../far/biome.json`
- Ruby `inherit_from` and Dart `include` (very likely)

**Repair:** Add `.jsonc`, and choose kinds by the settings files present, not by scripts. Add YAML for Ruby and Dart.

**4. Clippy.** `around.rs:44`, `src/pipeline/step.rs:210`. `.cargo/config.toml` above the project is read by `src/tools/rust/settings.rs:17`, but the key lists only files directly in the folders above. **Repair:** Add `.cargo/config.toml` and `.cargo/config` to the Rust kind.

**5. Scripts without an extension.** `around.rs:410`. `bin/deploy` sourcing `../../lib/common.sh` selects no shell kind. This matters only where shebang detection exists, so not on the release branch. **Repair:** Use `script::of_file` when choosing kinds.

**6. No git, submodule or nested repository.** `around.rs:143`. `top` is the project or the inner repository, so `../far/ruff.toml` outside it is never seen. 0.1.10 does the same. **Repair:** Hash the files that settings name, wherever they lie. Otherwise document the limit.

## Speed

**7. Project in a subfolder of a 100,000-file repository.** `around.rs:291`, `src/pipeline/scene.rs:385`.
- Nearly every language now walks the whole repository, and matching files are checked one after another. The first run hashes them all.
- Linux adds a watch per folder.
- Above 20,000 folders the witness gives up, so an unrelated temporary file can prevent caching (fairly sure).
- **Repair:** Check files in parallel. Keep one walk per run while folder marks are unchanged.

## Watch (`src/watch/mod.rs`, `fed86ae22`)

**8. Lost events keep the short wait (130).** When macOS or Windows drops events, the batch is `lost` with few paths and waits 40 ms, so a large checkout can still give several full runs. Fairly sure. **Repair:** Treat `lost` like `MANY`.

**9. Ignored files count towards 32 (128).** On macOS and Windows, events from `target/` or `.next/` are included. A save during a build waits 350 ms to 1 s; before, only event gaps under 40 ms held it. Certain. **Repair:** Count only watched files.

**10. "One or two runs" holds only for short bursts.** Gathering ends after 1 s, so a 10 s checkout gives several runs. It is not endless.

**11. run and watch differ.** Watch hears folders above without their subfolders (`src/watch/tree.rs:477`), so it never sees `../far/ruff.toml`. This is older than (b), but (a) makes it visible. **Repair:** Document it tonight; later watch files that settings name.

## Javadoc (`0e8ef11b4`)

**12. A tag over two lines.** `writer.rs:87`. `<p` newline `class="x">` at the start is now written with a raw newline. A `/**` comment loses its ` * ` on that line. In `///`, the line would become code, so the check probably refuses the file. No text is lost. **Repair:** Replace newlines inside tags with a space.

## Merging (a) with far-folders

(a) alone applies without text conflicts on both the far branch and the release:
- **`around.rs`, `hashed`:** keep `takes_ignored: false`.
- **`around.rs`, `beside`:** keep `hashes.get`, not `fresh`.
- **`mod.rs`, `kinds_outside`:** take (a)'s version, with the repair from finding 1.
- Keep both mechanisms: far follows manifests, (a) follows imports and settings.

Do not merge the whole review branch tonight. Its conflicts in the pipeline:
- **`cache.rs`, two places:** keep both `manifests` and `placed`.
- **`mod.rs`, `hashed`:** drop it. `kept.rs:72` must call `hash_folder`, because `hash_inputs` becomes test-only.
- **`mod.rs`, `node_key` and its `extra`:** use `Beyond`, `place_of` and `shared_by_packages(node, …)`.
- **`mod.rs`, `watch`:** use `Beyond` and remove the second upstream loop.

`workspaces/detect.rs`, `workspaces/mod.rs` and three `Cargo.toml` files also conflict.

## Found right

- `run`, `plan` and `--affected` share one key function.
- Projects at the repository top keep their lint and schema behaviour.
- Steps with `inputs` are untouched, and ignored folders stay out.
- Watch always starts within about a second of gathering, and uses a monotonic clock.
- I found no new endless loop and no new panic.
- Unfinished `p`, `li`, `dt` and `dd` tags keep their text, and the check now sees such losses.
- Both Javadoc commits have the same diff.
