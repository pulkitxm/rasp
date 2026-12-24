# Sweep on macOS, 2026-12-24

`eval/sweep.py repo` on 19 pinned public repos from `eval/repos.toml`, the least-starred repo of each language, one at a time on an Apple Silicon Mac. rasp was built from main at 591a6b33e with the release profile, thin LTO and 16 codegen units, and ran with 4 threads.

| repo | language | files | rewritten by fmt | second fmt rewrote | fmt --check after fmt | lint tool failures |
| --- | --- | ---: | ---: | ---: | --- | --- |
| Blankj/AndroidUtilCode | Java | 298 | 297 | 0 | 0 | |
| coil-kt/coil | Kotlin | 66 | 36 | 0 | 0 | |
| erusev/parsedown | PHP | 73 | 71 | 0 | 0 | |
| firebase/flutterfire | Dart | 1829 | 345 | 0 | 2 | |
| google/leveldb | C++ | 143 | 83 | 0 | 0 | |
| kean/Nuke | Swift | 428 | 420 | 0 | 0 | |
| mattermost/mattermost-mobile | TypeScript | 4262 | 4082 | 0 | 2 | sqruff: 2 SQL files not ANSI |
| meta/zstd | C | 490 | 442 | 0 | 2 | clang-tidy: 2 .inl fragments |
| ppy/osu | C# | 135 | 130 | 0 | 0 | |
| pypa/pip | Python | 464 | 109 | 0 | 0 | |
| reactjs/react.dev | JavaScript | 216 | 42 | 0 | 0 | |
| rogchap/wombat | Svelte | 100 | 80 | 0 | 0 | go vet: modules offline |
| serde-rs/serde | Rust | 225 | 13 | 0 | 0 | clippy: crates offline |
| sidekiq/sidekiq | Ruby | 92 | 49 | 0 | 0 | |
| spf13/cobra | Go | 58 | 16 | 0 | 0 | go vet: modules offline |
| tailwindlabs/tailwindcss.com | MDX | 168 | 0 | 0 | 0 | |
| tj/n | Shell | 32 | 23 | 0 | 0 | |
| vuejs/docs | Vue | 349 | 97 | 0 | 0 | |
| zio/zio | Scala | 674 | 486 | 0 | 0 | |

No command crashed or timed out, and a second `rasp fmt` changed nothing in any repo.

`fmt --check` exits 2 after `fmt` when files could not be formatted. In meta/zstd those are `doc/zstd_manual.html` (`<b><pre></b>`, which prettier also rejects) and `tests/libzstd_builds.sh` (`#!/bin/sh` but uses `${BASH_SOURCE[0]}`); rasp leaves both untouched.

The lint tool failures are reported, not hidden: go vet and clippy need modules the offline sweep does not download, sqruff cannot parse two SQL files as ANSI SQL, and clang-tidy cannot lint include fragments on their own (fixed on branch clang-tidy-inl).
