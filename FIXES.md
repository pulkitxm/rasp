# CXX: C, C++ and Objective-C against clang-format 23.1.8 and clang-tidy 23.1.7

84 public projects were run with the configuration of each project: 54 with `rasp fmt` against clang-format, 36 with `rasp lint` against clang-tidy. Six faults were found and fixed on the branch `cfamily-far`, one commit each, each with a test that was seen to fail without the fix. None of them changed what a program does.

## Faults and fixes

| Commit | Fault | Seen in | Fix |
|---|---|---|---|
| Keep the backslash of the first line of a macro whose text stays as written | With `AlignEscapedNewlines: Left` or `Right`, the first line of a macro that stays as written got its backslash right behind the text, and the other lines kept theirs in the column. Files that clang-format had formatted were changed. | SPIRV-Tools `test/opt/type_match_test.cpp`, Hermes `SynthTraceParser.cpp`, SDL `testqsort.c`, V8 (in Node) `setup-heap-internal.cc`, `opcodes-unittest.cc` | The backslash is aligned like in clang-format |
| Do not take a macro with a comment before a parenthesis for one with parameters | `#define NOOP /*EMPTY*/(void)0` was refused with "formatting would change the code" | Perl's `ppport.h`, in MariaDB | The check before writing sees that a comment stands between the name and the parenthesis |
| Read a header beside a listed file by itself unless a listed file includes it | A C++ header that `compile_commands.json` does not list, beside a listed C file, was read as C: a wrong error `'cstddef' file not found` | whisper.cpp `ggml/src/ggml-rpc/transport.h`, `log.h`, `transport-apple.h` | The flags of the neighbour are kept only when a listed file includes the header |
| Look for a header in angle brackets also when another one is nowhere | Without a database, a header of the project in `<angle brackets>` stayed "not found" when a missing header of another library was named first | re2 `testinstall.cc`, mumble `src/mumble/Themes.h` | All missing names are looked at, not only the first |
| Do not call the macros of a header unused | With `-Wunused-macros` or `-Weverything`, each macro of a header was called unused, because rasp hands the header to clang-tidy by itself | cJSON: 567 wrong findings | `-Wno-unused-macros` for headers |
| Do not call the namespace aliases of a header unused | The same with `misc-unused-alias-decls` | Seen with a small header, not in a project | The check is off for headers |

After the last two fixes, a header with 20 kinds of declarations, linted with nearly every check and `-Weverything`, gives the same rules by itself as through the file that includes it, for `.h`, `.hpp`, `.hh` and `.hxx`. One difference stays: when clang-tidy joins the names of several rules in one finding, rasp names the first.

Before and after, on the same commit:

| Project | Before | After |
|---|---|---|
| cJSON, `rasp lint .` | 1392 findings | 823: 567 "macro is not used" and 2 wrong errors about missing headers are gone, nothing new |
| whisper.cpp, `ggml-rpc` and `ggml-zdnn` | 3 wrong errors "`'cstddef' file not found`" | 0, nothing else changed |
| re2, `rasp lint .` without a database | 1 wrong error "`'re2/filtered_re2.h' file not found`" | 0, nothing else changed |
| mumble, 5 files of `src/mumble` without a database | 1 wrong error "`'Settings.h' file not found`" | 0, and 8 findings in headers that it had hidden |
| SPIRV-Tools, Hermes, Node | 1, 1 and 2 files differ | 0 |
| MariaDB | 9 files refused | 8 |

## Formatter

Each project was formatted with `rasp fmt` and with `clang-format -i`, repeated until it changed nothing more, and the files were compared byte by byte. Of large projects a fixed sample was taken. "Left out" are files that rasp skips by default: third-party folders, generated files, files that are not UTF-8.

