# Windows without a Windows machine (WIN)

Branch `windows-here`, from `train-ci-parts` at c1f7ce4. Work in progress; the last line `FIX READY` is still missing.

## Faults and fixes (one commit each)

1. `rasp lint --fix -`, `rasp lint --diff` and `rasp fmt --diff` turned the backslashes of the code itself into slashes: `"src\\app.py"` became `"src/app.py"` in the text that an editor writes back. Now only the paths in messages are changed. Tests in `tests/windows_paths.rs`, unit tests in `src/slash.rs`.
2. Three tests write a file named `nul.ts`, which Windows 10 keeps for a device (Windows 11 does not). They use `null.ts` now.
3. A hook with so many files that the script does not fit on a command line (32,767 characters) failed with a bare system error. Now it says what to do.
4. In a folder deeper than 258 characters, a tool (shfmt, ktlint, google-java-format) cannot start, and the message was `Invalid name (os error 123)`. Now it says why. The linters and formatters inside rasp work there.
5. The most serious: a path typed in another case (`rasp fmt src` for the folder `Src`) was not found by `files.exclude`, `.raspignore` and `.gitignore`, so excluded files were formatted. Now a named path gets the spelling it has on the disk. Tests: `a_path_named_in_another_case_keeps_its_exclusions` in `tests/windows_paths.rs`, and a unit test in `src/canonical.rs` that runs on every system.
6. `rasp deadcode` reported the functions of pytest (`test_index` in `tests/`) as unused, 40 of them in Flask 3.1.3, because the list of test folders was compared with backslashes. Vulture on Windows reports none.
7. `rasp check`, `rasp fmt` and `rasp lint` named the files of a project on another drive or outside the working folder `//?/C:/shop/a.ts`, and shellcheck could not open a file by that name, so `rasp lint C:\\shop` ended with 2. Now they are named `C:/shop/a.ts`.

## How to run the tests of rasp under Wine

Everything lives in `/opt/win`; nothing goes into the repository. The whole way takes about 40 minutes on 4 cores, most of it the first build.

1. Build for msvc (the gnu target was not needed):
   - `cargo install cargo-xwin` (0.25.0), `rustup target add x86_64-pc-windows-msvc`, clang, lld, llvm and ninja from apt.
   - `XWIN_ACCEPT_LICENSE=1 cargo xwin env --target x86_64-pc-windows-msvc > xwinenv.sh` fetches the free SDK files and prints the variables. Source that file.
   - `ln -s $(which clang) /usr/local/bin/clang-cl`.
   - `CXXFLAGS_x86_64_pc_windows_msvc` needs `/D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH` when clang is older than the one that the STL asks for.
   - `/usr/local/bin/lld-link` as a script: `exec /usr/bin/lld-link "$@" /FILEALIGN:4096`. Without it Wine copies the whole program (278 MB) into memory at each start: 0.9 s for `rasp --version` in place of 0.4 s.
   - `CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_BUILD_TARGET=x86_64-pc-windows-msvc cargo test --workspace --locked --exclude 'rasp-oxc-*' --exclude rasp-oxlint --no-run --message-format=json-render-diagnostics > list.json`. This gives about 730 programs, in 15 minutes the first time and 6 later.
2. Wine: 12.0-rc3 from the winehq repository. `wine-devel` wants the i386 packages; `apt install wine-devel-amd64` and then unpacking the package `wine-devel` with `dpkg -x` avoids that. Older Wine from Debian was not tried.
3. A user who is not root (`useradd -m win`), because the tests of files without permission mean nothing for root. The folders `target/**` that the tests write to must be writable for that user.
4. One `WINEPREFIX` per worker (`wineboot -i`, then copy the folder). Two workers in one prefix share a wineserver, and a time limit kills both. In each prefix set `TEMP` and `TMP` in `HKCU\Environment`, else the temporary folders land in the prefix.
5. Programs that the tests call, as Windows builds, and their folders in `WINEPATH` (separated by `;`):
   - git with sh and bash: the package `git` of conda-forge for win-64 (`Library\cmd` and `Library\usr\bin`). Its sh takes `/home/user/rasp/...` from its own root, and that is the path that cargo compiles into `CARGO_BIN_EXE_rasp`. So `ln -s /home/user/rasp /opt/win/git/Library/home/user/rasp`, or every test that runs a hook fails with "No such file or directory".
   - node, Python (the nuget package), the JDK, the Rust toolchain for msvc, RubyInstaller. For tests that link: `LIB` with the SDK folders and `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER` = `rust-lld.exe` of the toolchain. For clang-tidy: `INCLUDE`.
   - the steps of `.github/actions/parity-tools/action.yml` run in bash with `RUNNER_OS=Windows`, `RUNNER_TEMP`, `GITHUB_ENV` and `GITHUB_PATH` set, with small scripts named `python` and `npm` that call Wine. The `RASP_PARITY_*` paths then need a `Z:` in front.
   - `scripts/install-managed-tools.sh` works under Wine as it is, with `RASP_TOOLS_DIR`.
6. `WINEDEBUG=-all RASP_NO_DAEMON=1`, `DISPLAY` empty, then `wine-tests.py list.json out -j 5 -t 240 -k REGEX -x REGEX` (below). Each program gets its own log.

What to expect, and what is no fault of rasp:

- Each start of a program costs 0.4 s, and git, sh, java and ruby cost more. Tests with a time limit or hundreds of processes end late: RuboCop needs 7 to 50 s for one start.
- Every program of MSYS writes "Couldn't compute FAST_CWD pointer" to stderr. Tests that want stderr empty fail (`hooks::skip_env_and_skip_option`).
- `icacls` and `powershell` are empty shells: `honest_acl`, `agents::cline_script_for_windows_passes_the_edit_to_rasp`.
- Wine reports Windows 10, so `nul.ts`, `con` and `aux.py` are devices. A folder named `con` as the working folder fails with "Invalid handle".
- Two files that differ only in case in one folder: `ReplaceFile` fails with 1177. Windows cannot hold them in a normal folder.
- Command lines over 32,767 characters are not refused.
