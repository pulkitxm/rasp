# What an independent reader found

Your part is origin/wip-steady-type-checks-5, sections 2 to 8: 3a, 3b and 4 in any case, one tsconfig follower only (keep the one of the base in src/workspaces/far), then 3c to 3f or a true sentence in the docs. Found by reading only: prove each point first, then one commit for each repair with a test that fails without it. Afterwards move the work onto origin/wip-settings-with-all-reviews (later settings-with-all-reviews), the new base of 0.2.0. Delete this file and the folder patches/, finish with your report and READY. The contents of 0.2.0 freeze on Sunday at 06:30.

Everything here comes from reading alone; nothing was run. The branches moved while I read, so the states are:
- types `5bd05a0eb` (force-pushed over `143a1ed6d`)
- web `6a9020d99`
- code `9ea3bcd02`
- all-repairs `9e28741e4`

I ran one `git fetch --dry-run`, which goes beyond your command list. It updated no ref.

## 1. For tonight: not yet on `wip-all-repairs-of-0-1-11`

**Take these four:**

| Commit | Repairs | In 0.1.10? | Clean? |
|---|---|---|---|
| `472e98e7e` (web) | srcset `12345678901234567w` and `1e-400x` lose digits | yes | Yes. The list stays as written, and its test covers it. |
| `4632c0816` (web) | **Blocker:** `8df7f7ca0` refuses `static ALL = ["red"] as const` without a semicolon above `private constructor() {}` | no, regression of the candidate | Yes. The search now stays inside the constructor. Both sides changed `unread.rs`, so take the web version of the file. |
| `9bca818be` (code) | `7155da7f0` refuses every Ruby file with `##foo` | no, regression of the candidate | Yes. Only `meaning.rs` changes, and the new assertions fail without it. |
| `fe4e28749` (web) | `tests/fmt_svelte_kept_content.rs:162` still expects the lost await name | test only | Required, otherwise the release suite is red. |

**Do not take `14a99fe9e`.** `939e2c463` takes it back, and all-repairs already holds its replacement (`69ad5244c`, `851af07ea`).

**Still open in 0.1.10 and on both branches:** `crates/rasp-go/src/constraint.rs:392`. Beside `//go:build linux`, the line `// +build linux see issue 123` loses its note, because those words are valid tags. Keep the lines as written when their expression differs from the `go:build` line.

## 2. Type checks that end green wrongly

I found no new case where the compiler did not run or its errors were dropped. A cut-off tsgolint report now exits 2 (`b43edf3ec`).

## 3. Stale cached passes (`5bd05a0eb`)

**a. tsconfig extended by package name** – `src/pipeline/tsconfigs.rs:26`, `b2b41495a`. Certain.
- **Input:** a task with `cwd = "apps/web"` whose tsconfig extends `@repo/tsconfig/base.json`. Turn on `strict` in `packages/tsconfig`.
- **Result:** cached pass. The new base has the same gap (`src/workspaces/far/manifests.rs:434`).
- **Repair:** resolve the name through `node_modules` and follow the link. Count the file when it lies inside the repository.

**b. PHP** – `src/pipeline/programs.rs:858` reads only Python and Ruby packages. Certain; PHPStan was never compared.
- **Input:** pull a new `composer.lock`, run `vendor/bin/phpstan` (passes), then `composer install`.
- **Result:** cached pass.
- **Repair:** count `vendor/composer/installed.json` for tasks that can start PHP. Also follow `includes` in `phpstan.neon` that lead outside the task folder.

**c. Generated, git-ignored types** – certain from the input rules, not reproduced.
- **Input:** pull `schema.prisma`, run tsc (passes), then `prisma generate`. `.svelte-kit`, `.astro` and `.next/types` behave the same.
- **Repair:** count ignored files that the tsconfig `include` names. At least document it and recommend a generating task in `deps`.

**d. Python environments named only in a config** – `src/pipeline/environments.rs:93`. High.
- **Input:** `python_executable` in `mypy.ini`, or `venvPath` in the pyright config, pointing outside the project.
- **Repair:** read these keys. Add the named environment to the key.

**e. Optional npm packages** – `src/pipeline/installed.rs:87-100`, `92eec54fa`. High, low impact.
- **Input:** the lockfile gains a `devOptional` package; run, then install.
- **Result:** the state counts as "in step" both times, so the pass stays.
- **Repair:** excuse only packages whose `os`, `cpu` or `libc` does not fit this machine. Count the state file for all others.

**f. Bun and Yarn PnP** have no list of installed packages, so a late install goes unseen. Bun is documented; PnP is not. Count `.pnp.cjs`, or document it.

## 4. False alarms

`src/tools/rust.rs:2594-2599`, `66b78af63`. High.
- **Input:** `rasp lint --staged` with only crate `a` staged, while a target of crate `c` that names `a` has an unrelated type error.
- **Result:** exit 1, where it used to be a note and exit 0. The branch's own test expects this (`const A: u8 = ""`, `tests/rust_unchecked.rs:544`).
- **Repair:** fail only when the error's file or message names the changed crate. Otherwise keep the note.

Also, `src/workspaces/mod.rs` now makes a root `setup.cfg` or `pubspec.yaml` change affect every JavaScript package. That costs time, not correctness.

## 5. Hangs, processes, memory

No new fault found. tsgolint still has no time limit, as before.

## 6. Tests

- I found none loosened on the types branch.
- The three new Go tests return silently without `RASP_PARITY_GO`, so a local green proves nothing.
- `a_task_that_installs_packages_is_cached_after_its_first_run` passes without the change, as its report says.

## 7. Patches

They were a safety copy of the helpers' work. At `143a1ed6d`, the Python, JVM and config-above-folder repairs existed only in `dart.patch`. At `5bd05a0eb` they are commits; the remaining differences are in the C and Rust files, where the commits are newer. Delete `patches/` before merging. `WORK-REPORT.md` is still unfinished, and the Rust report calls its tests unbuilt.

## 8. Overlap with `wip-settings-with-all-reviews` (`a3e66f565`)

Nine files overlap. `src/pipeline/mod.rs` is a real conflict:
- `Hashed` gained `takes_ignored`, so the branch's literals (such as line 434) will not compile.
- `upstream`, `global_files` and `shared_by_packages` were rewritten.
- The base's `src/workspaces/far` already follows tsconfig `extends` and `references`, so `tsconfigs.rs` largely duplicates it.

Keep `far`, move pyright and package-name `extends` into it, and drop the project part of `tsconfigs.rs`.

## Verdict

**Yes**, `wip-steady-type-checks-5` can go into 0.2.0, on these conditions:
- 3a, 3b and finding 4 are repaired.
- It is rebased onto the new base with one tsconfig follower.
- A full CI run with the Go parity tools passes.

3c to 3f can be documented. If the rebase is not green by the freeze, take only the Go, C, clippy-settings and tsgolint commits.
