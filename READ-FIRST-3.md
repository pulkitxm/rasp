# Far folders, needed for 0.1.11 by 17:20 Indian time (11:50 UTC)

The tester measured your state 9ce5f3a1; check your newest state first, some of it may be repaired. Required, each with a test, otherwise the far folders cannot go out tonight: 10 and 20 (time in a repository with 100, 200 and 500 libraries must stay close to 0.1.10: read each manifest and each folder once per run) and 19 (an absolute path counts only inside of the repository or beside it, never a system folder, the folder for temporary files or the home folder). If 10 and 20 cannot be solved in time, give up following what a manifest outside names in its turn and keep the direct folders only: simple and fast beats complete tonight. Also look at the manifests that are never cached any more (the 7 of 130 real packages): where a property cannot be read, 0.1.10 cached the task, so a doubt may not switch the cache off for a file that belongs to another system (.vcxproj). 11 to 16 and 21 are for 0.2.0. Push each repair at once. Then delete this file.

Added at 16:55: the tester found the cause of the square time (points 10 and 20) and has a repair, proven just now: resolve only the aliases that are used, and each target once (follow_aliases and use_alias in src/workspaces/far/mod.rs, Beyond::of in src/pipeline/mod.rs). It comes as a patch in the folder patches/ of wip-stranger-tries-0-1-11. Do not write it a second time: fetch that branch, read the patch, take it with a test.
Added at 17:01: the full run on 09070229a failed the job "No command gets slower": run warm +3.2 % instructions (limit 3 %, 34,128,853 to 35,210,311), plan +2.9 %. The limit stays. The cause is the reading of the far folders in a project that has none: ask first whether a manifest can lead out at all (one search for `..`, `file:`, `path` in the bytes that are read anyway) and do nothing else when not. Measure with scripts/bench.py count, run warm and plan, and write both numbers into the report; aim below 2 %.


Added at 16:45, an independent reader of the state on wip-all-repairs-of-0-1-11 (93b3b12e8) found B and C below: both are needed tonight, in src/workspaces/far/above.rs. The rule behind them: what is above a task and cannot be understood raises no doubt, as in 0.1.10; it counts its global files. His table says that the square time is repaired (mod.rs:355): measure it with 500 libraries and write the number down. D to G are for 0.2.0.

Read by code only at 93b3b12e8, nothing was run. Line numbers refer to that state; the branch moved afterwards, but only in READ-FIRST.md.

**1. Listed points**

Reader (READ-FIRST.md; files in `src/workspaces/far/`):

| Point | Repaired | Where |
|---|---|---|
| 1 | yes | code.rs:299, 428 |
| 2 | yes | mod.rs:111 |
| 3 | yes | manifests.rs:925 |
| 4 | yes | mod.rs:608 |
| 5 | yes | manifests.rs:655, mod.rs:404, 250, names.rs:60, pipeline/mod.rs (`sort_by_cached_key`) |
| 6 | half | code.rs:60, mod.rs:593; see C |
| 7 | yes | manifests.rs:460 |
| 8 | yes | names.rs:66 |
| 9 | yes for `--affected` | mod.rs:355 |

Tester (READ-FIRST-2.md):

| Point | Repaired | Where |
|---|---|---|
| 1 | half | mod.rs:481, only for `Directory.*` files; see D |
| 2 | half | above.rs:311, only npm/pnpm; see B |
| 3 | half | cache.rs `below_links`: at most 200 folders, but a single huge one is still walked whole |
| 4 | yes | migrate/python.rs:243 |
| 5 | yes | astro.rs `parse_frontmatter` |
| 6, 7 | no | accepted |
| 8 | yes | partial_loader/mod.rs `length_before_a_script` |
| 9 | yes | vue.rs, svelte.rs, astro.rs; a `lang="TS"` script itself stays unlinted |

**2. New faults** (0.1.10 caches A–E without trouble)

**A. Quadratic memory, around.rs:493. Repair tonight.**
- Input: project in a subfolder of the repository, lint, a minified one-line HTML page of 1 MB with 5,000 `../` links.
- Now: each link also stores the whole rest of the line, about 2.5 GB.
- Sure of the code; the size is calculated.
- Repair: `stops.chain([rest.len()]).take(MOST + 1)`. Add a test with one long line.

