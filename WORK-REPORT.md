# The right answers that 0.1.11 needs (ROK)

Branch `right-answers-in-0-1-11`, started at 26a947d66. `release-0.1.11` has moved on since; the branch was not rebased, and it merges without a conflict. The work was done about 40 minutes later than asked: the count of instructions first failed the limit of 3% and had to be repaired.

## What was wrong and what changed

Every finding of the review was tried with the released 0.1.10 (section 1). Eight of them are serious there, the two that the brief named among them; seven are repaired here, the eighth (R5) is documented behaviour. Looking for more of the same kind found ten further faults (section 3; nine are repaired, N8 waits for the owner) and more than sixty ways in which a manifest names a folder that the task cache did not see (section 5). The branch has five commits:

1. **Cached tasks.** src/workspaces/far.rs reads which folders and files the manifests of a package name outside of it, and what those name in turn. They count in the key of a cached task, in the check whether a file changed during the run, and in `--affected`. A task with `cwd` in a package of a workspace now counts the packages it uses, as a task with `workspaces` did before.
2. **Scripts in .vue, .svelte and .astro.** More scripts are read: with attributes on lines of their own, with `</script >`, behind a script with `"<!--"` in a string; in Astro also the block between the fences when a byte mark, a comment or text on the line of the fence is there. `<\/script>` in such a file is no useless escape.
3. **knip.json.** The `ignore` at the top counts for the files of every package, as in knip.
4. **Fixes of the linter.** Twelve rules wrote code behind a `//` comment or left half a change. They now keep the code outside the comment or offer no fix.
5. **Migrations.** `config migrate --remove-sources` and `hooks migrate --remove-sources` keep lefthook.yml and .eslintrc.json when a part named in the tests was not taken over, keep the comment above the next section, and write globs for the excludes of Black that name a part of a file name with `_`, `-`, `\\.` or `$`.


## 1. Findings of the review, tried with the released rasp 0.1.10

Rules and settings that 0.1.10 does not have were proven with one real run per feature; the output stands in the row.