| Project | Commit | Files compared | Different before | Different after | Refused by rasp only, before | after | Left out by rasp | Stopped in clang-format |
|---|---|---|---|---|---|---|---|---|
| ARM-software/ComputeLibrary | 9aa6761ffb01 | 400 of 4314 | 0 | 0 | 0 | 0 | 0 | 0 |
| capstone-engine/capstone | cf1f176d7f87 | 400 of 409 | 1 | 1 | 0 | 0 | 0 | 0 |
| catchorg/Catch2 | 1a09949f837f | 400 of 419 | 4 | 4 | 0 | 0 | 1 | 0 |
| CLIUtils/CLI11 | f2012bb91b63 | 112 of 112 | 0 | 0 | 0 | 0 | 0 | 0 |
| dmlc/xgboost | e691f346ecb9 | 739 of 739 | 0 | 0 | 2 | 2 | 0 | 0 |
| dolphin-emu/dolphin | 77000227a6db | 400 of 2840 | 1 | 1 | 0 | 0 | 7 | 0 |
| dotnet/runtime | 923a5eb60788 | 400 of 5035 | 0 | 0 | 0 | 0 | 3 | 0 |
| espressif/esp-idf | 8b02bb0caf82 | 400 of 11401 | 1 | 1 | 3 | 3 | 2 | 0 |
| facebook/componentkit | 7344753038fb | 400 of 632 | 0 | 0 | 0 | 0 | 0 | 0 |
| facebook/hermes | 859a8cef1d98 | 400 of 2180 | 1 | 0 | 4 | 4 | 6 | 0 |
| facebook/yoga | d2023f775376 | 442 of 442 | 0 | 0 | 0 | 0 | 239 | 1 |
| flutter/flutter | df2f99c347cf | 400 of 3893 | 0 | 0 | 0 | 0 | 2 | 0 |
| FreeRTOS/FreeRTOS-Kernel | c47de1b5fa83 | 655 of 655 | 0 | 0 | 17 | 17 | 42 | 0 |
| gnachman/iTerm2 | aac70bb6d1c3 | 400 of 1357 | 0 | 0 | 2 | 2 | 90 | 0 |
| google/re2 | f8d59480c652 | 78 of 78 | 0 | 0 | 0 | 0 | 0 | 0 |
| hashcat/hashcat | fb4845e6f846 | 400 of 1497 | 0 | 0 | 0 | 0 | 0 | 0 |
| hrydgard/ppsspp | 29f0a23d470b | 400 of 2363 | 2 | 2 | 2 | 2 | 0 | 0 |
| KDE/krita | 4b8b8f65c3c9 | 400 of 6222 | 0 | 0 | 0 | 0 | 2 | 0 |
| keepassxreboot/keepassxc | e34978152a4a | 400 of 810 | 0 | 0 | 0 | 0 | 10 | 0 |
| KhronosGroup/SPIRV-Tools | 8d1dab26c05c | 1200 of 1394 | 1 | 0 | 0 | 0 | 0 | 0 |
| Kitware/CMake | c18ea46a3646 | 400 of 5942 | 0 | 0 | 0 | 0 | 0 | 0 |
| Kitware/VTK | 749babd98841 | 400 of 16160 | 0 | 0 | 0 | 0 | 143 | 1 |
| kokkos/kokkos | 7d66f330b79d | 900 of 1345 | 0 | 0 | 0 | 0 | 0 | 0 |
| libsdl-org/SDL | c7d312e3b2b3 | 400 of 1562 | 2 | 2 | 0 | 0 | 0 | 1 |
| llvm/llvm-project | 9d6766ffd766 | 400 of 77068 | 0 | 0 | 1 | 1 | 3 | 0 |
| MariaDB/server | d38f9793b941 | 400 of 3153 | 1 | 1 | 9 | 8 | 37 | 0 |
| microsoft/mimalloc | 2ee7ccfd8929 | 120 of 120 | 0 | 0 | 3 | 3 | 0 | 0 |
| microsoft/onnxruntime | 6146826e3240 | 400 of 6949 | 0 | 0 | 0 | 0 | 0 | 0 |
| microsoft/STL | 7581ffdf333e | 400 of 1287 | 0 | 0 | 0 | 0 | 0 | 0 |
| mumble-voip/mumble | 445b97d26f64 | 400 of 751 | 0 | 0 | 0 | 0 | 30 | 0 |
| neovim/neovim | fccbf6028b2c | 400 of 510 | 0 | 0 | 0 | 0 | 0 | 0 |
| nodejs/node | c2dba9652961 | 400 of 17847 | 2 | 0 | 2 | 2 | 69 | 1 |
| NVIDIA/cccl | c84e972e8d26 | 900 of 9451 | 0 | 0 | 0 | 0 | 0 | 0 |
| NVIDIA/cuda-samples | 0ec046d5e99d | 676 of 676 | 2 | 2 | 6 | 6 | 1 | 0 |
| NVIDIA/cutlass | 12e371ab1dbb | 900 of 2470 | 16 | 16 | 13 | 13 | 0 | 0 |
| oneapi-src/oneDNN | d44b29830184 | 400 of 3773 | 0 | 0 | 0 | 0 | 0 | 0 |
| OpenRCT2/OpenRCT2 | dec4ef4970dc | 400 of 1641 | 0 | 0 | 0 | 0 | 32 | 0 |
| OpenTTD/OpenTTD | dd75c6bc3c3c | 400 of 1394 | 0 | 0 | 0 | 0 | 12 | 0 |
| PCSX2/pcsx2 | a06903e805d0 | 400 of 1945 | 0 | 0 | 0 | 0 | 175 | 1 |
| postgres/postgres | 124a4093ef74 | 400 of 2581 | 0 | 0 | 6 | 6 | 0 | 0 |
| qt/qtbase | 466c39658ace | 400 of 9565 | 0 | 0 | 2 | 2 | 0 | 0 |
| radareorg/radare2 | 94a3d5bc7789 | 400 of 2287 | 1 | 1 | 1 | 1 | 1 | 0 |
| rapidsai/cudf | cb164b69a7bd | 900 of 2180 | 0 | 0 | 2 | 2 | 0 | 0 |
| realm/realm-core | ed5aec241766 | 400 of 1267 | 0 | 0 | 0 | 0 | 0 | 0 |
| realm/realm-swift | 671104fbc612 | 167 of 167 | 0 | 0 | 1 | 1 | 0 | 0 |
| RIOT-OS/RIOT | ab86db8ba713 | 400 of 7825 | 0 | 0 | 1 | 1 | 82 | 0 |
| ROCm/HIP | b63ffd7dc093 | 52 of 52 | 0 | 0 | 11 | 11 | 0 | 0 |
| RPCS3/rpcs3 | 127867be7ace | 400 of 1617 | 0 | 0 | 1 | 1 | 2 | 0 |
| systemd/systemd | edac1094f1fd | 400 of 3511 | 0 | 0 | 1 | 1 | 0 | 0 |
| TextureGroup/Texture | d8aa8c796dd7 | 400 of 665 | 0 | 0 | 0 | 0 | 0 | 0 |
| transmission/transmission | 4c99ee734cd9 | 400 of 648 | 0 | 0 | 0 | 0 | 0 | 0 |
| valkey-io/valkey | 23212cc2b1d7 | 400 of 928 | 1 | 1 | 4 | 4 | 0 | 0 |
| xiph/opus | 02ba31e11009 | 400 of 404 | 0 | 0 | 4 | 4 | 0 | 0 |
| zephyrproject-rtos/zephyr | f285ae545bc1 | 400 of 16767 | 0 | 0 | 2 | 2 | 1 | 0 |

