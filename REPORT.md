# Lint of Rust, compared with cargo clippy (RSL)

`rasp lint` and `rasp lint --fix` were run on 55 public projects and on about 35 small projects made for one case each. The other side was `cargo clippy --workspace --all-targets --keep-going` for each Cargo workspace, with the same toolchain. Eight faults were found and fixed.

The table was measured twice. "Before" is commit 4773365a8 with Rust 1.100.1, "after" is this branch with Rust 1.101.0, because the stable toolchain of the container moved in between. That is why the counts of clippy itself differ in hyperfine, insta, minijinja, serde, thiserror, tokei and wasm-bindgen. The new version of cargo also has one more lint, `cargo/redundant_homepage`.

## Results

"missing" counts findings of clippy that rasp does not show, "extra" counts findings of rasp that clippy does not have in its JSON. The project was the same after every run of `rasp lint` (`git status --ignored`).

| Project       | Commit    | Workspaces | Files | clippy, before | rasp, before | missing | extra | clippy, after | rasp, after | missing | extra | exit |
| ------------- | --------- | ---------: | ----: | -------------: | -----------: | ------: | ----: | ------------: | ----------: | ------: | ----: | ---: |
| anyhow        | cc48547d5 |          2 |    37 |              0 |            0 |       0 |     0 |             0 |           0 |       0 |     0 |    0 |
| axum          | de3d9b526 |          2 |   310 |              0 |            0 |       0 |     0 |             0 |           1 |       0 |     1 |    0 |
| bat           | 902b7eb37 |          1 |    68 |              0 |            0 |       0 |     0 |             0 |           2 |       0 |     2 |    0 |
| bitflags      | 8384f6f6e |          2 |   106 |              7 |            7 |       0 |     0 |             7 |           7 |       0 |     0 |    1 |
| bytes         | 67edc2b99 |          1 |    35 |             37 |           37 |       0 |     0 |            37 |          37 |       0 |     0 |    1 |
| cfg-if        | 14432a28e |          1 |     2 |              0 |            0 |       0 |     0 |             0 |           0 |       0 |     0 |    0 |
| chrono        | e7742ad34 |          4 |    50 |              0 |            0 |       0 |     0 |             0 |           1 |       0 |     1 |    0 |
| clap          | 275db34ea |          1 |   337 |              0 |            0 |       0 |     0 |             0 |           0 |       0 |     0 |    0 |
| cortex-m      | be1dda110 |          2 |   128 |              5 |            5 |       0 |     0 |             5 |           9 |       1 |     5 |    2 |
| crossbeam     | d57d7f348 |          1 |   115 |              9 |            9 |       0 |     0 |             9 |           9 |       0 |     0 |    1 |
| dog           | 721440b12 |          2 |    49 |             74 |           74 |       0 |     0 |            74 |          74 |       0 |     0 |    1 |
| dust          | 4ffd80333 |          1 |    17 |              2 |            2 |       0 |     0 |             2 |           2 |       0 |     0 |    0 |
| embedded-hal  | b6b72bdf5 |          1 |    56 |              0 |            0 |       0 |     0 |             0 |           0 |       0 |     0 |    0 |
| env_logger    | 81832d4ce |          1 |    26 |              0 |            0 |       0 |     0 |             0 |           0 |       0 |     0 |    0 |
| eza           | 471bfbc7b |          1 |    72 |             10 |           10 |       0 |     0 |            10 |          12 |       0 |     2 |    0 |
| fd            | d5e53849c |          1 |    25 |              0 |            0 |       0 |     0 |             0 |           1 |       0 |     1 |    0 |
| hashbrown     | b904f4293 |          1 |    39 |              0 |            0 |       0 |     0 |             0 |           0 |       0 |     0 |    0 |
| heapless      | 8cdaf3491 |          2 |    37 |              0 |            0 |       0 |     0 |             0 |           1 |       0 |     1 |    0 |
| http          | fcb93d90b |          3 |    36 |             27 |           27 |       0 |     0 |            27 |          27 |       0 |     0 |    1 |
| hyper         | d08c097f4 |          1 |    99 |             11 |           11 |       0 |     0 |            11 |          11 |       0 |     0 |    1 |
| hyperfine     | c51615249 |          1 |    45 |              0 |            0 |       0 |     0 |             1 |           2 |       0 |     1 |    0 |
| image         | 12375bf07 |          3 |   117 |              0 |            0 |       0 |     0 |             0 |           1 |       0 |     1 |    2 |
| insta         | 3b8de08af |          1 |    59 |              6 |            6 |       0 |     0 |             7 |           7 |       0 |     0 |    0 |
| json          | fb0e0849a |          3 |    73 |              0 |            0 |       0 |     0 |             0 |           0 |       0 |     0 |    0 |
| just          | d3ddfb5f4 |          1 |   293 |              0 |            0 |       0 |     0 |             0 |           0 |       0 |     0 |    0 |
| libc          | b01000189 |          1 |   542 |             17 |           17 |       0 |     0 |            17 |          17 |       0 |     0 |    0 |
| log           | 38d4dd42b |          2 |    13 |             11 |           11 |       0 |     0 |            11 |          11 |       0 |     0 |    0 |
| mdBook        | fa459cce6 |          1 |   104 |              0 |            0 |       0 |     0 |             0 |           2 |       0 |     2 |    0 |
| memchr        | 9a179612d |         11 |    64 |            246 |          246 |       0 |     0 |           246 |         246 |       0 |     0 |    0 |
| minijinja     | f42734b6e |          2 |   161 |              1 |            1 |       0 |     0 |             2 |          11 |       0 |     9 |    1 |
| mio           | b6b716778 |          1 |    82 |              0 |            0 |       0 |     0 |             0 |           0 |       0 |     0 |    0 |
| notify        | 0726d90a2 |          2 |    50 |              2 |            3 |       0 |     1 |             2 |           3 |       0 |     1 |    0 |
| num-traits    | 1166177ec |          1 |    21 |            408 |          408 |       0 |     0 |           408 |         408 |       0 |     0 |    1 |
| once_cell     | 80fe900b2 |          1 |    20 |             15 |           15 |       0 |     0 |            15 |          15 |       0 |     0 |    0 |
| parking_lot   | e20a42cb1 |          2 |    45 |             15 |           15 |       0 |     0 |            15 |          15 |       0 |     0 |    0 |
| proc-macro2   | 45fcac26d |          2 |    27 |              0 |            0 |       0 |     0 |             0 |           0 |       0 |     0 |    0 |
| rand          | 173fb5e2d |          2 |    44 |              0 |            0 |       0 |     0 |             0 |           0 |       0 |     0 |    0 |
| rayon         | 599425d4a |          3 |   191 |              1 |            1 |       0 |     0 |             1 |           1 |       0 |     0 |    2 |
| regex         | fde4946d4 |          2 |   227 |           2504 |         2504 |       0 |     0 |          2504 |        2504 |       0 |     0 |    1 |
| reqwest       | 34ad16428 |          2 |    74 |             33 |           33 |       0 |     0 |            33 |          33 |       0 |     0 |    1 |
| ripgrep       | 496a9db8a |          2 |   105 |            670 |          670 |       0 |     0 |           670 |         670 |       0 |     0 |    1 |
| rust-smallvec | 630fcf9a5 |          1 |    57 |              2 |            2 |       0 |     0 |             2 |           2 |       0 |     0 |    1 |
| rustlings     | ab8910d57 |          3 |   221 |            204 |            0 |     204 |     0 |           204 |           0 |     204 |     0 |    0 |
| serde         | 8efca9250 |          2 |   208 |              2 |            1 |       1 |     0 |             1 |           0 |       1 |     0 |    0 |
| starship      | d12b19df5 |          1 |   264 |              0 |            0 |       0 |     0 |             0 |           0 |       0 |     0 |    0 |
| syn           | 7774c5a92 |          5 |   133 |              4 |            4 |       0 |     0 |             4 |           4 |       0 |     0 |    2 |
| thiserror     | 6e9c31876 |          1 |    70 |              1 |            1 |       0 |     0 |             0 |           0 |       0 |     0 |    0 |
| time          | 3ce104839 |          1 |   189 |            149 |          149 |       0 |     0 |           149 |         149 |       0 |     0 |    1 |
| tokei         | c14f74471 |          2 |    25 |             32 |           32 |       0 |     0 |            35 |          35 |       0 |     0 |    0 |
| toml          | f7d8a45cb |          1 |   166 |             23 |           20 |       6 |     3 |            23 |          20 |       6 |     3 |    0 |
| tracing       | 17d0fa510 |          3 |   264 |              7 |            7 |       0 |     0 |             7 |           8 |       0 |     1 |    0 |
| uuid          | 168eb39ed |          2 |    46 |             15 |           15 |       0 |     0 |            15 |          15 |       0 |     0 |    1 |
| walkdir       | b060d3a17 |          1 |    47 |             72 |           72 |       0 |     0 |            72 |          72 |       0 |     0 |    1 |
| wasm-bindgen  | 8b1d0ffa7 |          7 |  2468 |              4 |            4 |       0 |     0 |             5 |          23 |       0 |    18 |    1 |
| zoxide        | 155acd3c8 |          1 |    25 |              0 |            0 |       0 |     0 |             0 |           0 |       0 |     0 |    0 |