| finding | in 0.1.10 | input | what 0.1.10 did | serious |
|---|---|---|---|---|
| Move no code and no name into a comment when sorting imports. | does not exist there | organize imports of Biome | no such rule: `x Plugin 'biome' not found`, exit 2; the crate rasp-biome-rules is not in the tag. ruff I001 and oxlint --fix keep `a; start = a  # code` and every comment |  |
| Leave the unsafe fixes of Biome to a person in rasp check. | does not exist there | a rule `biome/...` | `x Plugin 'biome' not found`, exit 2; the crate rasp-biome-rules is not in the tag |  |
| Check the licences of packages again although package.json is unchanged. | does not exist there | rule for licences of packages | `rasp rules` lists 16 rules, none reads licences |  |
| Read no style sheet out of an XML file. | no | styles.xml with `<style>` and a URL, `no-comments = "error"` | only the real comment: `5:1 error comment found: <!-- c -->` |  |
| Count patched crates and crates of another workspace. | yes | `[patch.crates-io] serde = { path = "../vendor/serde" }`, task with `cwd = "app"` and `cache = true`, change vendor/serde/src/lib.rs; the same for a crate that belongs to another workspace | second run: `✓ 1 task finished (1 cached)`, the old output | **yes** |
| Count the folders that replace a package. | yes | package.json `"overrides": {"left": "file:../left"}`, also `resolutions`, `pnpm.overrides`, go.mod `replace`, `[tool.uv.sources]`; change left/index.js | second run: `✓ 1 task finished (1 cached)`, the old output | **yes** |
| Count the packages inside a folder that is named by path. | yes | `"b": "file:../vendor"`, a workspace package in vendor/x; change vendor/x/index.js | second run: `✓ 1 task finished (1 cached)`, the old output | **yes** |
| Read every script of a page to its end. | yes, in .vue and .svelte (pages in .html are not linted there) | a.vue: `<script>` / `debugger` / `</script >`; f.svelte: `</script` line end `>` | `✓ no problems`, `Linted 1 file`, exit 0; with `</script>` it reports no-debugger. `<script>a = "<!--"</script>` hides the second script too | **yes** |
| Write rel behind the comment of the last attribute. | no | `target="_blank" // opens a tab` in JSX, --fix-suggestions, react/jsx-no-target-blank | comment and attribute stay, no growth; the biome/ rule does not exist |  |
| Offer no fix that leaves code that cannot be read. | no | `for (; more() // there is more` / `;) {`, all categories, --fix, --fix-suggestions, --fix-dangerously | code still parses (`rasp fmt --check` reads it); the biome/ rules do not exist |  |
| Look for asterisks in comments byte by byte. | no | no-break space before `**` in a doc comment, all categories | no panic, findings of other rules come out |  |
| Write a redirect as Response.redirect. | does not exist there | a rule `biome/...` | `x Plugin 'biome' not found`, exit 2; the crate rasp-biome-rules is not in the tag |  |
| Count a break that leaves a switch early. | no | switch with `if (z) break;` and an else, no-else-return on | else kept with every kind of fix |  |
| Count a line end of Windows once in Swift. | no | CRLF file, findings on lines 4 to 6 | same lines as the LF copy; the swift-format rules do not exist |  |
| Follow enabled = false and max_size for every formatter. | does not exist there | `[[fmt.overrides]] options = { enabled = false }` | `unknown field `enabled` ... in [fmt.overrides.options]`, exit 2 |  |
| Move the includes of Biome with what they leave out. | does not exist there | biome.json + `config migrate --remove-sources` | "Found no ESLint, Black, isort or Flake8 config to migrate"; biome.json stays |  |
| Keep biome.json when its linter is off and something else is left. | does not exist there | biome.json + `config migrate --remove-sources` | "Found no ESLint, Black, isort or Flake8 config to migrate"; biome.json stays |  |
| Keep biome.json when an override of it cannot be moved. | does not exist there | biome.json + `config migrate --remove-sources` | "Found no ESLint, Black, isort or Flake8 config to migrate"; biome.json stays |  |
| Keep a config whose extends cannot be found. | no | .eslintrc.json with `"extends": ["./gone.json"]`; a broken .eslintrc.json | `not imported extends ./gone.json`, `kept .eslintrc.json: 1 setting not imported`; broken: `rasp: invalid .eslintrc.json`, exit 2 |  |
| Read parameter decorators and a return at the top of a script. | no | `constructor(@Inject() private till: Till)`; `return 1;` on the top level | both files are linted (no-debugger found in both) |  |
| Refuse nested rules that stand for too many selectors. | no | `a,b{` 30 deep, `rasp fmt`, ulimit 4 GB | formatted in 20 ms; there is no rule for CSS |  |
| Read the sources and the lock file of a uv workspace once. | no | `rasp workspaces`, 250, 500, 1,000 uv packages | 0.023, 0.030, 0.029 s |  |
| Read every script of a page that a browser runs. | does not exist there | `[lint.javascript] html = true` | `unknown field `javascript` ... in [lint]`, exit 2; a.html: `a.html has no linter in rasp, so it was not linted` |  |
| Check a style attribute with any white space before its equals sign. | does not exist there | `css-unknown-unit = "error"` | `rasp: unknown rule `css-unknown-unit` in [rules]`, exit 2 |  |
| Read the licences of a project from any folder. | does not exist there | rule for licences of packages | not in `rasp rules` |  |
| Leave scripts for Python 2 and TypeScript to their own language. | yes, only for a named file | `#!/usr/bin/env python2` / `print "a"`, `rasp fmt --check tool` | `invalid-syntax: Simple statements must be separated ...`, exit 2; a run on the folder does not look at it | no, loud and nothing changed |
| Read tags, ticks and byte marks of pages as they are written. | yes, in Markdown | a.md: two ticks, ` <!-- a --> `, two ticks; no-comments | `1:4 error comment found: <!-- a -->` inside a code span; .html and .astro are not read by no-comments there | no, one false finding |
| Follow globs with a wildcard into a project below. | yes, by knip.json, and wider | knip.json `"ignore": ["packages/*/made/**"]`, workspaces in package.json, `rasp deadcode` | `Unused files (1) packages/web/made/spare.js` from every folder; `--fix --fix-type files --allow-remove-files` deletes the file | **yes** |
| Start the Python globs of a named file in its folder. | no | `rasp lint --config ../team.toml` in src/ (a ruff config there) | F401 is reported, as ruff reads such globs from the current folder; a named rasp file does not exist for lint |  |
| Use [lint.actions] in a folder without a repository. | yes, by .github/actionlint.yaml | labels: [big-linux] in a folder without .git | `label "big-linux" is unknown`, exit 1 | no, false report |
| Let a package deny its warnings from every folder. | does not exist there | `[lint] deny_warnings = true` | `unknown field `deny_warnings` ... in [lint]`, exit 2; `--deny-warnings` exits 1 from both folders |  |
| Add up the lists of a file type in nested files. | does not exist there | `[spell.types.md]` | `unknown field `types`, expected `strict` in [spell]` |  |
| Give -c ruff.toml to the linter that reads it. | yes | `rasp lint -c ruff.toml` or `--config ruff.toml` with a .js and a .py file | `oxlint failed: Failed to parse oxlint config ... ruff.toml`, `incomplete`, exit 2 | no, loud |
| Read knip.json beside a named file without [deadcode]. | yes, other meaning | `rasp deadcode --config team.toml` beside knip.json | `warning: team.toml is not a plain object ... uses the default settings`, left.js reported; --config names a knip config there | no, it warns |
| Keep the escape that holds a script open. | yes, in .vue, .svelte, .astro with --fix-suggestions | `document.write("<script src='a.js'><\/script>")` | writes `</script>` into the string, `✓ fixed 1 problem`, then `Unterminated string`; `rasp fmt`: `unexpected end tag` | **yes** (only with --fix-suggestions) |
| Leave comments in JSON to json-syntax. | no | `{ // Tea` in appsettings.json | json-syntax accepts it, no other rule exists |  |
| Name JSON that is not searched for repeated keys. | does not exist there | `json-empty-object-keys = "error"` | `rasp: unknown rule `json-empty-object-keys` in [rules]`, exit 2 |  |
| Warn that a page is not checked instead of calling it wrong. | does not exist there | `html-lang = "error"` | `rasp: unknown rule `html-lang` in [rules]`, exit 2 |  |
| Let ignore_non_dom leave out elements that HTML does not have. | does not exist there | `html-lang = "error"` | `rasp: unknown rule `html-lang` in [rules]`, exit 2 |  |
| Leave out styles with character references. | does not exist there | `css-unknown-unit = "error"` | `rasp: unknown rule `css-unknown-unit` in [rules]`, exit 2 |  |
| Find the title of an svg that is written on one line. | does not exist there | a rule `biome/...` | `x Plugin 'biome' not found`, exit 2; the crate rasp-biome-rules is not in the tag |  |
| Suggest no code that does something else. | no | `if (delete shop.sign && open)`, every kind of fix | unchanged; the biome/ rule does not exist |  |
| Start no line with an array that continues the line above. | no | `const a = b` / `Array(1, 2).forEach(a)`, no-array-constructor --fix | writes `;[1, 2].forEach(a)` |  |
| Believe a package that says it is CommonJS. | does not exist there | a rule `biome/...` | `x Plugin 'biome' not found`, exit 2; the crate rasp-biome-rules is not in the tag |  |
| Share the names of classic scripts of a page, not of modules. | does not exist there | scripts of an .html page | `a.html has no linter in rasp, so it was not linted` |  |
| Follow max_size for piped text. | yes, by biome.json | `files.maxSize: 10`, `rasp fmt --check --stdin-filepath a.js` | `a.js is not formatted`, exit 1; without --check it formats the text; the file itself is left out with a warning | no, formats correctly |
| Look up what the formatter wrote in one step. | no | 10,000, 20,000, 40,000 commas in Swift | 0.14, 0.25, 0.41 s |  |
| Report a brace on its own line when it has room above. | no | `func paint()` above `{` | `2:1 warn Opening braces should be preceded ... swiftlint/opening_brace` |  |
| Name options of ESLint that hold null. | no | option with `null`, --remove-sources | moved whole into .oxlintrc.json with `"message": null` |  |
| Leave out options that the linter refuses. | no | `max-lines: ["error", {"max":"x"}]` | `not imported options of rule max-lines: oxlint cannot read them`, .eslintrc.json kept; rasp lint runs |  |
| Let a second run finish what the first one began. | no | migrate, then migrate --remove-sources | `removed .eslintrc.json`, exit 0 |  |
| Name the configs in folders further down. | yes, for configs 0.1.10 does not take over | web/.prettierrc, web/biome.json and others; control web/.eslintrc.json | names web/.eslintrc.json, web/.flake8, web/pyproject.toml; not the others, which rasp reads where they are | no, nothing is lost |
| Put a link back as a link when a move is taken back. | no | .eslintrc.json as a link to conf/e.json, --remove-sources | no move is taken back there; the link is removed, conf/e.json stays |  |
| Keep an else whose code cannot stand alone. | no | `else { const k = 2; }` above `const k = 3` | unchanged by every kind of fix |  |
| Write Number only where it is read. | no | `return-Infinity`, `typeof-Infinity`, all categories | `return-Infinity` stays, `typeof NaN` becomes `typeof Number.NaN` |  |
| Give a file that cannot be read the level of the strictest rule. | does not exist there | `css-unknown-unit = "error"` | `rasp: unknown rule `css-unknown-unit` in [rules]`, exit 2 |  |
| Keep the space behind a code point in a CSS string. | no | `"\201C\ x"`, `rasp fmt` | unchanged; the css- rule does not exist |  |
| Read INDEX.HTML as a page. | yes, for lint by other endings | A.JS and B.PY beside a.js and b.py, `rasp lint` | A.JS and B.PY are left out without a word (`Linted 2 files`); when named: `have no linter in rasp`. INDEX.HTML is formatted | no, file is not counted |
| Read only CSS in a style element. | no | `<style type="text/less">@a: 1;</style>`, `rasp fmt` | formatted as Less; the html- and css- rules do not exist |  |
| Say where the rules taken over from Biome do not look. | does not exist there | a rule `biome/...` | `x Plugin 'biome' not found`, exit 2; the crate rasp-biome-rules is not in the tag |  |
| Read long brackets of Lua and a # literal of Nim as text. | does not exist there | a.lua, a.nim, `no-comments = "error"` | no finding at all: no-comments does not read Lua and Nim there. The docs name the languages, the run does not |  |
| Show no comment inside character data. | yes, in .xml | `<![CDATA[ <!-- b --> ]]>`, no-comments | `4:1 error comment found: <!-- b -->`; .svg is not read | no, false report |
| Name a file type glob that can never match. | does not exist there | `[spell.types.notes]` | `unknown field `types`, expected `strict` in [spell]` |  |
| Name a mistake in a named rasp file as one of rasp. | does not exist there | `[lint.javascript]` | `unknown field `javascript` ... in [lint]`, exit 2 |  |
| Take a config path that is not UTF-8 after the equals sign. | no | `rasp check --config=d\xff/team.toml` | works like a path in UTF-8; for lint the option is a ruff or oxlint config |  |
| Say what extends does not bring into [lint.javascript]. | does not exist there | `extends = ["a"]` | `unknown field `extends``, exit 2 |  |
| Correct three sentences about rules for HTML and JSON. | does not exist there | text of the html- and json- rules | `rasp: unknown rule `html-lang` in [rules]`, exit 2 |  |
| Import process only for the bare name. | does not exist there | a rule `biome/...` | `x Plugin 'biome' not found`, exit 2; the crate rasp-biome-rules is not in the tag |  |
| Match globs for dependencies below the repository only. | does not exist there | a rule `biome/...` | `x Plugin 'biome' not found`, exit 2; the crate rasp-biome-rules is not in the tag |  |
| Look again when turbo.json changes. | does not exist there | `biome/no-undeclared-env-vars` | no rule reads turbo.json there (git grep turbo in src/watch and the linter: nothing) |  |
| Cut a fix out of a file at whole characters. | does not exist there | a rule `biome/...` | `x Plugin 'biome' not found`, exit 2; the crate rasp-biome-rules is not in the tag |  |
| Replace all octal escapes of a text in one run. | does not exist there | a rule `biome/...` | `x Plugin 'biome' not found`, exit 2; the crate rasp-biome-rules is not in the tag |  |
| Know the form of a Google OAuth token. | yes, in the rule secrets | `const t = "ya29.a0AfB_..."`, `rasp check` | `✓ no problems`; the rule never named this form. no-secrets itself does not exist | no, a missing pattern |
| Look at every member of a union for its type. | no | `{ v: string } \| { v: string[] }` in both orders, no-useless-spread | reported in both orders: the rule does not read types there. On a string this is a false warning |  |
| Cross no import that has braces and no names. | does not exist there | a rule `biome/...` | `x Plugin 'biome' not found`, exit 2; the crate rasp-biome-rules is not in the tag |  |
| Keep the Prettier config beside the style of Biome. | does not exist there | `[fmt] style = "biome"` | `unknown field `style` in [fmt]` |  |
| Say what whole_components does when it stands alone. | does not exist there | `[fmt] whole_components = true` | `unknown field` in [fmt], exit 2 |  |
| Say which rules the strict preset leaves off. | no | docs: what strict turns on | `rasp rules`: all 16 rules are on in strict |  |
| Count the rules that take options. | no | docs | no such sentence (git grep "rules take options": nothing) |  |
| Name every tool whose config rasp can take over. | no | `rasp config --help` | names the four tools it imports: ESLint, Black, isort, Flake8 |  |
| Name the rules of Biome in the list of third party code. | does not exist there | crates/rasp-biome-rules | not in the tag |  |
| Show the line that css-empty-source really names. | does not exist there | `css-unknown-unit = "error"` | `rasp: unknown rule `css-unknown-unit` in [rules]`, exit 2 |  |
| Read escaped quotes in the parity script. | does not exist there | scripts/biome-parity.py | not in the tag |  |
| Name the tables of rasp.toml on the pages about languages. | does not exist there | `[lint.actions]` | `unknown field `actions` ... in [lint]` |  |
| Let the test of the speed check tell a median of nine from one of three. | does not exist there | MEDIAN_OF in scripts/bench.py | git grep MEDIAN v0.1.10 -- scripts eval: nothing |  |
| Test two options of rules that no test used. | does not exist there | `css-unknown-unit = "error"` | `rasp: unknown rule `css-unknown-unit` in [rules]`, exit 2 |  |
| Keep the line ends of Windows in rasp.toml. | yes, in pyproject.toml and .oxlintrc.json | both with CRLF, `config migrate` | both files come out with LF in every line | no, only line ends |
| Keep the same selector in two layers apart. | does not exist there | `css-unknown-unit = "error"` | `rasp: unknown rule `css-unknown-unit` in [rules]`, exit 2 |  |
| Check two options of CSS rules with the settings. | does not exist there | `css-unknown-unit = "error"` | `rasp: unknown rule `css-unknown-unit` in [rules]`, exit 2 |  |
| Read CSS between <!-- and -->. | yes, in fmt, told openly | `<!-- a { width: 1px; } -->`, `rasp fmt` | `failed marks.css  the formatter would lose `<!--` and `-->` in this CSS at 1:1`, file unchanged | no, says so |
| Open: time grows with the square of findings that have a fix | no | 2,000 to 16,000 fixed problems with lint --fix | 0.07, 0.13, 0.17, 0.25 s |  |
| Open: a silenced syntax error in CSS hides that the file was not checked | does not exist there | `css-unknown-unit = "error"` | `rasp: unknown rule `css-unknown-unit` in [rules]`, exit 2 |  |
| Open: overrides in pnpm-workspace.yaml are not followed by the task cache | yes | `overrides: left: "file:./vendor/left"`, change vendor/left/index.js, `rasp run build` | `✓ build#app cached`, prints the old text `module.exports=1`; `--affected`: 0 packages | **yes** |
| Open: a package folder behind a symlink is not followed by --affected | yes | packages/real -> ../real, `"workspaces": ["packages/*"]`, change real/index.js | `rasp workspaces`: `Found 1 package` (the linked one is not listed); `--affected`: `0 packages affected by 1 changed file`. `rasp check --affected` and `rasp lint --affected` still report the changed file | no, its files are still checked |
| Open: biome/ rules leave a file out that the parser of Biome refuses (`with`) | no | `with (a) { b }` in d.js | linted: no-with and no-debugger reported |  |
| Open: Ctrl-C during the proof of migrate --remove-sources | does not exist there | `config migrate --remove-sources` | there is no proof step; each new config is written before the old one is deleted |  |
| Open: css-shorthand-property-overrides prints one line per pair | does not exist there | `css-unknown-unit = "error"` | `rasp: unknown rule `css-unknown-unit` in [rules]`, exit 2 |  |
| Open: css-duplicate-at-import-rules and layers | does not exist there | `css-unknown-unit = "error"` | `rasp: unknown rule `css-unknown-unit` in [rules]`, exit 2 |  |
| Open: function_name_whitespace and closure_parameter_position stay silent | no | `func  paint ()`, `value in` on a line of its own | both rules report |  |
| Open: [fmt.swift] tab_width without upper limit | does not exist there | `[fmt.swift]` | `unknown field `swift` in [fmt]` |  |
| Open: biome/no-this-in-static, no-octal-escape | does not exist there | a rule `biome/...` | `x Plugin 'biome' not found`, exit 2; the crate rasp-biome-rules is not in the tag |  |
| Open: json-syntax says nothing about .jsonc and tsconfig.json that do not parse | yes | `{"a" 1}` in a.jsonc, `{"a":` in tsconfig.json, `rasp check --rule json-syntax` | `✓ no problems`, `Checked 2 files`, also with --strict. The docs say for tsconfig.json that it is not checked; `rasp fmt --check` names both as failed | **yes**, small (documented) |
| Open: a file with [lint] and only an unknown key goes to the Python linter | does not exist there | `rasp lint --config team.toml` | each TOML file named to lint is a ruff config there |  |