The files that still differ are all of kinds that `PARITY.md` describes: text that a macro quotes, a comment behind a namespace, includes in the middle of code. In valkey it is jemalloc's `rb.h`, where clang-format itself does not come to rest. The refused files that were read move a `__LINE__`, hold assembly inside macros, or (MariaDB `plgxml.h`) would really change: `*` and `=` would become `*=`.

"Stopped" means that clang-format ran out of memory or time on the file, and rasp formatted it.

Vulkan-ValidationLayers is not in the table: clang-format was too slow on it.

Besides the projects:

- 250 sets of random options on 387 files of C, C++, CUDA and Objective-C++ (2,000 formatted files): only documented differences. clang-format crashed on 2 files.
- About 60 small projects for `.clang-format` (inheritance from the parent folder and from a named folder, chains, loops, several languages, `DisableFormat`, symlinks), `.clang-format-ignore`, line endings, byte order marks and macros: equal, apart from files that rasp leaves out by default and says so. Two folders that inherit from each other make clang-format run until its path is too long; rasp stops at once with an error.
- Other endings (`.m`, `.tpp`, `.cppm`, `.ino`, `.metal`, `.cl` and others) are not formatted or linted. rasp says so when such a file is named.

## Linter

"Missing" and "extra" compare the findings for the sources. The numbers of rasp are higher in most rows because it also lints the headers it was given. The rows of flatbuffers, c-ares, libevent, uncrustify and re2 and of all projects without a database, apart from zstd, were measured with the fixes, the others before them. The fixes change only findings in headers and errors about missing headers; the table above has the numbers before and after.

