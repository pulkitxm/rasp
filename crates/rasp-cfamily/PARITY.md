# Parity with clang-format

Reference tool: clang-format 23.1.8. Formatting has to be byte-identical, with the style files the projects really use.

## Status on 2026-12-22

| Measure                                                                                                      | Value                                                                        |
| ------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------- |
| Real files compared                                                                                          | 7,278 from 62 repositories                                                   |
| Identical                                                                                                    | 7,278                                                                        |
| Different                                                                                                    | 0                                                                            |
| Snippets from the unit tests of clang-format, in 7 predefined styles and 100 random option sets              | 48,182 identical, 0 different                                                |
| Files below 200 KB where the result of `rasp fmt` equals clang-format run until its output no longer changes | 7,202                                                                        |
| Speed                                                                                                        | `rasp fmt --check` takes about 1.14 times as long as clang-format, see below |
| Size added to the binary                                                                                     | 0.87 MB on 108.4 MB (0.8%), Linux x86-64, thin LTO                           |

4,195 of the 7,202 files below 200 KB needed changes and 2,895 were already formatted. On the other 112 both tools stop with the same message, because the style file does not cover Objective-C or has a key twice. Another 76 files are between 200 KB and 5.6 MB.

`rasp fmt` uses the crate. clang-format is no longer downloaded or started, and `tests/cfamily_parity.rs` compares 9 files in 20 styles with the official binary.

## Speed

The same 6,827 real files on 4 cores, three runs each, with an empty rasp cache:

| Command                                           | Wall time      | CPU time   |
| ------------------------------------------------- | -------------- | ---------- |
| `rasp fmt --check`                                | 24.8 to 26.4 s | 94 to 96 s |
| `clang-format`, 4 processes, 32 files per process | 22.3 to 22.9 s | 86 to 89 s |

rasp does more work in that time: it formats a changed file again until nothing changes and compares the code before and after. When the files have not changed since the last run, `rasp fmt --check` takes about 1 s.

## Files left out

- `rasp fmt` does not format `.m` files. The extension is shared with MATLAB, and rasp never sent them to clang-format. The comparison above includes 317 of them, through the crate.
- One file is not UTF-8 (`deps/tre/tests/retest.c` in redis). rasp reads only UTF-8 text.
- Four files are not in the count, because both tools run out of memory on them at 11 GB: the two copies of the single header `json.hpp`, `simdjson.h` and one generated CUDA kernel in flashinfer. rasp stops at the limits of `[limits]` in `rasp.toml` and leaves the file as it is.
- On one snippet clang-format crashes.

## Where rasp does more than one run of clang-format

clang-format is not stable: its output can change when it runs again. rasp repeats the formatting until nothing changes, so a second run never changes a file.

- 50 of the 7,202 files and 64 snippets need more than one run. In all of them the result is the text that clang-format itself settles on.
- On two of these files (`rb.h` in redis and `dc395x.h` in linux) clang-format switches between two layouts for ever. rasp takes the one that sorts first.
- On one snippet clang-format never settles. rasp reports it and leaves it as it is.

Before a file is written, rasp compares the tokens, comments and includes before and after. This refused no real file. It refused 27 snippets, all of them mistakes of clang-format 23.1.8 that change the code:

| Snippets | Mistake                                                        | Example                                                        |
| -------- | -------------------------------------------------------------- | -------------------------------------------------------------- |
| 10       | `<<<` in C++ is split into three operators                     | `a <<< b` becomes `a < < < b`                                  |
| 6        | without a space before assignments, `&` and `=` are joined     | `f(const A &) & = delete` becomes `f(A const &) &= delete`     |
| 6        | an include on a broken line, or two on one line, is torn apart | `#include \` with `"a.h"` on the next line loses the backslash |
| 5        | a line after a `#` inside braces is pulled into the directive  | `{# comment`, then `key: value}` becomes one line              |

Two more, found by hand:

- With `SpacesInAngles: true`, the CUDA call `kernel<<<n, m>>>(x)` becomes `kernel< < < n, m > > >(x)`.
- With a `Macros` entry, a comment between a macro and its `;` swallows the `;`.

A comment on the same line after the `}` of a namespace is replaced by `// namespace name`, also when it said something else. This is how the official tool works, so rasp does the same.

## Causes of differences

None known.

The checks of clang-tidy are a separate study: [CLANG_TIDY.md](CLANG_TIDY.md).

## Next

- Check the clang warnings and `bugprone` checks of [CLANG_TIDY.md](CLANG_TIDY.md) against the official tool before any of them is ported. None is started.

## Repositories

The files of each repository are picked by the hash of their path, up to 120 per repository.