## 2. Serious findings of the review that 0.1.10 has, with the input

Every command was run with `NO_COLOR=1 RASP_NO_DAEMON=1` in a new folder with `git init -q`.

### R1. A script whose end tag has a space or a line end in it is not linted (.vue, .svelte), and the run says "no problems"

```sh
printf '<script>\ndebugger;\n</script >\n' > a.vue
rasp lint            # ✓ no problems, Linted 1 file, exit 0 (also with --strict)
```

Repair: 852d0c26, but for .html only. vue.rs, svelte.rs and astro.rs still look for the exact text `</script>` on the review branch.

### R2. `ignore` of knip.json does not count for files in packages, and `--fix` deletes the file

Needs workspaces in package.json and no `workspaces` key in knip.json. knip 6.59.0 applies the list to every file (dist/graph/build.js line 62).

```sh
mkdir -p packages/web/made
echo '{"name":"root","private":true,"workspaces":["packages/*"]}' > package.json
echo '{"ignore":["packages/web/made/**"]}' > knip.json
echo '{"name":"web","main":"index.js"}' > packages/web/package.json
echo 'console.log(1)' > packages/web/index.js
echo 'export const a = 1' > packages/web/made/spare.js
rasp deadcode        # Unused files (1) packages/web/made/spare.js
rasp deadcode --fix --fix-type files --allow-remove-files   # removed ... 1 files: spare.js is gone
```