| Project | Commit | Sources + headers | Database | Findings of clang-tidy | Findings of rasp | Missing | Extra |
|---|---|---|---|---|---|---|---|
| abseil/abseil-cpp | c8713eceb8a9 | 12 + 4 | yes | 138 | 138 | 0 | 0 |
| antirez/kilo | 323d93b29bd8 | 1 + 0 | no | 44 | 44 | 0 | 0 |
| c-ares/c-ares | 004d4ca0d1c3 | 9 + 3 | yes | 160 | 160 | 0 | 0 |
| capstone-engine/capstone | cf1f176d7f87 | 12 + 4 | yes | 7635 | 7637 | 0 | 2 |
| Cyan4973/xxHash | 2ec67caeb18e | 9 + 3 | no | 124 | 157 | 1 | 0 |
| DaveGamble/cJSON | 6d9f2443ab07 | 9 + 3 | yes | 220 | 581 | 0 | 0 |
| erincatto/box2d | 1b7aa84014e4 | 9 + 3 | yes | 118 | 123 | 0 | 0 |
| facebook/zstd | 9943ea1f2693 | 12 + 4 | no | 352 | 364 | 7 | 19 |
| fmtlib/fmt | ec3aa082b5df | 9 + 3 | yes | 9 | 22 | 0 | 0 |
| FreeRTOS/FreeRTOS-Kernel | c47de1b5fa83 | 12 + 4 | no | 25 | 48 | 9 | 24 |
| gabime/spdlog | c8143c8df9ba | 8 + 4 | yes | 12 | 29 | 0 | 0 |
| ggml-org/whisper.cpp | c331e9ca30b5 | 12 + 4 | yes | 3443 | 3445 | 0 | 0 |
| git/git | b8df996a24bc | 12 + 4 | no | 264 | 387 | 7 | 129 |
| glfw/glfw | 92dcf4ce74f2 | 12 + 4 | yes | 1029 | 1035 | 0 | 0 |
| google/flatbuffers | 0eece1ac88cc | 6 + 2 | yes | 82 | 88 | 0 | 3 |
| google/leveldb | 29465588d3df | 9 + 3 | yes | 68 | 68 | 0 | 0 |
| google/re2 | f8d59480c652 | 9 + 3 | no | 17 | 52 | 3 | 28 |
| hanickadot/compile-time-regular-expressions | 62b060684d57 | 9 + 3 | yes | 87 | 87 | 0 | 0 |
| jbeder/yaml-cpp | fce6a3c2ead8 | 12 + 4 | yes | 181 | 187 | 0 | 0 |
| jqlang/jq | 8923fe55d12e | 12 + 4 | no | 880 | 879 | 1 | 0 |
| KhronosGroup/SPIRV-Cross | 41c2648c7d1d | 6 + 2 | yes | 396 | 397 | 0 | 0 |
| KhronosGroup/SPIRV-Headers | ce4f29cd5a7b | 3 + 3 | yes | 279 | 279 | 0 | 0 |
| leethomason/tinyxml2 | 8224e427b655 | 2 + 1 | yes | 42 | 42 | 0 | 0 |
| libevent/libevent | d7e23b675629 | 9 + 3 | yes | 240 | 240 | 0 | 0 |
| libuv/libuv | 44a28327d156 | 12 + 4 | yes | 0 | 1 | 0 | 0 |
| lua/lua | febad3d25596 | 12 + 4 | no | 548 | 547 | 1 | 0 |
| madler/zlib | 3a4e51569cbd | 9 + 3 | yes | 332 | 334 | 0 | 0 |
| microsoft/mimalloc | 2ee7ccfd8929 | 12 + 4 | yes | 1179 | 1179 | 0 | 0 |
| nothings/stb | 21866938dc82 | 6 + 2 | no | 377 | 1643 | 10 | 1242 |
| NVIDIA/cuda-samples | 0ec046d5e99d | 9 + 3 | no | 131 | 213 | 2 | 63 |
| ocornut/imgui | 34e18a4b854a | 6 + 2 | no | 830 | 857 | 5 | 23 |
| redis/hiredis | 19a4db2a35f5 | 9 + 3 | yes | 639 | 639 | 0 | 0 |
| Tencent/rapidjson | 297637bc0a0f | 9 + 3 | yes | 837 | 837 | 0 | 0 |
| tmux/tmux | 0731f0dc0d71 | 12 + 4 | no | 153 | 188 | 2 | 0 |
| uncrustify/uncrustify | b6da6b21dad4 | 6 + 2 | yes | 68 | 72 | 0 | 0 |
| valkey-io/valkey | 23212cc2b1d7 | 12 + 4 | no | 161 | 638 | 4 | 478 |