What stands behind the numbers that are not 0:

- rustlings: its 204 errors are in exercises that belong to the excluded workspace `dev`. The root package only embeds them. rasp called them checked and said `no problems`. The binary of the whole second sweep still did that, because a `Cargo.toml` that rustlings also embeds names each exercise with `path = ..`; that was fixed after the sweep and only rustlings was run again. Now they are skipped as `only read as text by an include_str! or include_bytes!`, and a run on one of them says `no file was checked`. The findings themselves are still not shown; run rasp for `dev` to get them.
- cortex-m, after: `can't find crate for core` is replaced by a message that names the missing target. In this run `thumbv7m-none-eabi` was installed, which was not so before.
- toml and notify: a finding inside a macro is shown at the place where the macro is used. This was so before and is on purpose.
- serde: the duplicate `panic_impl` of a `no_std` program in its test build is excused. This was so before and is on purpose.
- Every other "extra" is `cargo/unused_dependencies` or `cargo/redundant_homepage` in a `Cargo.toml`. cargo prints these to stderr only, so they are not in the JSON that the comparison reads.

### rasp lint --fix

19 projects (anyhow, bitflags, bytes, dust, env_logger, fd, hyperfine, insta, json, just, log, memchr, mio, notify, ripgrep, tokei, uuid, walkdir, zoxide) with a set of pedantic and nursery lints that offer fixes, compared with `cargo clippy --fix`. This was measured on a build before fault 8 and the last part of fault 1 were fixed; zoxide, fd, uuid, walkdir and mio were run again with the final build, again without a new compile error (files fixed by rasp and by cargo: zoxide 18 and 18, fd 21 and 0, uuid 15 and 3, walkdir 18 and 0, mio 10 and 10).

