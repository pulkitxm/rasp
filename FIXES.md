# Windows without a Windows machine (WIN)

Branch `windows-here`, on top of `main` at 2a970346e, which holds #982 (its files are the same as `train-ci-parts` at 4773365a8, where the tests ran).

rasp and its test programs were built for `x86_64-pc-windows-msvc` with the free SDK files and run under Wine 12.0-rc3, with the official tools as Windows builds. Everything that hurt a user on Windows and was found this way is fixed below. Nothing here was run on a real Windows; that is left to CI.

## Faults and fixes (one commit each)

1. **`rasp lint --fix -`, `rasp lint --diff` and `rasp fmt --diff` changed the code itself.** `"src\\app.py"` came back as `"src/app.py"`, so an editor that pipes a file through `rasp lint --fix -` wrote a changed string into it. Now only paths in messages are changed. Tests: three in `tests/windows_paths.rs`, unit tests in `src/slash.rs`.
2. **A path typed in another case ignored the exclusions.** `rasp fmt src` for a folder named `Src` formatted what `files.exclude`, `.raspignore` and `.gitignore` leave out. Now a named path gets the spelling it has on the disk. Tests: `a_path_named_in_another_case_keeps_its_exclusions`, and a unit test in `src/canonical.rs` that runs on every system.
3. **`rasp deadcode` reported the tests of Python projects as unused**, 40 functions in Flask 3.1.3, because the list of test folders was compared with backslashes. Vulture on Windows reports none of them. Test: `a_folder_of_tests_is_known_by_the_separators_of_every_system` in `src/deadcode/python/mod.rs`.
4. **Files outside the working folder were named `//?/C:/shop/a.ts`** by `check`, `fmt` and `lint`, for example with `rasp lint C:\shop` from another drive. shellcheck could not open a file by that name, so the run ended with 2. Now it is `C:/shop/a.ts`. Test: `a_project_outside_the_working_folder_is_named_like_a_user_writes_it`.
5. **A hook with too many files for one command line** (32,767 characters on Windows) failed with a bare system error. Now the message says what to do. Test: `a_list_of_files_that_fits_on_no_command_line_is_named_as_the_reason` in `tests/hooks.rs`.
6. **A tool cannot start in a folder deeper than 258 characters**, and the message for shfmt, ktlint and google-java-format was `Invalid name (os error 123)`. Now it says why. The formatters and linters inside rasp work there.
7. **Fault of tests:** five test files wrote `nul.ts` or `nul.js`, a name that Windows 10 keeps for a device (Windows 11 does not). They use `null.ts` and `null.js` now.

8. **Fault of tests:** `go_unchecked` depended on time. Go reads files that changed in the last two seconds in another way than older ones, so two tests failed under Wine every time, and on Linux too when rasp starts 3 seconds after the files are written. The tests now set `GODEBUG=goindex=0`. With a pause of 3 seconds in every test all 43 pass, without the line these two fail.

Fault 2 could not be shown under Wine with the final code: Wine gives back the name as it was typed where Windows gives the name on the disk. It was checked with a build that looked the names up in the folders; with it the new test passes, without it the same test fails.

## Results

Test programs under Wine (user without administrator rights, 4 cores):

| Tests | Before the fixes | With the fixes |
| --- | --- | --- |
| 232 programs of `tests/` and the unit tests of rasp (limit 240 s) | 1389 passed, 37 failed, 15 programs over the limit | see the next line |
| 31 of them again: all that failed or were over the limit (limit 1500 s) | 37 failed, 15 over the limit | 2107 passed, 11 failed, 2 over the limit, 3 stopped by hand without a failure |
| 95 programs `fmt_css*`, `fmt_scss*`, `fmt_less*` against prettier for Windows | 211 passed | not repeated |
| 333 programs: `fmt_*`, `*_parity` and the tests of the crates (limit 420 s) | not run | 3443 passed, 4 failed, 8 over the limit without a failure |

Of the 37 failures 16 were the setup of git (see below), the others are in this table. The failures that remain, each looked at by hand:

| Test | Sorted as |
| --- | --- |
| `rasp` unit test `a_job_answers_for_all_that_a_tool_started`, `fmt_php::a_file_that_takes_too_long_costs_the_others_nothing` | Wine: it does not tell the processor time of a job. rasp then counts the time on the clock and stops the slow file all the same, but the message is another one |
| `hooks::a_list_of_files_that_fits_on_no_command_line_is_named_as_the_reason` | Wine: it refuses no long command line. Passes on Linux |
| `windows_paths::a_path_named_in_another_case_keeps_its_exclusions` | Wine: it gives a name back as it was typed, see fault 2 |
| `hooks::skip_env_and_skip_option` | Wine: a warning of MSYS on stderr |
| `agents::cline_script_for_windows_passes_the_edit_to_rasp`, `honest_acl` | Wine: PowerShell and icacls are empty shells |
| `ci::an_imported_job_never_writes_after_it_ended_and_keeps_its_last_words`, `proto_import_roots::a_circle_beside_many_errors_is_settled_quickly` | Wine: too slow for the time limit of the test |
| `go_unchecked`: `a_c_error_in_another_module...`, `a_go_file_beside_a_c_file...` | setup: no gcc for Windows |
| `go_unchecked`: `a_file_that_is_not_built_here...`, `a_left_out_go_file...` | fault of the test, fixed after this run (8) |
| `rustfmt_parity::rust_files_match_rustfmt` and `unstable_options_match_nightly_rustfmt` | cross build: they start the `cargo` of the build machine |
| `grep_parity::errors_and_special_modes` | cross build: the help text has LF where the official Windows build has CRLF |

Not run under Wine: `watch`, `lint_watch` (not my files), `fuzz_fmt`, `ruby*` (7 to 50 s for each start of RuboCop) and the rest of `astro*` outside `fmt_astro*`.

Public projects, from PyPI, npm, RubyGems and crates.io as packed there (no clones, so versions in place of commits). The same commands ran with rasp for Linux and rasp for Windows, and both the output and the files afterwards were compared: `files`, `loc`, `lint`, `check`, `deadcode`, `fmt --check`, `fmt`, `lint --fix`, `fmt --check`.

| Project | Before | With the fixes |
| --- | --- | --- |
| Flask 3.1.3, django-debug-toolbar 9.0.0, ansible-core 2.22.1 | `deadcode` named tests as unused (fault 3) | `deadcode` the same |
| Bootstrap 5.3.9, Rack 3.2.9, date-fns 4.4.0 | the same but for `Layout/EndOfLine` | not repeated |
| ripgrep 16.0.0, tokio 1.55.0 | the same but for clippy, which my Linux setup did not have | not repeated |
| Sphinx 9.2.0, JupyterLab 4.7.0 | not run | the same; two messages of ruff keep backslashes |
| react-native 0.89.1 | the same for `files`, `loc`, `check`, `deadcode`, `fmt --check`; `lint` and `fmt` not compared | not repeated |
| grpcio-tools 1.86.1 | not run | the same but for `lint`: clang-tidy on more than 1000 headers was over my limit of 900 s on both systems |

ruff's `EXE001` came up on Linux only, 197 times in ansible-core; the official ruff does the same.

By hand, all as on Linux or as they should be:

- Files that another program holds open: every one is named, the run ends with 2, nothing is changed and no temporary file stays.
- `.bat`, `.cmd` and `.jar` tools with files and folders named with `& % ^ ! ( ) ;`, spaces and letters outside ASCII.
- A time limit on `rubocop.bat`: stopped after 120 s with its children, and no file is written late.
- CRLF, BOM and UTF-16 files in 19 languages; output and encoding on a console.
- Names with a dot at the end, alternate streams, `\\?\` paths, UNC paths, other drives.
- Hooks with git in `Program Files (x86)` and a project folder with a space, `&` and `'` in its name.


## Known differences and limits, no fault

- RuboCop on Windows wants CRLF at the end of lines (`Layout/EndOfLine` is `native` there) and ruff does not know `EXE001` there. rasp gives what the official tools give.
- `rasp fmt` on a terminal prints the paths of ruff with backslashes, and so does its message `Failed to read src\a.py`. Every other path has forward slashes.
- `rg --help` of the official Windows build ends its lines with CRLF, as it was built from a checkout with CRLF. A rasp that is built on Linux has LF there, so `grep_parity::errors_and_special_modes` fails in a cross build.

## For others

All of these are the same on Linux.

- `go vet` itself, and so `rasp lint`, gives two answers for a file with `//go:build ignore` that is no valid Go (a template with `package {{.Name}}`): no error while the file is younger than two seconds, afterwards `expected 'IDENT', found '{'` and "in a package that go could not load" for the whole folder. Go 1.27.5; `GODEBUG=goindex=0 go vet ./...` gives the first answer always.