Repair: d177daaa does it for the new `[deadcode]` table only. For knip.json nothing: `root_ignore` in src/deadcode/js/mod.rs stays empty when knip.json has no `workspaces`. (`ignoreFiles` works.)

### R3. The suggestion of no-useless-escape ends the script of a .vue, .svelte or .astro file (only with --fix-suggestions)

```sh
cat > a.vue <<'EOF'
<script>
export default { mounted() { document.write("<script src='a.js'><\/script>"); } };
</script>
EOF
rasp lint --fix-suggestions   # ✓ fixed 1 problem, then: 2:45 error Unterminated string
```

Repair: 7c4b5b03.

### R4. A task stays cached after a change in a folder that `overrides` of pnpm-workspace.yaml names

```sh
mkdir -p vendor/left app
echo '{"name":"left","version":"1.0.0"}' > vendor/left/package.json
echo 'module.exports = 1' > vendor/left/index.js
echo '{"name":"app","dependencies":{"left":"^1"}}' > app/package.json
printf 'packages: ["app"]\noverrides:\n  left: "file:./vendor/left"\n' > pnpm-workspace.yaml
printf '[tasks.build]\nrun = "cat ../vendor/left/index.js"\nworkspaces = true\ncache = true\n' > rasp.toml
rasp run build; echo 'module.exports = 2' > vendor/left/index.js
rasp run build       # ✓ build#app cached, prints module.exports = 1
```