- No project had a new compile error after `rasp lint --fix`. `cargo clippy --fix` left 3 in just.
- rasp fixed more files in fd (21 against 0), insta (46 against 0), hyperfine (32 against 4), walkdir (18 against 1) and uuid (15 against 3), because cargo gives up when one fix breaks the crate.
- rasp fixed fewer files in just (3 against 73) and ripgrep (53 against 80), because it takes back all fixes of a package when it cannot tell which one broke it. It names those files.
- rasp fixed fewer files in anyhow, bitflags, memchr and notify, because a second workspace, such as `fuzz`, compiles the same files. This is documented. It was silent and is now told.
- With one named file only that file changed, also when it holds modules with `#[path]` or `include!`.

## Faults and fixes

1. **Files that were never compiled counted as checked.** `rasp lint` in rustlings: exit 0, `no problems`, 204 errors not told. A file that generated code embeds with `include_bytes ! (..)` is now told as skipped. Test `a_file_that_generated_code_only_embeds_is_not_called_checked`.
2. **No reason when cargo cannot choose a version.** In rayon `ci/highlander` rasp only said that cargo failed. It now names the conflict that cargo prints below. Test `a_dependency_that_cannot_be_chosen_is_told_with_its_cause`.
3. **A missing Rust target was blamed on the code.** cortex-m gave `can't find crate for core`. rasp now names the target and `rustup target add`, exits 2 and skips only the files that wait for it. Test `a_rust_target_that_is_not_installed_is_named_with_the_way_to_install_it`.
4. **A finding without a place was lost.** `[lints.rust] nosuch = "warn"` was not told at all. With `unknown_lints = "deny"` rasp exited 2 with ``could not compile `v` (lib) due to 1 previous error`` and did not name the lint. It is now the finding `rustc/E0602` on `Cargo.toml`. Test `a_lint_level_for_an_unknown_lint_is_told`.
5. **The lints of cargo for `Cargo.toml` were lost.** As warnings they were not told at all. With `unused_dependencies = "deny"` rasp exited 2 and said that clippy could not lint the project. They are now findings with the rule `cargo/<lint>`. Test `a_lint_of_cargo_for_a_manifest_is_told`.
6. **Files left unfixed without a word** when two workspaces compile them. There is now one note with the first file and the number of the others. Test `a_rust_file_that_is_left_to_two_workspaces_is_named`.
7. **Good fixes taken back** in a crate that only waited for another crate that a fix had broken. The broken crate now loses its fixes first. Test `a_rust_fix_stays_when_only_a_crate_below_does_not_compile_with_its_own`.
8. **`--fix` broke the code for another system.** An import or a `mut` that only code below `#[cfg(windows)]` uses was removed on Linux; `cargo check --target x86_64-pc-windows-msvc` then failed with E0425 and E0384. `cargo clippy --fix` does the same. rasp now keeps them and still reports them. Test `a_rust_fix_keeps_what_only_conditional_code_uses`.