Without a database, "missing" is nearly always `file not found` for a header that rasp finds by itself, and "extra" is what clang-tidy could not see because it stopped there. In stb the other missing findings are gone for the same reason: clang-tidy with the include folder gives the same 13 findings as rasp. The 2 extra findings in capstone and 3 in flatbuffers are in headers that another header given to rasp includes. hiredis showed 334 missing and 334 extra at first; that was the comparison, which wrote paths below `/usr/include` in two ways.

About 55 small projects for `compile_commands.json` (several entries for a file, relative folders, response files, foreign, broken and empty databases, `compile_flags.txt`), `.clang-tidy` and CUDA were equal or explained by the page.

## Known differences that stay

- When a macro of a file quotes an argument that holds `##`, rasp keeps the bodies of all macros of the file as written, since any of them could be named by it. SDL's `SDL_stdinc.h` is such a file. The code is safe, but its macros are not formatted.
- With `Standard: c++03`, clang-format puts a space into `"/EXPORT:"__FUNCTION__`. rasp does not, because from C++11 on that is another program (capstone `vbCapstone.cpp`).
- A header that needs its includer (tmux `compat/imsg.h`, xxHash `lib/xxh32_stream_impl.h`, FreeRTOS `include/list.h`) gives errors when it is linted without a database.
- whisper.cpp `ggml-zdnn/common.hpp` still says that `ggml-impl.h` was not found. The build that wrote the database leaves this backend out, and it needs an external `zdnn.h` as well. clang-tidy says the same.

## For others

Nothing.

## Checks

- `cargo fmt --all --check`: passes. `cargo clippy --all-targets -- -D warnings` and the workspace clippy of the workflow: pass.
- Windows: `cargo check --all-targets --target x86_64-pc-windows-msvc` stops here in the build script of `psm`, because this container has no compiler for that target. `scripts/clippy-elsewhere.py`, which the workflow uses for this, passes for `x86_64-pc-windows-msvc` and `aarch64-apple-darwin`.
- The whole workspace, on the merge of f0d11bc of `train-ci-parts` (709 test programs, the tools of `parity-tools` installed, without swift-format, which needs Docker): 8925 tests pass, 0 fail, 13 are ignored. They were run by a script that starts four test programs at a time, not by one `cargo test`. The first attempt had two failures in `audit_fix`: my script had started the tests with the interrupt signal ignored, and with it switched on they pass.
- After that, `train-ci-parts` moved to 4773365 (seven files for `rasp watch` and for writing files). It was merged. Then these passed again: the workspace clippy, all tests of `rasp-cfamily` and `rasp-write`, the unit tests of the program, `watch`, `honest_files` and every file of the area (1947 tests). The whole workspace was not run a second time.
- As a user that is not root: `honest_files` and the other files with tests that take a permission away pass (24 test files; of `sql_dialects` and `hostile_trees` only the test that takes a permission away). Two tests of `rust_unchecked` could not pass for that user here: one runs the toolchain below `/root`, the other needs the certificates of the container, and the user can read neither. They pass as root.
- Each new test ran 30 times, 10 processes at once on 4 cores: 180 of 180 pass.
- Each new test was seen to fail without its fix.
- `scripts/bench.py count --limit 3`, with binaries built like in the workflow, before and after the six commits: nothing over the limit. The largest change is `fmt cold` with +0.7%; the program is 6 KB larger. That project holds no C, so `rasp fmt --check` was also counted on `cJSON.c` (541.9 to 545.9 million instructions, +0.8%) and on `SDL_stdinc.h` (3605 to 3610 million, +0.1%).
- `cargo test --no-default-features --bin rasp`: 1099 tests pass.

## What could not be tried

- macOS and Windows. The code was only checked for them, with `scripts/clippy-elsewhere.py`.
- A real CUDA toolkit and the headers of Apple are not installed here, so CUDA and Objective-C++ files were linted without them.
- `rasp lint` on CLI11 and secp256k1 (the comparison went over its limit of 280 seconds), and with a database on re2 and civetweb (CMake did not configure).

FIX READY ccb6397aa32290ff59858106f913a184f394028d