| Repository               | Stars  | Commit         | Style file    | Files | Identical |
| ------------------------ | ------ | -------------- | ------------- | ----- | --------- |
| torvalds/linux           | 257532 | `c912c0c963de` | yes           | 120   | 120       |
| tensorflow/tensorflow    | 200291 | `56ff9075c6a4` | yes           | 120   | 120       |
| Genymobile/scrcpy        | 158797 | `3d624f8bab12` | none, so LLVM | 120   | 120       |
| ggml-org/llama.cpp       | 140151 | `cbaade73f347` | yes           | 120   | 120       |
| react/react-native       | 127195 | `6699960b46e3` | yes           | 120   | 120       |
| electron/electron        | 124460 | `54b8578b4db6` | yes           | 120   | 120       |
| godotengine/godot        | 122642 | `bcce1d90c2db` | yes           | 120   | 120       |
| microsoft/terminal       | 105717 | `0d7bbd04b477` | yes           | 120   | 120       |
| bitcoin/bitcoin          | 92514  | `b391b5ce5bf1` | in subfolders | 120   | 120       |
| opencv/opencv            | 92130  | `ca4c606f96a7` | none, so LLVM | 120   | 120       |
| obsproject/obs-studio    | 81413  | `8057a2e642bd` | yes           | 120   | 120       |
| redis/redis              | 78101  | `2ed6dc78a332` | in subfolders | 119   | 119       |
| tesseract-ocr/tesseract  | 78032  | `86c6c547f937` | yes           | 120   | 120       |
| ocornut/imgui            | 77579  | `0774d9816289` | none, so LLVM | 107   | 107       |
| protocolbuffers/protobuf | 72258  | `662e8c190ec6` | yes           | 120   | 120       |
| FFmpeg/FFmpeg            | 70096  | `e33b59575e3d` | none, so LLVM | 120   | 120       |
| git/git                  | 64896  | `dec13ab65fd1` | yes           | 120   | 120       |
| WerWolv/ImHex            | 56411  | `d07e36650676` | none, so LLVM | 119   | 119       |
| ClickHouse/ClickHouse    | 51666  | `0943b262e763` | yes           | 120   | 120       |
| nlohmann/json            | 51155  | `8b44d8c2e39f` | none, so LLVM | 119   | 119       |
| grpc/grpc                | 45522  | `c71593104a1f` | yes           | 120   | 120       |
| duckdb/duckdb            | 44243  | `1855fd574e9a` | yes           | 120   | 120       |
| curl/curl                | 43883  | `9fd1c2a1a646` | none, so LLVM | 120   | 120       |
| php/php-src              | 42028  | `1619b80bcad7` | in subfolders | 120   | 120       |
| aseprite/aseprite        | 41723  | `d961cbb156bd` | yes           | 120   | 120       |
| hyprwm/Hyprland          | 41032  | `f8f942563774` | yes           | 120   | 120       |
| google/googletest        | 39909  | `784e0bed0964` | yes           | 120   | 120       |
| google/leveldb           | 39639  | `29465588d3df` | yes           | 120   | 120       |
| google-ai-edge/mediapipe | 38271  | `67251e976f74` | none, so LLVM | 120   | 120       |
| FreeCAD/FreeCAD          | 36784  | `f8df2d86f668` | yes           | 120   | 120       |
| raysan5/raylib           | 36072  | `bb2c3a0dae54` | none, so LLVM | 120   | 120       |
| nginx/nginx              | 34573  | `85d351d17423` | none, so LLVM | 120   | 120       |
| SerenityOS/serenity      | 34101  | `8a1b92ca2186` | yes           | 120   | 120       |
| telegramdesktop/tdesktop | 33977  | `84e9aba253d7` | none, so LLVM | 120   | 120       |
| meta/rocksdb             | 32438  | `679fae075c43` | yes           | 120   | 120       |
| openssl/openssl          | 31764  | `6bff038d4c7b` | yes           | 120   | 120       |
| karpathy/llm.c           | 31757  | `f1e2ace65149` | none, so LLVM | 59    | 59        |
| meta/folly               | 30589  | `ab42fe727a92` | in subfolders | 120   | 120       |
| gabime/spdlog            | 29942  | `c8143c8df9ba` | yes           | 120   | 120       |
| ml-explore/mlx           | 29579  | `ea48aa88718d` | yes           | 120   | 120       |
| envoyproxy/envoy         | 29429  | `41dddb2e5244` | yes           | 120   | 120       |
| mongodb/mongo            | 28761  | `f7dd60b54d18` | yes           | 120   | 120       |
| libuv/libuv              | 27393  | `40cb258b5cdb` | none, so LLVM | 120   | 120       |
| fmtlib/fmt               | 26026  | `3c181ab82609` | yes           | 76    | 76        |
| SDWebImage/SDWebImage    | 25608  | `c3ad5e1a9bf5` | none, so LLVM | 120   | 120       |
| lvgl/lvgl                | 25438  | `3c5c764b6cef` | none, so LLVM | 120   | 120       |
| v8/v8                    | 25383  | `824aaa98c3c5` | yes           | 120   | 120       |
| simdjson/simdjson        | 24913  | `23287e0e839a` | yes           | 119   | 119       |
| blender/blender          | 24100  | `69822c6ed19f` | yes           | 120   | 120       |
| timescale/timescaledb    | 23995  | `dc8715d7935b` | yes           | 120   | 120       |
| postgres/postgres        | 23278  | `dee477fc3c25` | none, so LLVM | 120   | 120       |
| xbmc/xbmc                | 21656  | `09900b8f953f` | yes           | 120   | 120       |
| RPCS3/rpcs3              | 20669  | `717274790b95` | yes           | 120   | 120       |
| realm/realm-swift        | 16610  | `0c068fefaf25` | none, so LLVM | 120   | 120       |
| FLEXTool/FLEX            | 14664  | `dac6130e0c7a` | yes           | 120   | 120       |
| Instagram/IGListKit      | 13092  | `dc22d6399fc1` | none, so LLVM | 120   | 120       |
| deepseek-ai/DeepEP       | 10542  | `009ee50ae7f0` | none, so LLVM | 81    | 81        |
| sparkle-project/Sparkle  | 10092  | `ffb97ede285c` | yes           | 120   | 120       |
| TextureGroup/Texture     | 8184   | `d8aa8c796dd7` | yes           | 120   | 120       |
| flashinfer-ai/flashinfer | 7155   | `521ab0f3b76a` | yes           | 119   | 119       |
| KhronosGroup/MoltenVK    | 5964   | `5189f8de86ec` | none, so LLVM | 120   | 120       |
| meta/componentkit        | 5735   | `7344753038fb` | none, so LLVM | 120   | 120       |