Repair: none, listed as still open.

### R5. JSON with comments that does not parse is "no problems" (small, half documented)

```sh
printf '{"a" 1}\n' > a.jsonc; rasp check --strict      # ✓ no problems, Checked 1 file
```

The docs say that tsconfig.json and others of that kind are not checked; the run does not say it. `rasp fmt --check` names the file. Repair: none, listed as still open.

## 3. Further serious faults of 0.1.10 that the review did not name

None of these has a repairing commit on the review branch: the code named here is unchanged there.

### N1. A .vue file with a line end (or a tab) directly after `<script` is not linted at all, and `rasp fmt` itself writes that form

Most frequent of all: Prettier and `rasp fmt` break every long script tag like this. A syntax error stays silent too.

```sh
printf '<script setup lang="ts" generic="Item extends { name: string; price: number; stock: number }">\ndebugger;\n</script>\n' > a.vue
rasp lint            # 2:1 warn `debugger` statement is not allowed
rasp fmt             # writes <script / setup / lang="ts" / generic="..." / >
rasp lint --strict   # ✓ no problems, Linted 1 file, exit 0
```

Cause: crates/rasp-oxc-linter/src/loader/partial_loader/vue.rs, `starts_with([' ', '>'])` after `<script`. .svelte and .astro read it.

### N2. `rasp lint --fix` moves the value of a class field into a comment and says "no problems"

Needs the rule `typescript/consistent-generic-constructors` (category style).

```sh
echo '{"rules":{"typescript/consistent-generic-constructors":"error"}}' > .oxlintrc.json
printf 'export class Shop {\n  prices // by name\n    : Map<string, number> = new Map();\n}\n' > a.ts
rasp lint --fix      # ✓ fixed 1 problem, ✓ no problems, exit 0
cat a.ts             #   prices // by name = new Map<string, number>();
```

With `export const prices // by name` the file no longer parses.

### N3. `rasp lint --fix` with `vitest/prefer-importing-vitest-globals` writes the new name into a comment

```sh
echo '{"plugins":["vitest"],"rules":{"vitest/prefer-importing-vitest-globals":"error"}}' > .oxlintrc.json
printf "import {\n  it // one test\n} from 'vitest';\ndescribe('shop', () => { it('sells', () => {}); });\n" > a.test.js
rasp lint --fix      # ✓ fixed 1 problem; file:   it // one test, describe } from 'vitest';
```

The file no longer parses. In an .astro file the same fix writes `---import { describe } from 'vitest';`, and `rasp lint` then no longer sees the whole block between the fences.

### N4. `rasp lint --fix` with `typescript/prefer-function-type` puts the type behind the comment of its member

```sh
echo '{"rules":{"typescript/prefer-function-type":"error"}}' > .oxlintrc.json
printf 'export type Price = {\n  (name: string): number; // in cents\n};\n' > a.ts
rasp lint --fix      # file: export type Price = // in cents (name: string) => number;
```

The file no longer parses. The same happens with `sort-keys` and `preserve-caught-error`, but only with --fix-suggestions: `{ c: 1, // three` / `b: 2 };` becomes `c: 1, // three };`.

### N5. `rasp config migrate --remove-sources` says "imported" for an exclude of Black that then matches nothing

`_pb2\.py$` is the usual way to leave out generated code.

```sh
printf "[tool.black]\nextend-exclude = '_pb2\\\\.py\$'\n" > pyproject.toml
echo "x  = 'generated'" > shop_pb2.py
rasp config migrate --remove-sources   # imported extend-exclude = ["_pb2.py"], removed [tool.black]
rasp fmt; cat shop_pb2.py              # x = "generated": the file that was left out is rewritten
```

`gen_` and `\.pyi$` do the same: a pattern without `/` or `^` in front matches a part of the name in Black, a whole name in ruff. Function `exclude_globs` in src/migrate/python.rs.

### N6. `rasp config migrate --remove-sources` deletes .eslintrc.json although its `overrides` with `!(...)`, `+(...)` or `?(...)` match nothing afterwards

```sh
echo '{"rules":{"no-eval":"error"},"overrides":[{"files":["**/!(shop).js"],"rules":{"no-var":"error"}}]}' > .eslintrc.json
echo 'var a = 1; export { a };' > c.js
rasp config migrate --remove-sources   # imported rules no-eval, 1 override; removed .eslintrc.json
rasp lint                              # ✓ no problems: no-var no longer reaches c.js
```