**B. Broken workspace that is not npm/pnpm, above.rs:312. Repair tonight.**
- Input: `nx.json`, no `workspaces`, one `project.json` with a comment (valid for Nx, strict JSON here), run task with `cwd`.
- Now: no such task without `inputs` is ever cached. A broken Cargo or uv member does the same.
- Sure.
- Repair: raise no doubt here, which is what 0.1.10 did. Count the global files of that folder instead.

**C. Gradle settings above, above.rs:673. Repair tonight.**
- Input: `cwd = "android/app"`, older Flutter template with `includeBuild("${settings.ext.flutterSdkPath}/…")`.
- Now: only lines with `includeBuild` are read, so the variable is unknown and the task is never cached. The same for any variable set on another line.
- Sure of the code; the template is from memory.
- Repair: let settings above the task raise no doubt. Compare `INSTALLED` with the last part of the name too.

**D. Own manifest, never cached. Not tonight; it says why.**
- `project.yaml` with two documents and a path such as `mountPath: /data` (manifests.rs:94, 229).
- `App.csproj` that takes `$(LibDir)` from `build/Common.props` (mod.rs:481).
- Sure.
- Repair: no doubt for unreadable generic YAML. Sort all `.props`/`.targets` first.

**E. Runs for unrelated changes, manifests.rs:881. Not tonight.**
- Input: `packages/native/CMakeLists.txt` with `target_include_directories(n PUBLIC ${CMAKE_CURRENT_SOURCE_DIR}/..)`.
- Now: all of `packages/` counts, so one translation file runs it again, also with `--affected`.
- Sure.
- Repair: treat include folders above the task as `seen`. Name it in the docs until then.

**F. Time. Not tonight.**
- `fmt` over packages of a project in a subfolder: the repository is walked again for the next start after each finished task (pipeline/mod.rs:654, around.rs:206). 0.1.10 did not do this for fmt.
- Far places load the workspace again in the same way (above.rs:278).
- Code sure, cost unmeasured.
- Repair: keep the file list and the workspace across `forget`. Check them by stamps.

**G. Outside the repository. Not tonight.**
- A link behind a link to a network drive is read whole (cache.rs `below_links`). 0.1.10 followed only the first link.
- Sure.
- Repair: follow second links only inside the repository. Name the others.

I found no new wrong "cached", endless loop or panic, and no fault with CRLF or Windows paths.

**3. Conditions of a6d996612**
- fmt compares with the folder of rasp.toml: met (pipeline/mod.rs `kinds_outside`, around.rs:273). JSON/YAML outside the project still runs fmt again, although the docs say "configs of formatters".
- Names of all files do not count for lint: met (around.rs:358). Only Python names count, as in 0.1.10.

**4. Tests that pass without the repair**
- `the_key_is_the_same_in_another_checkout`: does not prove the sorting, both checkouts have the same order. It does prove the `node_modules` part.
- `a_manifest_whose_values_grow…`: its Cargo case.
- The limit of 200 links has no test.
- `a_pipe_among_the_sources…` would hang, not fail.

**Verdict**
- 93394351c: take after repairing B and C.
- a6d996612: take after repairing A, which is one line.

If B and C are not clean in time, the commit is still safe: those tasks run uncached and say why. Do not ship a6d996612 without A.

## Findings

Proven with the program of 10:05 (9ce5f3a1), the same projects are cached with 0.1.10 (beside the nine points of READ-FIRST.md on `wip-far-folders-in-0-1-11`, which I do not repeat):

1. .NET, a property that is known too late (src/workspaces/far/manifests.rs, `dot_net`): for a task at the top, `App/App.csproj` is read before `Directory.Build.props`, because files come in the order of their names. `$(LibDir)/Lib.csproj` is then unknown, raises doubt, and the task is never cached. The same for `$(SolutionDir)`.
2. A workspace above a task with `cwd` that cannot be understood (src/workspaces/far/above.rs, `workspace_above`), for instance one broken package.json in another member: the task is never cached any more. In 0.1.10 it was.
3. Links behind links (src/pipeline/cache.rs, `below_links`): every link that is found behind a linked folder is now followed too, without a limit. A linked folder that holds a link to a large folder outside is walked whole.

Seen with 0.1.10, and the code is the same in 0e8ef11b with the repairs of 10:05 (both are also in READ-FIRST.md of `wip-right-answers-in-0-1-11`, here with one more input each):

