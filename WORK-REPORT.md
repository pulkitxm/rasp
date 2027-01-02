# Review of one-settings-file-and-more-rules (RV0)

Read: every changed line of 07a0b04b023d1de38c88fd4b19dd30ca0b47a02a against 1d51d125d56933f82840f873e0be61f262527a4b, in nine parts, each part by a reader of its own. This branch stands on 07a0b04b. Two later commits of the reviewed branch (b1516da8 and 5a9b02bf, a fix of test tables) were not reviewed.

## Verdict

**07a0b04b cannot go out, because `rasp lint --fix` and `rasp check --fix` delete text or move code into comments, tasks are shown as cached after an input changed, and `rasp config migrate --remove-sources` deletes a config that it did not move whole. With the commits of this branch it can go out.**

## What was run

- `cargo fmt --all --check`: clean. `cargo clippy --all-targets -- -D warnings`, also for the crates that were taken over: clean. `scripts/clippy-elsewhere.py` for x86_64-pc-windows-msvc and aarch64-apple-darwin, the step of CI that lints the code for both: clean. The build without the optional languages, `--no-default-features --bin rasp` with its 1,380 unit tests: all pass.
- The whole test suite on the last state, 940 test programs, run side by side: 12,529 tests passed, 34 ignored, 98 failed, all 98 for reasons of this machine, see below. An earlier run found two faults of this branch, both repaired since: a skill page that had grown too long, and a new test that compared the time a run took.
- Failures of this machine: knip, vulture and oxlint are not installed (28 tests in 12 files tests/deadcode_*.rs, 61 in oxlint_parity.rs), Prettier is 3.10.2 in place of 3.10.3 (one test of fmt_js_unformatted.rs; 07a0b04b and 0.1.10 give the same text), ripgrep is 14.1.0 and ruff 0.16.9, older than the ones rasp contains (4 tests of grep_parity.rs, 3 of ruff_parity.rs). One test of rasp-ruby reads a file next to its crate and was started from another folder; it passes with `cargo test -p rasp-ruby`.
- The new tests against the program of 07a0b04b: 73 tests of the touched files fail there, and all pass with the repairs.
- Without root, as a user made for it: the 155 test programs that take a permission away or belong to crates with such tests, tests/honest_files.rs among them. All tests about permissions pass. Left over are 4 tests of grep_parity.rs (ripgrep again) and one each of missing_tools.rs and rust_unchecked.rs, which start the cargo in the closed home of root.
- Python: 299 tests in eval/ and the four scripts/test_*.py pass.
- `scripts/bench.py count`, set up as in the job "No command gets slower", 07a0b04b against this branch: 31 commands between -1.4% and +2.5%. The most are `long line` (+2.5%) and `fmt rust` (+1.3%), all others stay below 1%. The program is 0.1% larger.
- Growth tests with the release build: `hard_inputs -- --ignored --skip every_case` passes. With 07a0b04b the two new tests fail: from 75 to 225 uv packages it took 8.9 times as many more instructions as from 25 to 75, now 3.8 times; 1,800 findings of `biome/use-literal-keys` took 20.5 billion instructions, now 3.2, and those of `css-useless-escape-in-string` 32.9, now 2.7.

## What was wrong and is repaired

One commit for each finding. The title is the title of the commit, then what happened with a program built from 07a0b04b, then the test. Times are from debug builds: only their growth counts.

### Critical (1)

- **Move no code and no name into a comment when sorting imports.** `import b from "b"; // b` above `import a from "a"; start(a, b);` with `--fix`: `import b from "b"; // bstart(a, b);`, "fixed 1 problem". Test: `sorting_never_moves_code_or_names_into_a_comment`.

### High (20)