`**/?(*.)+(spec|test).js`, the usual glob for tests, is moved and lost in the same way.

### N7. `rasp config migrate --remove-sources` deletes the comment above the next section of setup.cfg, tox.ini or .flake8

```sh
printf '[flake8]\nmax-line-length = 100\n\n# Ask Mia before a change.\n[options]\npackages = find:\n' > setup.cfg
rasp config migrate --remove-sources; cat setup.cfg    # [options] / packages = find:  (the comment is gone)
```

pyproject.toml keeps such a comment.

### N8. `rasp hooks migrate --remove-sources` deletes files of .husky that it did not import

```sh
mkdir .husky; echo 'npm test' > .husky/pre-commit; echo 'How we release' > .husky/RELEASE.md
rasp hooks migrate --remove-sources    # removed .husky: RELEASE.md is gone, no word about it
```

A file that a hook names stays.

### N9. `rasp hooks migrate --remove-sources` deletes lefthook.yml although a group of jobs was not imported

```sh
printf 'pre-commit:\n  jobs:\n    - run: npm test\n    - group:\n        jobs:\n          - run: ./check-prices.sh\n' > lefthook.yml
rasp hooks migrate --remove-sources    # note: ... groups need porting by hand; removed lefthook.yml
```

The same for `extends`, `tags`, `only`, `files` and `fail_text`. It says so, but the text to port is gone. `rasp config migrate` keeps its source in this case.

### N10. An .astro file with a byte order mark: the block between the fences is not linted

```sh
printf '\357\273\277---\ndebugger;\n---\n<p>a</p>\n' > a.astro; rasp lint    # ✓ no problems
```

Also silent: a comment above the first fence (`<!-- x -->`), and text on the line of a fence (`--- <p/>`, `---import a from "a"`). In .vue and .svelte a `"<!--"` in a string or in the template hides every script behind it.

## 4. Looked for and not found

- `rasp lint --fix` with the default rules: 36,612 generated files with comments between the tokens, minified, and with CRLF: none broken, no comment lost. With all rules on: only N2 to N4 (and `{...props}a="a"` in JSX without a space, `react/jsx-props-no-spread-multi`: `<diva="a"`).
- `rasp fmt`: 30,780 of these files (27,607 parse) and about 3,800 files that parse in 20 other languages: no comment lost, no code moved into a comment; for the scripts the second run changes nothing.
- Ruff with all rules, 400 files with comments: only comments on a removed import go with it.
- Odd text (no-break space, byte mark, CRLF, NUL, cut off files, loose quotes and brackets) in about 19,000 files of 30 kinds: one crash, `sqruff crashed: Invalid indent construction: "\u{a0}\u{a0}"` for SQL with no-break spaces in place of blanks; it is named, exit 2.
- 20,000 levels of nesting in 40 kinds of files: no crash of rasp. `rasp lint` needs more than 20 s for `((((...` in shell scripts, 320 levels take under 1 s.

## 5. Ways out of the package that the task cache did not see

0.1.10 knew only the packages of the workspace. Every other folder or file that a manifest names was left out of the key of a cached task, so a change there gave `✓ 1 task finished (1 cached)` and the old output. The same folders were missing in `rasp workspaces --affected`, `rasp run --affected` and the like.

Each row is one project with a task that has `cache = true`, run twice, with one changed file in the folder between the two runs. The same inputs stand in tests/pipeline_far_folders.rs.

| what names the folder or file | 0.1.10 | this branch |
|---|---|---|
| cargo path alone | old result from the cache | right |
| cargo path root task outside | old result from the cache | right |
| cargo path of path | old result from the cache | right |
| cargo patch alone | old result from the cache | right |
| cargo patch workspace | old result from the cache | right |
| cargo workspace dep outside | old result from the cache | right |
| cargo excluded crate | old result from the cache | right |
| cargo other workspace | old result from the cache | right |
| cargo fuzz (..) | old result from the cache | right |
| cargo config paths | old result from the cache | right |
| cargo config patch | old result from the cache | right |
| cargo sub crate below root task | old result from the cache | right |
| npm file | old result from the cache | right |
| npm overrides alone | old result from the cache | right |
| npm overrides workspace | old result from the cache | right |
| yarn resolutions | old result from the cache | right |
| yarn portal | old result from the cache | right |
| pnpm link | old result from the cache | right |
| pnpm overrides package.json | old result from the cache | right |
| pnpm overrides yaml | old result from the cache | right |
| pnpm catalog | old result from the cache | right |
| pnpm patched | old result from the cache | right |
| npm folder with package inside | old result from the cache | right |
| workspace package with cwd | old result from the cache | right |
| workspace lockfile with cwd | old result from the cache | right |
| cargo workspace with cwd | old result from the cache | right |
| go replace alone | old result from the cache | right |
| go replace block | old result from the cache | right |
| go.work replace | old result from the cache | right |
| go.work with cwd | old result from the cache | right |
| uv source alone | old result from the cache | right |
| uv source workspace | old result from the cache | right |
| poetry path | old result from the cache | right |
| requirements -e | old result from the cache | right |
| requirements -r | old result from the cache | right |
| composer path | old result from the cache | right |
| composer path glob | old result from the cache | right |
| gradle includeBuild | old result from the cache | right |
| gradle kts includeBuild | old result from the cache | right |
| gradle projectDir | old result from the cache | right |
| gradle includeFlat | old result from the cache | right |
| gradle apply from | old result from the cache | right |
| maven parent | old result from the cache | right |
| maven module | old result from the cache | right |
| dotnet reference | old result from the cache | right |
| tsconfig extends | old result from the cache | right |
| tsconfig extends no ending | old result from the cache | right |
| tsconfig extends twice | old result from the cache | right |
| tsconfig references | old result from the cache | right |
| tsconfig references in workspace | old result from the cache | right |
| tsconfig include | old result from the cache | right |
| tsconfig paths | old result from the cache | right |
| pubspec path | old result from the cache | right |
| swift package path | old result from the cache | right |
| gemfile path | old result from the cache | right |
| mix path | old result from the cache | right |
| cmake subdirectory | old result from the cache | right |
| deno links | old result from the cache | right |
| deno imports | old result from the cache | right |
| pnpm member outside | old result from the cache | right |
| pnpm members outside by glob | old result from the cache | right |
| go.work use outside | right | right |
| uv member outside | old result from the cache | right |
| make include | old result from the cache | right |
| mix umbrella | old result from the cache | right |
| nx package without package.json | old result from the cache | right |
| link to folder | right | right |
| link to file | right | right |
| link behind a link | old result from the cache | right |
| link to folder below linked package | old result from the cache | right |