Each of these tests fails with the binary of the base. The branch is rebased on main at 0f7815811 (#1007), which holds #982; the first measurements were made before #1007.

Decisions taken: findings of cargo and findings without a place are put on the `Cargo.toml` of the package, line 1 when cargo names none. In fault 8 rasp differs from clippy on purpose, because a finding that stays is better than a build that breaks elsewhere; `site/src/pages/docs/languages.astro` says so.

## Known differences that stay

- Fault 8 is judged by names in one file. An import that a module in another file uses through `super::*`, and a trait of which conditional code only calls the methods, are still removed, as `cargo clippy --fix` does.
- Warnings of cargo that are no lints, such as `unused manifest key`, are not reported.
- A procedural macro that ends the compiler (syn `tests/features`) gives a weak message.
- Files of axum, chrono, rayon and syn that are compiled only as a path dependency of another workspace are called not compiled by their package. That is true for the package, though another run of cargo read them.
- `--fix` takes back a whole package when no single file can be blamed.
- Without network and with an empty registry, rasp exits 0 and says that the crates wait for `cargo fetch`. This is documented.

## For others

- `rasp lint --diff src/lib.rs` on a Rust file prints the findings and no diff, exits 0 and does not say that Rust is left out. Its help says that a diff is printed and that it exits 0 only without one. For Python, `rasp lint --diff a.py` prints the diff and exits 1.
- The file `REPORT.md` of the evaluation stands at this path on main. This report replaces it only in the last commit of this branch; leave that commit out when the work is taken.

## Cases tried by hand, without a fault

A toolchain that is not installed, a toolchain file with a wrong path or broken syntax, Rust 1.70.0 without the clippy component, Rust 1.85.0 with it, a broken `Cargo.toml`, a broken and a newer `Cargo.lock`, an unknown edition, editions 2015 to 2024, a bad `clippy.toml`, no network, a source file that is not UTF-8, `--fix` with a byte order mark and Windows line ends, features of the workspace, and a build script that fails.

## Checks

On the final state, in Linux with 4 cores and Rust 1.101.0:

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: clean.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`: clean, with stand-ins for the assembler and archiver of Windows, which the build script of `psm` calls. So only the Rust code was checked.
- `cargo test --workspace --no-fail-fast`: 8873 passed and 97 failed, in 16 test files (12 of `deadcode_*`, `oxlint_parity`, `ruff_parity`, `grep_parity`, `fmt_js_unformatted`). All of them compare with a program that this container does not have (knip, vulture, oxlint) or has in another version than the workflows name (ruff 0.16.9, ripgrep 14.1.0, prettier 3.10.2). Exactly the same 97 fail with the binary of the base.
- Every commit builds on its own (`cargo check --bin rasp`, before the rebase on #1007).
- `tests/rust_unchecked.rs` also passes with Rust 1.100.1 (before the rebase).
- The new tests and the changed one: 30 times with 8 threads, and 40 times in 8 processes at once, on 4 cores, no failure; 30 times again after the rebase.
- As a user who is not root (before the rebase): `honest_files`, `left_files_fail` and `lint_rust_workspaces` pass. In `rust_unchecked` 2, in `missing_tools` 1 and in `honest_lint` 2 tests fail there. The reasons are in this container: two tests start cargo by its path below `/root`, and three cannot load the certificates to download lychee, mago and shellcheck. All five pass as root.
- `scripts/bench.py count --limit 3`, set up as in the job "No command gets slower" (before the rebase): the largest change is `lint warm` with +1.2%, `files` +0.4%, all others within 0.1%.

## Not tried

- macOS and Windows, apart from `cargo check` for Windows.
- Projects that need a nightly toolchain (image `fuzz-afl` says so in both tools), and real embedded builds with every target installed.
- Private registries.

FIX READY df7c764f6bfb554acb6e8009da8a64ff69111221