- **Leave the unsafe fixes of Biome to a person in rasp check.** `rasp check --fix` on `<marquee>Important news</marquee>`: the file is empty afterwards, "fixed". The same for `a { color: red !important; }`, while `rasp explain` says "autofix: no". Test: `fix_changes_nothing_that_a_rule_of_biome_only_suggests`.
- **Check the licences of packages again although package.json is unchanged.** change the license in `node_modules/x/package.json` and run again: the old answer comes out of the cache. Test: `another_license_of_an_installed_package_is_seen_in_the_next_run`.
- **Read no style sheet out of an XML file.** `<style name="App"><item>https://example.com/e</item></style>` in `styles.xml`: `//example.com/e...` is listed as a comment. Test: `a_style_in_xml_is_no_style_sheet`.
- **Count patched crates and crates of another workspace.** `[patch.crates-io] serde = { path = "vendor/serde" }`, change vendor/serde, run the task again: "cached". Test: `a_crate_of_another_workspace_and_a_patched_crate_count`.
- **Count the folders that replace a package.** `"overrides": {"left": "file:./vendor/left"}`, change vendor/left, run the task again: "cached". Test: `a_folder_that_replaces_a_package_counts`.
- **Count the packages inside a folder that is named by path.** `"b": "file:../vendor"` with the package vendor/x inside, change vendor/x: "cached", while `--affected` names the package. Test: `a_named_folder_counts_with_the_packages_inside_of_it`.
- **Read every script of a page to its end.** `<script src=a.js></script >` or `<script>a = "<!--"</script>` in front of `<script>debugger;</script>`: no finding. 16,000, 32,000, 64,000 small scripts: 0.44, 1.38, 4.94 s. Test: `a_comment_or_an_end_in_another_form_hides_no_script`, `every_type_that_browsers_run_is_a_script`.
- **Write rel behind the comment of the last attribute.** `target="_blank" // opens a tab` in JSX with `--fix-suggestions`: 15.7 MB after two runs. Test: `a_rel_is_written_behind_the_comment_of_the_last_attribute`.
- **Offer no fix that leaves code that cannot be read.** `for (; more() // there is more` in front of `;) {` with `--fix`: the fix is `while (more() // there is more) {`, and the debug build leaves the file out with exit 2. The suggestions of seven more rules did the same. Test: `a_fix_that_would_no_longer_parse_is_not_offered`.
- **Look for asterisks in comments byte by byte.** a no-break space in front of `**` in a doc comment: panic, no finding of any rule for the file. Test: `only_the_additional_asterisks_of_a_comment_are_removed`.
- **Write a redirect as Response.redirect.** `new Response(null, { status: 302, headers: { location: url } })`: `Response.json(url, 302)`. Test: `a_fix_that_can_change_what_code_does_is_only_a_suggestion`.
- **Count a break that leaves a switch early.** `case 1: if (z) break; return 1;` in an `if` with an `else`: the else is called useless. Test: `an_else_after_a_switch_that_is_left_early_is_not_useless`.
- **Count a line end of Windows once in Swift.** `let _b = 1` on line 5 of a file with CRLF: reported on line 9. Test: `a_line_end_of_windows_counts_once`.
- **Follow enabled = false and max_size for every formatter.** `[[fmt.overrides]] options = { enabled = false }` for old/**: old/a.swift and old/a.sh are rewritten. Test: `a_file_left_out_by_a_table_is_named_with_the_table`.
- **Move the includes of Biome with what they leave out.** `"includes": ["**", "src/special.js"]` with --remove-sources: formatting is off for every other file, biome.json is gone, "finds the same". Test: `the_includes_of_biome_reach_the_same_files_after_the_move`, `a_lint_rule_reaches_every_file_that_the_includes_of_biome_name`.
- **Keep biome.json when its linter is off and something else is left.** `linter.enabled = false` with assist actions: biome.json is gone, the actions are in no file. Test: `a_linter_that_is_off_does_not_delete_the_rest_of_the_biome_config`.
- **Keep biome.json when an override of it cannot be moved.** an override that changes only options: not named, biome.json is gone. Test: `an_override_of_biome_that_changes_options_or_turns_a_rule_on_again_moves_too`.
- **Keep a config whose extends cannot be found.** `"extends": ["./gone.json"]`: dropped without a word, biome.json is gone. A broken biome.json: "Found no config", exit 0. Test: `a_biome_json_that_cannot_be_read_in_full_is_kept`.
- **Read parameter decorators and a return at the top of a script.** `constructor(@Inject() private till: Till)`: no copied rule looks at the file, exit 0. Test: `a_class_with_decorated_parameters_and_a_script_that_returns_are_read_too`.
- **Refuse nested rules that stand for too many selectors.** `a,b{` nested 30 deep, 160 bytes: "memory allocation failed", no findings for any file. Test: `nested_lists_of_selectors_do_not_end_the_run`.

### Medium (40)

- **Read the sources and the lock file of a uv workspace once.** `rasp workspaces` with 250, 500 and 1,000 uv packages: 0.12, 0.51, 2.0 s; 0.1.10 stays at 0.02 s. Test: `the_packages_of_uv_are_read_in_proportion_to_their_number`.
- **Read every script of a page that a browser runs.** `<script type="">debugger;</script>` with `no-debugger = "error"` and `html = true`: no finding, exit 0. Test: `every_type_that_a_browser_runs_is_read`.
- **Check a style attribute with any white space before its equals sign.** `<p style  ="colr: red">` with `css-unknown-property`: no finding. Test: `white_space_before_the_equals_sign_does_not_hide_a_style`.
- **Read the licences of a project from any folder.** `rasp check ../shop`: no finding; `cd ../shop && rasp check`: the finding. Test: `the_licenses_of_a_project_are_read_from_any_folder`.
- **Leave scripts for Python 2 and TypeScript to their own language.** `#!/usr/bin/env python2` with `print "a"`: `rasp fmt` and `rasp lint` exit 2. Test: a unit test in crates/rasp-write/src/script.rs.
- **Read tags, ticks and byte marks of pages as they are written.** `<script type="module" src="json.js">` with `// a` inside: the comment is not listed. Test: `a_page_is_read_as_its_tags_and_ticks_say`.
- **Follow globs with a wildcard into a project below.** `[deadcode] ignore = ["packages/*/made/**"]` and `rasp deadcode packages/web`: packages/web/made/spare.ts is reported. Test: `a_glob_with_a_wildcard_reaches_a_project_further_down`.
- **Start the Python globs of a named file in its folder.** `rasp lint --config ../team.toml` in src/, with per-file-ignores for `src/*.py`: F401 is reported. Test: `the_globs_for_python_in_a_named_rasp_file_start_in_its_folder`.
- **Use [lint.actions] in a folder without a repository.** `[lint.actions] runner_labels = ["big-linux"]` without .git: `big-linux` is unknown. Test: `the_table_counts_in_a_folder_without_a_repository`.
- **Let a package deny its warnings from every folder.** `deny_warnings = true` in web/rasp.toml: exit 1 from web/, exit 0 from the root. Test: `a_package_that_denies_warnings_does_so_from_every_folder`.
- **Add up the lists of a file type in nested files.** `[spell.types.md] words` in the root and in web/: the words of the root are misspelled in web/. Test: `a_nested_config_adds_to_the_lists_of_a_file_type`.
- **Give -c ruff.toml to the linter that reads it.** `rasp lint -c ruff.toml`: the JavaScript linter stops with an error about the file. Test: `a_config_of_oxlint_wins_beside_a_named_rasp_file`.
- **Read knip.json beside a named file without [deadcode].** `rasp deadcode --config team.toml` without a `[deadcode]` table beside a knip.json that ignores left.js: left.js is reported. Older than this branch. Test: `deadcode_reads_a_rasp_file_under_another_name`.
- **Keep the escape that holds a script open.** `document.write("<script src='a.js'><\/script>")` in a page: no-useless-escape, and the suggestion ends the script. Test: `the_escape_that_keeps_a_script_open_is_not_useless`.
- **Leave comments in JSON to json-syntax.** `{ // Tea` in appsettings.json: json-syntax accepts it, json-empty-object-keys says "invalid JSON". Test: `comments_in_json_are_left_to_the_rule_for_the_syntax`.
- **Name JSON that is not searched for repeated keys.** `{"b": "\ud800", "a": 1, "a": 2}`: no finding and no notice. Test: `json_that_cannot_be_searched_for_repeated_keys_is_named`.
- **Warn that a page is not checked instead of calling it wrong.** `<ul><li>green<li>black</ul>` is valid HTML: error "invalid HTML", exit 1. A page that is really broken now gets the same warning. Test: `a_page_that_cannot_be_read_is_named_and_makes_no_error`.
- **Let ignore_non_dom leave out elements that HTML does not have.** `ignore_non_dom = true` and `<tea-shelf role="shelf">`: still an error. Test: `elements_that_html_does_not_have_can_be_left_out`.
- **Leave out styles with character references.** `style="font-family: &quot;Tea Sans&quot;"`: error "invalid CSS". Test: `a_style_with_character_references_makes_no_error`.
- **Find the title of an svg that is written on one line.** `<svg><title>Shop</title></svg>`: reported. Test: `a_title_counts_on_the_line_of_its_svg_and_behind_a_comment`.
- **Suggest no code that does something else.** `if (delete shop.sign && open)`: the suggestion gives `if (shop.sign = undefined && open)`, which is never true. Test: `no_suggestion_swaps_code_for_code_that_does_something_else`.
- **Start no line with an array that continues the line above.** `const a = b` above `Array(1, 2).forEach(a)`: `const a = b` above `[1, 2].forEach(a)`, which is `b[1, 2].forEach(a)`. Test: `an_array_literal_never_continues_the_line_above`.
- **Believe a package that says it is CommonJS.** `{ "type": "commonjs" }` and `"use strict";` in a .js file: "redundant". Test: `a_js_file_of_a_commonjs_package_is_not_in_strict_mode`.
- **Share the names of classic scripts of a page, not of modules.** `<script type="module">const a = 1</script><script>a</script>`: a counts as known. The test the_scripts_of_a_page_know_the_names_of_each_other demanded this; its list changes: one no-undef less, two no-unused-vars more. Test: `the_scripts_of_a_page_know_the_names_of_each_other`.
- **Follow max_size for piped text.** `max_size = 10` and `rasp fmt --check --stdin-filepath a.js`: "is not formatted", exit 1. Test: `piped_text_over_the_size_limit_stays_as_it_is`.
- **Look up what the formatter wrote in one step.** 40,000 commas: 3.9 s; 0.1.10 grows in a straight line. Test: `many_commas_that_the_formatter_writes_take_little_time`.
- **Report a brace on its own line when it has room above.** `func paint()` above `{`: no finding. Test: `code_that_the_formatter_would_change_is_still_found`.
- **Name options of ESLint that hold null.** `"rule": ["error", { "a": null }]`: not named, .eslintrc.json is gone. 0.1.10 kept it. Test: `an_option_that_toml_cannot_hold_keeps_the_eslintrc`.
- **Leave out options that the linter refuses.** an option that the linter refuses: `rasp lint` exits 2 after the move. Test: `options_of_biome_that_rasp_lint_refuses_leave_no_broken_config`.
- **Let a second run finish what the first one began.** migrate, then migrate --remove-sources as rasp advises: "already has a table with other settings", for ever. Test: `a_second_run_deletes_the_biome_config_that_the_first_one_moved`.
- **Name the configs in folders further down.** web/.prettierrc: not named. Test: `every_kind_of_config_below_the_top_folder_is_named`.
- **Put a link back as a link when a move is taken back.** .prettierrc as a link, a move that is taken back: a plain file. Test: `a_link_to_a_config_is_still_a_link_when_the_move_is_taken_back`.
- **Keep an else whose code cannot stand alone.** `else { const x = 2; }` above `const x = 3;`: x is declared twice. Test: `an_else_stays_when_its_code_cannot_stand_alone`.
- **Write Number only where it is read.** `return-Infinity`: `returnNumber.NEGATIVE_INFINITY`. Test: `a_number_is_not_renamed_where_the_new_name_would_not_be_read`.
- **Give a file that cannot be read the level of the strictest rule.** css-baseline = "warn", css-unknown-unit = "error" and a broken style sheet: a warning, exit 0. Test: `css_that_cannot_be_read_has_the_level_of_the_strictest_rule`.
- **Keep the space behind a code point in a CSS string.** `"\201C\ x"`: `"\201C x"`, the space is gone. 40 useless escapes: exit 2. Test: `a_space_behind_a_code_point_keeps_its_backslash`, `a_string_with_many_useless_escapes_is_fixed_at_once`.
- **Read INDEX.HTML as a page.** INDEX.HTML: "0 errors, 1 file", while the same text in b.html has 2. Test: `an_ending_in_capitals_is_the_same_ending`.
- **Read only CSS in a style element.** `<style type="text/less">@a: 1;</style>`: "invalid CSS". Test: `a_style_element_of_another_type_is_no_css`.
- **Say where the rules taken over from Biome do not look.** `for (;x;) x--;` in a .vue file with biome/use-while: "no problems". Text only.
- **Find the change of a fix without printing the whole file.** release build, 500, 1,000 and 2,000 findings of `biome/no-useless-else`: 0.59, 1.84, 7.29 s; 1,000, 2,000 and 4,000 of `css-useless-escape-in-string`: 0.81, 2.89, 11.73 s. Test: `a_change_is_the_same_as_between_the_whole_texts`.

### Low (30)

- **Read long brackets of Lua and a # literal of Nim as text.** `local a = [====[ -- b ]====]` in Lua and `let b = '#'` in Nim: a comment is listed. Test: `a_mark_in_a_literal_starts_no_comment`.
- **Show no comment inside character data.** `<text><![CDATA[ <!-- b --> ]]></text>` in an SVG: a comment is listed. Test: `character_data_holds_no_comment`.
- **Name a file type glob that can never match.** `[spell.types.notes] files = ["docs/*.md"]`: accepted, matches nothing. Test: `a_mistake_in_the_table_is_named`.
- **Name a mistake in a named rasp file as one of rasp.** `[lint.javascript] rule = {}` in team.toml: the error comes from the Python linter. Test: `a_mistake_in_a_named_rasp_file_is_told_by_rasp`.
- **Take a config path that is not UTF-8 after the equals sign.** `--config=d\xff/team.toml`: the option goes on to the linters. Test: `a_path_after_the_equals_sign_need_not_be_utf_8`.
- **Say what extends does not bring into [lint.javascript].** `extends = ["../rasp.toml"]`: `exclude` of the table above does not count, a run option stops the run. Text only.
- **Correct three sentences about rules for HTML and JSON.** `<a href="/x" aria-label="Prices"></a>` is reported, though the page told people to add an aria-label. Text only.
- **Import process only for the bare name.** `run(globalThis.process.argv)`: the import is added again in each of ten passes, and the finding stays. Test: `an_import_of_process_is_not_offered_for_a_member_of_global_this`.
- **Match globs for dependencies below the repository only.** a repository in /home/a/tests/: no finding in any file with `devDependencies = ["**/tests/**"]`. Test: `a_glob_of_the_dependencies_ignores_the_folders_above_the_repository`.
- **Look again when turbo.json changes.** `rasp watch`, then a change of turbo.json: the old findings stay. Test: `a_turbo_json_reaches_the_scripts_below_it`.
- **Cut a fix out of a file at whole characters.** `test("É and é")`: the two letters share a byte, the edit is now cut at whole letters. Test: `a_fix_that_can_change_what_code_does_is_only_a_suggestion`.
- **Replace all octal escapes of a text in one run.** 12 octal escapes in one text: a second `--fix` was needed. Test: `a_fix_that_keeps_what_code_does_is_written_by_fix_alone`.
- **Know the form of a Google OAuth token.** `ya29.` and 30 letters: not found. Test: `a_secret_is_found_by_its_form_and_by_its_entropy`.
- **Look at every member of a union for its type.** `p: { v: string } \| { v: string[] }`: silent in one order, reported in the other. Older than this branch. Test: `a_spread_that_takes_a_text_apart_is_not_useless`.
- **Cross no import that has braces and no names.** `import {} from "./polyfill"` between two imports: sorted across. Test: `a_js_file_with_jsx_is_sorted_too`, `an_import_for_its_side_effect_is_never_crossed`.
- **Keep the Prettier config beside the style of Biome.** `style = "biome"`, `[fmt.markdown] enabled = true` and a .prettierrc with `proseWrap`: the lines stay long. Test: `turning_on_a_language_that_biome_leaves_alone_keeps_the_prettier_config`.
- **Say what whole_components does when it stands alone.** `whole_components = true` alone stops .vue files from being formatted, the page said nothing. Text only.
- **Say which rules the strict preset leaves off.** 77 of 94 rules stay off in the preset strict; the pages said "every rule". Test: `no_page_says_that_strict_turns_every_rule_on`.
- **Count the rules that take options.** "Four rules take options": 21 do. Test: `the_pages_count_the_rules_with_options`.
- **Name every tool whose config rasp can take over.** `rasp config --help` names 8 of the 12 tools. Test: `the_help_of_config_names_every_tool_it_imports`.
- **Name the rules of Biome in the list of third party code.** THIRD-PARTY.md had no row for crates/rasp-biome-rules (the license files themselves were there). Test: `the_list_of_third_party_code_names_the_rules_of_biome`.
- **Show the line that css-empty-source really names.** the page shows line 2, rasp prints line 1. Test: `the_page_of_the_rule_for_empty_files_shows_what_rasp_prints`.
- **Read escaped quotes in the parity script.** `a { content: "x\"}y"; }` was cut in two. Test: none, a script of the workflow for parity.
- **Name the tables of rasp.toml on the pages about languages.** the pages named actionlint.yaml and .oxlintrc.json only. Test: `the_pages_name_the_tables_of_actionlint_and_oxlint`.
- **Let the test of the speed check tell a median of nine from one of three.** MEDIAN_OF 3 in place of 9 in scripts/bench.py: eval/test_bench.py passed. Test: `test_a_count_far_from_the_others_does_not_decide_about_fmt_rust` in eval/test_bench.py, with a count that a median of 3 gets wrong.
- **Test two options of rules that no test used.** two options that no test used. Test: `a_named_media_condition_may_be_newer_than_the_baseline`, `a_license_that_is_not_free_is_refused_when_asked`.
- **Keep the line ends of Windows in rasp.toml.** rasp.toml with CRLF: mixed line ends. Test: `windows_line_ends_stay_in_the_files_that_are_changed`.
- **Keep the same selector in two layers apart.** `@layer base { a {} } @layer theme { a {} }`: "Duplicate selector". Test: `the_same_selector_in_another_layer_is_no_duplicate`.
- **Check two options of CSS rules with the settings.** `max_classes = 70000`: an error in each .css file, and no CSS rule runs. Test: `a_wrong_value_of_an_option_is_told_once_and_not_for_every_file`.
- **Read CSS between <!-- and -->.** `<!-- a { width: 1px; } -->` in a style sheet: "invalid CSS". Test: `the_marks_of_an_html_comment_around_css_are_no_error`.

## Planted faults

27 faults were planted in the changed code, three in each of nine parts, and built into the program in two rounds, a few into unit tests. Of these, 22 passed the integration tests of the files touched here as they were and the unit tests meant for them; the other test files were not run against every fault. Each of the 27 is noticed now.

Noticed by tests that were there: a move that deletes the old file although a setting has no place; a new rasp.toml that stays after a move is taken back; a memory of CSS tokens that overlooks a block comment; a memory of parsed scripts that overlooks the kind of the file.

Noticed only by the tests of this branch:

- the median of 3 runs in place of 9 for `fmt rust`
- a label of `[lint.actions]` left out of the cache key where shellcheck is off
- `--config team.toml` without a table still follows rasp.toml
- `ignore_files` no longer reaches a project further down
- only the folders that a package names itself count, not those of its dependencies
- the first line of a script is read to 24 bytes only
- the uv sources of the root win over those of the package
- a swift-format rule is on as soon as any other is named
- the first of two overrides decides for Python
- `private` and `fileprivate` swapped
- .htm pages get no html- rules
- the scripts behind a script of data are not read (a unit test of the page loader was there and none that runs rasp)
- findings in a page with a byte mark are three bytes off
- `require_fsf_libre` ignored, and `allow_media_conditions` reads the wrong list
- equal selectors count as descending, and a closed inner block leaves its properties behind
- the fixes of `no-useless-else` and `use-literal-keys` count as safe
- an import with attributes is merged into one without
- `string & { brand: 1 }` is no text
- the outermost package.json counts in place of the nearest
- what an override of Biome leaves out is lost for the CSS rules

## Choices that the owner may want to look at

- A page that cannot be read as HTML is now a warning, "this page is not checked", and no error. Valid HTML without end tags was called invalid. A page that is really broken gets the warning as well.
- `deny_warnings` in the rasp.toml of a package now counts from every folder. The other way was to say in the docs that it does not.
- Names between the scripts of a page: the list in the test `the_scripts_of_a_page_know_the_names_of_each_other` was changed, because it demanded that a module shares its names and a classic script does not. Browsers do it the other way round.
- `opening_brace` of Swift stays silent when the line above has 78 characters or more, because the formatter writes the brace below such a line. A project with a shorter line length gets the finding in that rare case.
- `css-duplicate-selectors` now keeps layers apart. Whether Biome 2.6.4 does was not compared.
- A crate behind `[patch]`, or a folder in `overrides`, counts for each package with a dependency from outside. That can run a task once too often, never too rarely.

## Still open, proven and not repaired

- A rest of the square growth of fixes stays: 1,000, 2,000 and 4,000 findings of `biome/use-while` take 0.11, 0.33 and 1.59 s in the release build, because the tree library copies the list of statements for each fix.
- A comment that silences the first css- rule on the line of a syntax error hides that the file was not checked: exit 0. It needs a name of its own, such as `css-syntax`.
- `overrides` in pnpm-workspace.yaml are not followed by the task cache, and neither is a package folder that is named through a symlink by `--affected`.
- The rules taken over from Biome leave a file out without a word when Biome's parser refuses it and the linter does not, such as `with` in a .js file.
- Ctrl-C during the proof of `rasp config migrate --remove-sources` leaves the old config deleted and nothing proven.
- `css-shorthand-property-overrides` prints one line for each earlier declaration, also equal ones: 1,000 pairs in one block give 500,500 lines.
- `css-duplicate-at-import-rules` calls two imports of one file into two layers a duplicate.
- `function_name_whitespace` and `closure_parameter_position` of Swift stay silent for code that the formatter would change, against PARITY.md.
- `[fmt.swift] tab_width` has no upper limit: 1000000 makes 45 MB out of 300 bytes.
- `biome/no-this-in-static`: the suggestion uses the name of the class where something else has that name. `biome/no-octal-escape` and its neighbour call `0n` and `0e1` octal.
- `json-syntax` says nothing about a .jsonc or tsconfig.json that does not parse.
- A file with `[lint]` and only an unknown key goes to the Python linter with `--config`, because it cannot be told from a ruff.toml.

## Read and found right

- The task cache (src/pipeline/kept.rs, scene.rs, mod.rs): 13 random runs with 12 changes in each of 4 rounds, among them renames, swaps, times in the past and to come, links and permissions: 278 cached answers, none wrong. 25 rounds of two runs at once, every third interrupted and every fifth killed: no wrong answer after them.
- No stale result after a change in `[lint.*]`, `[spell]`, `[fmt.*]`, turbo.json, rule options or levels.
- The memory of tokens in the CSS parser: about 12,000 generated files give the same bytes and the same errors as 0.1.10.
- Comments: about 90 small files over all listed languages. Scripts without an extension: `env -S`, CRLF, byte mark, NUL, FIFO, links, no read permission as a user that is not root.
- Piped text of an excluded file comes back byte for byte. 13 odd values of `[fmt.swift]` are stable on the second run.
- `config migrate --dry-run` changes no file. Comments, byte mark and other tables of rasp.toml are kept.
- 31 values against the program and the schema: the schema refuses nothing that the program takes.
- Every css-, html- and json- example of the docs was run, and the TOML examples of the guides are accepted.
- No test was skipped, loosened or lost against 1d51d125. The limit of 3% is unchanged. `fmt rust` moved from the lowest count to the median of nine, and the text gives the reason.
- No em-dash, no comment in code written for the branch, no secret and no private name in the added lines. The license of Biome and the one of web-features are there. Nothing looked as if it came from ShellCheck or yamllint; their sources were not opened, so this is no proof.

## Limits of this review

- Nothing was compared with a released Biome, oxlint, Prettier, knip or typos: installing them was refused in this environment. In the attempt, `npx biome` fetched and ran an unrelated npm package, biome 0.3.3, which printed its version. One reader had installed Biome 2.6.4 before, ran only `--version` and deleted it. No result here rests on either.
- macOS and Windows were not run. The Windows check used stand-ins for the C compiler and the assembler, which is enough for `cargo check` and builds nothing.
- Twelve of the copied React and accessibility rules were not read in full: react/components.rs, react/hooks.rs, frameworks/unit_tests.rs, use_jsx_key_in_iterable, use_react_async_server_function, no_component_hook_factories, no_next_async_client_component, no_void_type_return, use_semantic_elements, use_heading_content, use_focusable_interactive, no_noninteractive_element_interactions.
- Growth of `rasp watch` and the daemon were read, not run.
- The environment refused to delete wip-review-one-settings-file (HTTP 403). That branch holds the same commit as this one and can be deleted.

## For the release notes

All of this is about things that are new in 0.2.0, except: a task is no longer shown as cached after a change in a crate behind `[patch]`, in a crate of another workspace, or in a folder behind `overrides` or `resolutions`; `rasp deadcode --config` reads knip.json when the named file has no table; `no-useless-spread` no longer depends on the order of a union. The notes should also say that fixes which Biome calls unsafe are not applied by `rasp check --fix`, and that the `biome/` rules do not look at the scripts in Vue, Svelte and Astro files.

READY af2f681c4d7b384e0e570fc0be88eead74318f3f