## 6. In 0.1.10 and left for 0.2.0, with the reason

| what | why it waits |
|---|---|
| `rasp hooks migrate --remove-sources` deletes files of .husky that no hook names (N8) | This one is serious. An existing test asks for exactly this (`hooks_migrate_keeps_what_the_hooks_call` in tests/hooks_migrate_meaning.rs), and this session may not change a test. The owner decides: keep every file that is not a hook and say so, and change that one expectation. |
| `paths` of a tsconfig that come through `extends` do not count for a task | In many repositories the shared tsconfig names every package. Counting all of them would run every task again after every change. It needs a look at what the code imports, which is more than a repair. Until then `inputs = ["**", "../libs/**"]` names the folder. `paths` in the tsconfig of the package itself do count now. |
| Folders that only code names: a config in JavaScript, a build script, `import "../../other/file"` | No manifest says it. It needs reading the code, a new feature. `inputs` names such folders. |
| The dependencies between Gradle subprojects for a task with only `cwd` | The build file is a program; what it names directly as a folder counts now. |
| A package folder behind a link in `workspaces` is not listed by `rasp workspaces` | Its files are still checked by `rasp check --affected`. Not one of the four kinds. |
| json-syntax says nothing about .jsonc and tsconfig.json that do not parse (R5) | The documentation says that these files are not checked. Checking them is a change of a rule. |
| `"<!--"` in the template of a .vue or .svelte file hides the scripts behind it | A mark of a comment that never closes, in the template. A right answer needs the real HTML parser. |
| An exclude of Black with `/migrations/generated/` becomes a glob that also matches below other folders | Leaves out more or fewer files only in rare trees, and an existing unit test in src/migrate/python.rs asks for the present form. |
| `react/jsx-props-no-spread-multi --fix` writes `<diva="a"` for an attribute without a space before it | Needs JSX without any space between two attributes, which no formatter writes. |
| Python 2 scripts that are named, `-c ruff.toml` for the JavaScript linter, CSS between `<!--` and `-->` | rasp says so loudly and changes nothing. |
| A comment in a code span of Markdown, `<!-- -->` inside CDATA, labels of .github/actionlint.yaml outside a repository | One false report each; nothing is lost, nothing is called clean. |
| A.JS and B.PY are not linted | Same as the linters that rasp carries; `Linted n files` does not count them. A change of what is searched. |
| The form of a Google OAuth token in the rule secrets | A new pattern is a new check. |
| `config migrate` writes Windows line ends as plain ones | Only line ends; the file means the same. |
| The documentation of the task cache speaks only of the packages of the workspace | No change of text in this release. |

The branch of 0.2.0 needs these repairs too: the review repaired the end tag and the escape for pages in .html, but vue.rs, svelte.rs and astro.rs, the `ignore` of knip.json without `workspaces`, the folders of `overrides` in pnpm-workspace.yaml, and N1 to N10 are unchanged there.

### Found open after the last commit, tried with 0.1.10 and with this branch

Both programs give the same wrong answer, so none of this is worse than before, and none of it is repaired here. Notes in files on the work branch pointed at them; each input was run.

| input | what both do |
|---|---|
| setup.cfg with `[flake8]` and below it `[mypy]  # strict`, `config migrate --remove-sources` | the section of mypy is deleted too, without a word. **Serious** |
| `extend-exclude = 'generated'` of Black with schema_generated.py, or `'/migrations/generated/'` with app/migrations/generated/a.py, `config migrate --remove-sources`, then `rasp fmt` | the file that Black left out is rewritten. **Serious** |
| lefthook.yml with `run: black --line-length 100 {staged_files}`, `hooks migrate --remove-sources` | a note says that the option was dropped, and lefthook.yml is removed. **Serious** |
| Astro: `---<p>a</p>`, `--- <p>a</p>` or `debugger; ---` as the closing fence | the block is not linted, "no problems". **Serious** |
| Vue: `<div title="<!--">` in the template, or `<script lang="coffee">` above `<script setup>` | the script below is not linted, "no problems". **Serious** |
| Svelte: two scripts in `<svelte:head>` above the script of the component | the third script is not linted, "no problems". **Serious** |

## 7. Proof