4. `extend-exclude = 'pb2.py'` of Black with `x_pb2.py`, `'data/cases'` with `tests/data/cases/a.py`, `'/gen/out/'` with `a/gen/out/a.py`: `config migrate --remove-sources` says imported and removes the table, then `rasp fmt` rewrites the file that Black left out (src/migrate/python.rs, `exclude_glob`).
5. Astro: `--- <p>a</p>` and `debugger; ---` as the closing fence hide the whole block from lint, exit code 0. The compiler of Astro takes all of these.

6. A package that is a git submodule of its own (`packages/a/.git`) inside an npm workspace: a task in it stays cached after a change in the workspace package that it uses. The search for the workspace ends at the first folder with `.git` (src/pipeline/graph.rs, `place`; src/workspaces/far/mod.rs, `top`). Old gap, 0.1.10 does the same. Small; name it in the docs or search further up.
7. CMake, `add_subdirectory(${FOO_ROOT}/../src build)` with a variable of find_package: never cached, 0.1.10 caches it. It says why. Acceptable.

Scripts of components at 8c8cee37 of `wip-all-repairs-of-0-1-11`:

8. **Worse than 0.1.10, must be repaired.** Text that only names `<style>`, `<title>` or `<textarea>` above a script hides the script, as soon as a real element of that name closes below it. Lint then says "no problems":
   `printf '<template>\n<code>{{ "<style>" }}</code>\n</template>\n<script>\ndebugger\n</script>\n<style>a{}</style>\n' > a.vue; rasp lint`. 0.1.10 finds no-debugger. In Astro `{`<style>`}` or `<svg><title>a</title>` does the same. Cause: `length_before_a_script` in crates/rasp-oxc-linter/src/loader/partial_loader/mod.rs looks for `<script` in the tag, but not in the text that it passes over. When that text holds `<script`, step over the tag alone.
9. Old gaps, silent in 0.1.10 and now, so the sentence "every script of a Vue, Svelte or Astro file is linted" is not true yet:
   - .vue: `<script lang="coffee">` or `lang="TS"` ends the search, the `<script setup>` below it is not read either (vue.rs, `SourceType::from_extension(lang) else return None`).
   - .vue: `data-lang="x"` before `lang="ts"` is taken for the language (`content.find("lang")`).
   - .vue and .svelte: only two scripts are read. `<svelte:head><script src=a></script><script async src=b></script></svelte:head><script>debugger</script>`: the script of the component is the third and is never read.
   - .astro: `debugger; ---`, `--- text`, `---{a}` and a block on one line.

Cached tasks, proven with the program of 10:05 (far folders at 9ce5f3a1); the newer state is tried as soon as it is built:

10. **Worse than 0.1.10, serious.** Time in a repository of the Nx kind: 500 libraries, one tsconfig.base.json with 500 `paths` that each library extends, three imports each. `rasp plan` had not ended after 40 s, 0.1.10 needs 0.43 s. `follow_aliases` walks and reads every reached folder again for each package. (Points 8 and 9 of READ-FIRST.md there; the number shows that it cannot go out without the repair.)
11. Old gap, small: a folder is first read as a package of the workspace without the member nested in it, then a manifest names it in full (`"include": ["../b/**/*.ts"]` with a member in `b/inner/c`, or `path` of `[lib]` in Cargo.toml). A change in `b/inner/c` stays cached. `Beyond::of` in src/pipeline/mod.rs passes over the second place because the folder is in `seen`; compare the folder together with what is left out.
12. Old gap, medium: `"extends": "@repo/tsconfig/base.json"` when only the package.json at the top names `@repo/tsconfig`: a change in packages/tsconfig/base.json stays cached. Fine when the package itself names it.
13. Old gap, medium: Gradle, `subprojects { dependencies { implementation(project(":core")) } }` in the build file at the top, or in a plugin of build-logic: a change in core stays cached.
14. Old gap, outside of git only: patches, overrides, `[patch]` of Cargo, Directory.Build.props and Gradle settings above the folder do not count.
15. Old gaps, rare: a Maven artifact named by a property, `baseUrl: "../.."` with a plain import, `package.workspace` of Cargo, vendored sources by source replacement, rust-toolchain.toml and .editorconfig above.
16. Runs too often, small: an import of `@o/s2` counts as a use of `@o/s`.

Lint and migrations, both old gaps of 0.1.10:

17. Medium, green although files are no longer read: `config migrate` writes the exclude of Black to `extend-exclude` of ruff, which also turns off lint there (and the exclude of Flake8 turns off fmt). `[tool.black] extend-exclude = '/snapshots/'` with `import os` in snapshots/a.py: lint reports F401 before the move and nothing after it. It belongs to `[tool.ruff.format] exclude` and `[tool.ruff.lint] exclude`.
18. Rare: `import/no-duplicates --fix` with both imports on one line at the end of the block of an Astro file pulls the closing fence onto the line of the import: `import {x} from './foo'; ---`. The block is then not read any more.

Formatter, 92,909 public files: with `biome.json` `{}` the 45,441 web files come out the same as with 0.1.10, and a second run changes nothing. Two old faults, practically never seen: `<b>< /* c */ u/></b>` is written as `</* c */ u />` (only with Biome style), and `import source, { a } from "m"` is refused there although it is valid.

19. **Worse than 0.1.10, found in a real project.** A system folder that a manifest names is read whole and counts in the key. The package react-native itself has `project(":packages").projectDir = file(System.getProperty("java.io.tmpdir", "/tmp"))` in settings.gradle.kts. rasp takes `/tmp` as a folder that the package is built from, hashes all of it (3.3 s instead of 1.0 s) and never hits, because something in /tmp always changes: `! b is not cached: files it reads changed during the run (env-manager.log)`. Small form: `include(":a")` and `project(":a").projectDir = file("/tmp")`. In the newer state (1a624463) `seen_beside` takes every text with a `/` in a far manifest, so `include_directories(/usr/include)` or `-L/usr/lib` in a far CMakeLists.txt or Package.swift would read these folders too (still to be proven). An absolute path should count only inside of the repository, or beside it, never `/`, `/tmp`, `/usr`, `/opt`, `/etc`, `/var`, the folder for temporary files and the home folder itself.

Real projects as a count of hits: 130 packages from npm, pub.dev, PyPI and crates.io, each a repository of its own with one task at the top, run twice. 0.1.10 keeps all. The program of 10:05 keeps 123. It never caches the template of Expo, @shopify/react-native-skia (Package.swift), react-native-fs (.csproj), async-storage, react-native-camera and react-native-video (`.vcxproj` of Windows with a property such as `$(ReactNativeWindowsDir)`), and react-native (point 19).

20. Number 10 measured further: 100 libraries 0.05 s with 0.1.10 and 5.9 s of processor time now, 200 libraries 0.09 s and 17.8 s, 500 libraries 0.4 s and more than 40 s. Even a plan for one task grows with the square: 1.3 s with 100, 5.9 s with 200.
21. Old gap, medium: Gradle, `apply from: "$rootDir/gradle-common/x.gradle"` in a subproject, the usual way to write it: a change of that file stays cached. The report of the far folders names it as not seen. `$rootDir` should lead to the folder of the settings file.
22. Old fault, only with Biome style, loses code: a comment `biome-ignore format` inside a member of a class that has no value: `declare x /* biome-ignore format: k */: number;` becomes `declare x /* biome-ignore format: k */;`. The type is gone, the property is `any`. The same with `abstract`. The check of comments passes because the comment is there. Rare, such comments stand above a member.
23. Old gap, green although broken: a broken rasp.toml in a folder below (`printf '[lint\n' > web/rasp.toml`): `rasp lint` from the top says "no problems", exit code 0, without a word. `check` and `fmt` end with 2.
24. Old gap: `lint --staged` and `check --staged` read the file on disk. A staged `debugger;` that is corrected on disk but not added again gives "no problems", and the commit holds it. `rasp hooks` puts the unstaged edits aside and is right.
25. Old gap, small: `check` leaves out a broken .oxlintrc.json without a word, exit code 0, `lint` ends with 2. With an unresolved merge `--staged` says "no file was checked", exit code 0.
26. Old gap, small: .pre-commit-config.yaml is removed although `fail_fast`, `default_language_version`, `verbose`, `log_file` and `require_serial` were dropped, and nothing says so.
27. Old fault, rare: `jest/prefer-spy-on` with --fix-suggestions writes code that cannot be read when a comment follows a dot: `foo[bar] = jest.fn()./* c */mockReturnValue(1)` becomes `.mockImplementation()/mockReturnValue(1)`. `oxc/only-used-in-recursion` with --fix-dangerously does the same to `function Test({a /* c */, b})`.

Real manifests, a second count: 223 public projects with 1,866 tasks, 16 never cached (the same projects as above, and four that were cut out of a larger repository).
