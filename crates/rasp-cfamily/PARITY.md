# Parity with clang-format

Reference tool: clang-format 23.1.8, the version rasp downloads today. Formatting has to be byte-identical, with the style files the projects really use.

## Status on 2026-12-22

| Measure                                                                                         | Value                               |
| ----------------------------------------------------------------------------------------------- | ----------------------------------- |
| Real files compared                                                                             | 6,529 from 57 repositories          |
| Identical                                                                                       | 6,529                               |
| Different                                                                                       | 0                                   |
| Snippets from the unit tests of clang-format, in 7 predefined styles and 100 random option sets | 48,185 identical, 0 different       |
| Speed against clang-format                                                                      | not measured on a quiet machine yet |
| Size added to the binary                                                                        | not measured yet                    |

3,771 of the 6,529 files needed changes, the others were already formatted.

The crate is not used by any rasp command yet.

## Causes of differences

None known. On 6 of the snippets clang-format itself crashes.

## Next

- Files above 200 KB and the last five repositories.
- Stable output: a second run has to change nothing, also where clang-format is not stable.
- The check that formatting does not change the meaning of the code, on all files.
- Speed and binary size.
- Use the crate for `rasp fmt` and remove the download of clang-format.

## Repositories

The files of each repository are picked by the hash of their path, up to 120 per repository.

| Repository               | Stars  | Commit         | Style file    | Files | Identical |
| ------------------------ | ------ | -------------- | ------------- | ----- | --------- |
| tensorflow/tensorflow    | 200291 | `56ff9075c6a4` | yes           | 120   | 120       |
| Genymobile/scrcpy        | 158797 | `3d624f8bab12` | none, so LLVM | 120   | 120       |
| ggml-org/llama.cpp       | 140151 | `cbaade73f347` | yes           | 117   | 117       |
| react/react-native       | 127195 | `6699960b46e3` | yes           | 120   | 120       |
| electron/electron        | 124460 | `54b8578b4db6` | yes           | 119   | 119       |
| godotengine/godot        | 122642 | `bcce1d90c2db` | yes           | 120   | 120       |
| microsoft/terminal       | 105717 | `0d7bbd04b477` | yes           | 120   | 120       |
| bitcoin/bitcoin          | 92514  | `b391b5ce5bf1` | in subfolders | 119   | 119       |
| opencv/opencv            | 92130  | `ca4c606f96a7` | none, so LLVM | 120   | 120       |
| obsproject/obs-studio    | 81413  | `8057a2e642bd` | yes           | 120   | 120       |
| tesseract-ocr/tesseract  | 78032  | `86c6c547f937` | yes           | 120   | 120       |
| ocornut/imgui            | 77579  | `0774d9816289` | none, so LLVM | 99    | 99        |
| protocolbuffers/protobuf | 72258  | `662e8c190ec6` | yes           | 120   | 120       |
| FFmpeg/FFmpeg            | 70096  | `e33b59575e3d` | none, so LLVM | 120   | 120       |
| git/git                  | 64896  | `dec13ab65fd1` | yes           | 120   | 120       |
| WerWolv/ImHex            | 56411  | `d07e36650676` | none, so LLVM | 115   | 115       |
| ClickHouse/ClickHouse    | 51666  | `0943b262e763` | yes           | 120   | 120       |
| nlohmann/json            | 51155  | `8b44d8c2e39f` | none, so LLVM | 119   | 119       |
| grpc/grpc                | 45522  | `c71593104a1f` | yes           | 118   | 118       |
| duckdb/duckdb            | 44243  | `1855fd574e9a` | yes           | 119   | 119       |
| curl/curl                | 43883  | `9fd1c2a1a646` | none, so LLVM | 120   | 120       |
| php/php-src              | 42028  | `1619b80bcad7` | in subfolders | 118   | 118       |
| aseprite/aseprite        | 41723  | `d961cbb156bd` | yes           | 120   | 120       |
| hyprwm/Hyprland          | 41032  | `f8f942563774` | yes           | 120   | 120       |
| google/googletest        | 39909  | `784e0bed0964` | yes           | 117   | 117       |
| google/leveldb           | 39639  | `29465588d3df` | yes           | 120   | 120       |
| google-ai-edge/mediapipe | 38271  | `67251e976f74` | none, so LLVM | 120   | 120       |
| FreeCAD/FreeCAD          | 36784  | `f8df2d86f668` | yes           | 120   | 120       |
| raysan5/raylib           | 36072  | `bb2c3a0dae54` | none, so LLVM | 32    | 32        |
| nginx/nginx              | 34573  | `85d351d17423` | none, so LLVM | 120   | 120       |
| SerenityOS/serenity      | 34101  | `8a1b92ca2186` | yes           | 120   | 120       |
| telegramdesktop/tdesktop | 33977  | `84e9aba253d7` | none, so LLVM | 119   | 119       |
| meta/rocksdb             | 32438  | `679fae075c43` | yes           | 117   | 117       |
| openssl/openssl          | 31764  | `6bff038d4c7b` | yes           | 119   | 119       |
| karpathy/llm.c           | 31757  | `f1e2ace65149` | none, so LLVM | 59    | 59        |
| meta/folly               | 30589  | `ab42fe727a92` | in subfolders | 120   | 120       |
| gabime/spdlog            | 29942  | `c8143c8df9ba` | yes           | 120   | 120       |
| ml-explore/mlx           | 29579  | `ea48aa88718d` | yes           | 120   | 120       |
| envoyproxy/envoy         | 29429  | `41dddb2e5244` | yes           | 119   | 119       |
| mongodb/mongo            | 28761  | `f7dd60b54d18` | yes           | 118   | 118       |
| libuv/libuv              | 27393  | `40cb258b5cdb` | none, so LLVM | 120   | 120       |
| fmtlib/fmt               | 26026  | `3c181ab82609` | yes           | 73    | 73        |
| SDWebImage/SDWebImage    | 25608  | `c3ad5e1a9bf5` | none, so LLVM | 120   | 120       |
| lvgl/lvgl                | 25438  | `3c5c764b6cef` | none, so LLVM | 113   | 113       |
| v8/v8                    | 25383  | `824aaa98c3c5` | yes           | 118   | 118       |
| simdjson/simdjson        | 24913  | `23287e0e839a` | yes           | 119   | 119       |
| blender/blender          | 24100  | `69822c6ed19f` | yes           | 120   | 120       |
| postgres/postgres        | 23278  | `dee477fc3c25` | none, so LLVM | 118   | 118       |
| xbmc/xbmc                | 21656  | `09900b8f953f` | yes           | 120   | 120       |
| RPCS3/rpcs3              | 20669  | `717274790b95` | yes           | 120   | 120       |
| FLEXTool/FLEX            | 14664  | `dac6130e0c7a` | yes           | 119   | 119       |
| Instagram/IGListKit      | 13092  | `dc22d6399fc1` | none, so LLVM | 120   | 120       |
| deepseek-ai/DeepEP       | 10542  | `009ee50ae7f0` | none, so LLVM | 81    | 81        |
| TextureGroup/Texture     | 8184   | `d8aa8c796dd7` | yes           | 120   | 120       |
| flashinfer-ai/flashinfer | 7155   | `521ab0f3b76a` | yes           | 106   | 106       |
| KhronosGroup/MoltenVK    | 5964   | `5189f8de86ec` | none, so LLVM | 119   | 119       |
| meta/componentkit        | 5735   | `7344753038fb` | none, so LLVM | 120   | 120       |
