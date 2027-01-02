# Group three of 0.1.11, first half: scripts of components

URGENT, for the release 0.1.11 of tonight: this comes before everything else you do. What is not pushed by 17:25 Indian time (11:55 UTC) stays out of it. The session that wrote these repairs ended without correcting what a reader and a tester found in them, so you take it over. Save your own work first, then: git fetch, a worktree on origin/wip-all-repairs-of-0-1-11 at 09070229a (all repairs of 0.1.11, on top of 0.1.10; no rule or setting of 0.2.0). Prove each point first. One commit for each repair with a test that fails without it, and push each one AT ONCE to the branch named below; another session takes them from there. Run cargo clippy --workspace --all-targets --locked --exclude 'rasp-oxc-*' --exclude rasp-oxlint -- -D warnings before each push. Use helpers of your own, one for each area. Delete this file from your own branch when you are done and go on with your work.

PUSH TO THE NEW BRANCH wip-group-three-scripts. Your points, in crates/rasp-oxc-linter/src/loader/partial_loader: point 8 of the tester first (worse than 0.1.10), H with its addition, G, point 5 and 9 as far as small, and the lang of a script tag (vue.rs takes the first lang in the tag: name="language-menu" or generic="T extends { lang: string }" before lang="ts" makes a healthy file red). No file in which 0.1.10 finds something may be silent: compare with the released 0.1.10 over at least 3,000 public .vue, .svelte and .astro files. Then point E.

## The reader
# Findings of an independent reader, to be repaired before 0.1.11

For the session that works on this branch: you own the whole group "scripts of components, fixes, migrations" of 0.1.11, also where other branches repaired the same. For the session that puts 0.1.11 together: take this group from here once this file is gone again; until then go on with the other groups. Found by reading only (right-answers = this branch, abce1b035): prove each one first. Repair A, B, C, D in any case, then H, G, E, F. Commits with tests that fail without them, then your report with its READY line, and delete this file.

A. A neighbouring section is deleted (src/migrate/ini.rs:26). `[flake8]` and below it `[mypy]  # strict`, then --remove-sources: header() wants the line to end in `]`, so the mypy section goes too, without a word. Take header() and the check rest == text from 897c2129d (wip-review-config-and-migrate-1), and keep your buffer for comments, because 897c2129d loses a comment that a blank line follows.
B. Excludes of Black still become wrong globs (src/migrate/python.rs:243-275). extend-exclude = 'generated' becomes `generated`, but Black also leaves out schema_generated.py, which the next rasp fmt rewrites. `/migrations/generated/` becomes a glob from the top, so app/migrations/generated/ gets formatted. `^/docs/` becomes `docs`, so src/docs is no longer looked at. Use *...* for open ends, **/ before paths with slashes, and ./ only for alternatives that begin with ^.
C. 5404ae8d5 of wip-review-config-and-migrate-1 puts ./ before every alternative: `^/docs/|/build/` gives ./build, so src/build gets formatted, and `(^/docs/|...)` gets none. Decide for each alternative inside of your exclude_glob, and keep the tests of both.
D. Configs of hooks are deleted although something was lost (src/hooks/migrate.rs). lefthook `run: black --line-length 100 {staged_files}` becomes `rasp fmt {staged_files}` and lefthook.yml goes (note_dropped_words, :279). A commit-msg job with `commitlint --edit {1}` returns early (:822), before skip, env and unknown keys are read. A .pre-commit-config.yaml with a hook of `stages: [manual]` (:1509) goes when nothing else is given to pre-commit. Count all of these through lose(), look at the keys before the early return, and keep lost per source, so that husky, simple-git-hooks and pre-commit files are kept too.
E. With --fix-suggestions two of the twelve repaired rules still delete a comment: `new Set(foo // the ids` line end `?? [])` (no_useless_collection_argument.rs:178) and `type Shop = // the shop` line end `{...}` (consistent_type_definitions.rs:155). The guard in context/mod.rs:548 covers safe fixes only. 0ee6ea1f5 and 6e9e4008a of wip-review-lint-fixes-1 check every fix in one place: take them as far as they fit to 0.1.10.
F. A second run of isort can take over settings that were never used (d6b98003d, python.rs:554): with .isort.cfg and [tool.isort] in pyproject.toml the second one is not named. Look at the tables of pyproject.toml in the_one_in_use as well. Take d6b98003d and dc6eb83f2 with that.
G. Astro: `---`, `debugger;`, `---<p>a</p>`: the closing fence must stand alone (astro.rs:74), so the block is passed over and lint is green. Accept text behind it, as src/deadcode/js/blocks.rs does.
H. `<!--` outside of scripts hides a script here: `<div title="<!--">`, content: "<!--" in a style, `<!-- a --!>`. 592fbe112 and 1b217cc4e of wip-review-html-css-json-1 are right there, but they lose the script at `</script >` and the block of Astro behind a byte mark, a comment or text at the opening fence. Take find_script_start from 592fbe112, and find_script_end and opening_fence from your b64c003d1, with the tests of both.
Older and also worth it: a self-closing `<script src="x.js" />` before another script swallows that one, and JSON-LD scripts in Svelte are read as code.

Right according to the reader: f2662f85a, dc6eb83f2, the other ten rules of 6f7396435, the globs of ESLint and lefthook in 8be692f33.

To H: find_script_start of 592fbe112 hides a script on its own (partial_loader/html.rs:149-151 there). `{/* the <style> below is global */}`, then `<script>debugger;</script>`, then `<style>h1{}</style>`: the word in the comment counts as an opening tag, and everything up to `</style>` is passed over. `<title>` and `<textarea>` in running text do the same. Pass over such an element only when neither its tag nor the text that would be skipped holds `<script`, else step over the tag alone. Put this input into the tests.
To the far folders: the session of wip-far-folders-in-0-1-11 goes on with your 9abac4f3b and has replaced src/workspaces/far.rs by a folder. Its version goes into the release. Stop your own work on that file ("read each manifest once", "remember manifests and places") unless that version lacks it, and then tell it in your report.

## The tester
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
