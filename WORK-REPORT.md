Can 0.1.11 go out? Not answered yet: the branch with all repairs holds no repair so far.

# A stranger tries 0.1.11 (R11)

In work. Tested at the moment: `release-0.1.11` (0e8ef11b) with b64c003d, f2662f85, 6f739643, 8be692f3, cde42cfe and the state 9ce5f3a1 of `wip-far-folders-in-0-1-11` on top, against the released 0.1.10.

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