- `rasp lint` reads TypeScript and JavaScript that `.raspignore` leaves out: `Src/Legacy/` in `.raspignore`, then `rasp lint` reports `Src/Legacy/l.ts` (and with `files.exclude` too). The page of the language server says that `.raspignore` counts for `rasp lint`, and the skill `rasp-config` calls it "files no command should read".
- `rasp fmt Src/Generated/g.ts Src/Generated/g.py` with `files.exclude = ["Src/Generated/**"]` leaves `g.ts` alone and formats `g.py`.
- `rasp fmt --check src/UPPER.PY` prints nothing and ends with 0, though the file is not formatted. `ruff format --check src/UPPER.PY` ends with 1. `rasp fmt --check src/B.TS` says that it has no formatter and ends with 2.
- `rasp fmt *.py` in cmd or PowerShell, which do not expand `*`, ends with `no such path *.py`. ruff expands it itself.
- The fix for paths in another case is for Windows only. macOS has the same kind of file system, and `rasp fmt src` for `Src` was not tried there.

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

### wine-tests.py

```python
"""Run Windows test programs under Wine, a prefix for each worker.

wine-tests.py LIST OUT [-j N] [-t SECONDS] [-k WORD]... [-- ARGUMENTS OF THE TEST PROGRAM]
LIST holds the lines of cargo test --no-run --message-format=json.
"""
import argparse, json, os, queue, re, signal, subprocess, sys, threading, time
from pathlib import Path

p = argparse.ArgumentParser()
p.add_argument("list"); p.add_argument("out")
p.add_argument("-j", type=int, default=4); p.add_argument("-t", type=int, default=300)
p.add_argument("-k", action="append", default=[]); p.add_argument("-x", action="append", default=[])
p.add_argument("--done", help="a file with the names of programs to leave out"); p.add_argument("--threads", default="2"); p.add_argument("--prefixes", default=os.environ.get("WINE_PREFIXES", "/tmp/wine-prefixes"))
own = sys.argv[1:]
rest = own[own.index("--") + 1:] if "--" in own else []
a = p.parse_args(own[: own.index("--")] if "--" in own else own)
out = Path(a.out); out.mkdir(parents=True, exist_ok=True)
work = queue.Queue()
seen = set(open(a.done).read().split()) if a.done else set()
for line in open(a.list, encoding="utf-8"):
    if not line.startswith("{"): continue
    m = json.loads(line)
    if m.get("reason") != "compiler-artifact" or not m.get("executable") or not m["profile"]["test"]: continue
    crate = Path(m["manifest_path"]).parent
    name = f"{crate.name}--{m['target']['name']}" + ("" if "test" in m["target"]["kind"] else "--unit")
    if a.k and not any(re.search(k, name) for k in a.k): continue
    if any(re.search(k, name) for k in a.x) or name in seen: continue
    seen.add(name)
    work.put((name, m["executable"], crate))
total = work.qsize(); lock = threading.Lock(); results = []

def worker(number):
    prefix = Path(a.prefixes) / str(number)
    env = {**os.environ, "WINEPREFIX": str(prefix)}
    while True:
        try: name, program, crate = work.get_nowait()
        except queue.Empty: return
        begun = time.time()
        log = out / f"{name}.log"
        with open(log, "wb") as file:
            child = subprocess.Popen(["wine", program, "--test-threads", a.threads, *rest], cwd=crate, env={**env, "CARGO_MANIFEST_DIR": str(crate)},
                                     stdin=subprocess.DEVNULL, stdout=file, stderr=subprocess.STDOUT, start_new_session=True)
            try: code = child.wait(a.t)
            except subprocess.TimeoutExpired:
                code = "TIME"
                subprocess.run(["wineserver", "-k"], env=env)
                try: os.killpg(child.pid, signal.SIGKILL)
                except ProcessLookupError: pass
                child.wait()
        text = log.read_text(encoding="utf-8", errors="replace")
        failed = sorted(set(re.findall(r"^test (\S+)(?: - .*)? \.\.\. .*?FAILED$", text, re.M)) | set(re.findall(r"^    ([\w:]+)$", text.rsplit("\nfailures:\n", 1)[-1], re.M) if "\nfailures:\n" in text else []))
        passed = sum(int(n) for n in re.findall(r"^test result: .*? (\d+) passed", text, re.M))
        with lock:
            results.append((name, code, passed, failed))
            print(f"[{len(results)}/{total}] {name}: {code}, {passed} passed, {len(failed)} failed, {time.time() - begun:.0f} s", flush=True)

threads = [threading.Thread(target=worker, args=(n,)) for n in range(a.j)]
[t.start() for t in threads]; [t.join() for t in threads]
with open(out / "summary.txt", "w") as file:
    for name, code, passed, failed in sorted(results):
        for test in failed: print(f"{name} {test}", file=file)
        if code != 0 and not failed: print(f"{name} ENDED WITH {code}", file=file)
print("passed", sum(r[2] for r in results), "failed", sum(len(r[3]) for r in results), "programs that ended badly", sum(1 for r in results if r[1] != 0 and not r[3]))
```