| check | result |
|---|---|
| `cargo fmt --all --check` | clean |
| `cargo clippy --workspace --all-targets --locked --exclude 'rasp-oxc-*' --exclude rasp-oxlint -- -D warnings` and `cargo clippy --locked -p 'rasp-oxc-*' -p rasp-oxlint -- -D warnings`, the two commands of ci.yml | clean |
| `python3 scripts/clippy-elsewhere.py x86_64-pc-windows-msvc`, clippy for Windows with every target | clean, run before the last change in far.rs and graph.rs, which has nothing that depends on the system |
| the new tests with the released 0.1.10 in place of the build | 32 of the 33 new tests in tests/ are red: 10 in pipeline_far_folders, 3 in lint_component_scripts, 13 in lint_fix_comments, 4 in config_migrate, 1 in hooks_migrate_meaning, 1 in deadcode_config_scope. The one that is green there checks that a script inside a comment stays out. |
| the new tests with this branch | all green |
| 70 projects of section 5, run by a script on its own | 0.1.10: 67 wrong; this branch: 0 wrong |
| `cargo test` | 923 test programs, 12,275 tests passed, none failed, 31 marked as ignored in the code. The programs were built by `cargo test --workspace --no-run` and run several at a time, because one after another they did not fit into the session. 558 of them, with all unit tests of rasp and everything about tasks, workspaces, the cache and watch, ran with the last commit; 365 about other parts ran one build earlier, before the manifests were remembered in far.rs and graph.rs. knip 6.56.2, vulture, prettier, oxlint and ruff were installed with scripts/install-parity-tools.sh |
| the tests that take a permission away, as a user that is not root | 49 test programs, among them honest_files (30 of 30), pipeline_inputs (43 of 43) and pipeline_far_folders (10 of 10). All green but one test: `rustup_installs_no_toolchain_unless_asked` in rust_unchecked calls the cargo that the build used, and that stands in a folder which only root may read on this machine. As root it is green. honest_files, pipeline_inputs, pipeline_far_folders, lint_locked_folder ran with the last build, the others with the build before it |
| `scripts/bench.py count --limit 3` | plan +1.8%, run warm +2.1%, run cold +2.6%; every other command between -4.3% and +1.6%; the binary is 0.2% larger |

`cargo test --workspace` and `cargo clippy --workspace --all-targets` cannot build the tests inside five of the vendored crates (rasp-oxlint, rasp-oxc-config, rasp-oxc-language-server and two formatters), with features of tokio missing and two findings in their test code. This branch does not touch those files; ci.yml leaves the crates out in the same way.

The count compares 26a947d66 with the last code commit of this branch. Both were built with the settings of the job "No command gets slower", except that rasp-cli had 16 codegen units and not 1: with one unit the build needed more memory than this machine has beside the tests. The bench script has no "run cold", so it was added for this measurement only, with the same project and an empty cache. The first version of the first repair needed 5.3% (plan), 5.8% (run warm) and 5.6% (run cold) more; every manifest was read once per task. It is read once now.

```
command                     base            head   change
start                    2412731         2414694    +0.1%
check cold              46449707        44965212    -3.2%
check warm              21956984        21002503    -4.3%
fmt cold               375102815       374051083    -0.3%
fmt warm                34495109        33581931    -2.6%
fmt rust                35440598        35432719    -0.0%
lint cold              185280667       184957787    -0.2%
lint warm               60593691        60356779    -0.4%
spell cold             197390926       193938856    -1.7%
spell warm              81406075        80096645    -1.6%
grep                    12182200        12179899    -0.0%
files                   14913346        14917056    +0.0%
loc                     23536239        23909328    +1.6%
lint                   151504777       151368704    -0.1%
lint one                 4577978         4572391    -0.1%
long line              170603612       168502118    -1.2%
python lint cold       564713150       563476629    -0.2%
python lint warm        19943011        19881476    -0.3%
python fmt cold        703473559       701050948    -0.3%
python fmt warm         18247397        18260567    +0.1%
deadcode js            106710151       106405338    -0.3%
deadcode python         25678536        25649208    -0.1%
audit web               18407512        18415536    +0.0%
i18n check              94143488        94021259    -0.1%
schema check            27615021        27662719    +0.2%
run warm                38006266        38790736    +2.1%
plan                    40888819        41641918    +1.8%
ci import               64748798        64884532    +0.2%
doctor                  53567294        53576364    +0.0%
watch                  288689664       287217029    -0.5%
binary bytes           141125552       141435824    +0.2%
```

The result of `run cold` in the same way: 79262132 before, 81292169 after, +2.6%.

## 8. For the release notes

**Cached tasks see every folder that a project uses.** A cached task ran from the cache although code outside its own folder had changed, when that folder was named by something other than the workspace: a path or a patch in Cargo.toml, `overrides`, `resolutions`, `file:`, `link:` or a catalog of npm, Yarn or pnpm, `replace` in go.mod, a path for uv, Poetry, pip or Composer, `includeBuild` in Gradle, a parent in Maven, a project reference of .NET or TypeScript, and others. Such folders count now, also the ones they name themselves, and `--affected` finds the packages that use them. A task with `cwd` inside a package counts the packages it depends on. The first run after the update runs such tasks once more.

**More scripts of Vue, Svelte and Astro files are linted.** A `<script` tag with its attributes on lines of their own, the form that `rasp fmt` itself writes for long tags, was not read in Vue files, and the run said "no problems". The same happened in all three kinds of files with `</script >` and after a script with `"<!--"` in a string, and in Astro files that start with a byte mark or a comment. You may see problems that were hidden before. `--fix-suggestions` no longer removes the backslash in `<\/script>`, which ended the script.

**`ignore` in knip.json counts in every package.** In a repository with workspaces, `rasp deadcode` reported files that knip.json ignores, and `rasp deadcode --fix` with `--allow-remove-files` deleted them.

**Fixes of the linter keep out of comments.** With a `//` comment in the middle of the code, fixes of twelve rules, on only when the config names them or with `--fix-suggestions`, could move code into the comment or leave a file that no longer parses. They now put the code on its own line or leave the place to you.

**An old config stays in more cases when a part of it is not taken over.** With `--remove-sources`, `rasp config migrate` and `rasp hooks migrate` deleted the old file even when a part of it could not be taken over. A lefthook.yml with groups, tags or `extends` and an .eslintrc.json with globs that oxlint cannot read stay now, and rasp says how many settings are left. An exclude of Black such as `_pb2\.py$` leaves the same files out after the move, globs of ESLint such as `?(*.)test.js` are written in a form that oxlint reads or are named as not imported, and a comment above the next section of setup.cfg or tox.ini stays. (Not repaired yet: `rasp hooks migrate --remove-sources` still removes files in .husky that are not hooks.)

READY 7afe20b1b892f5a7cce1cbce7b1ed1317be3c1d0
