# Review of the rules for HTML, CSS and JSON, of pages with scripts and of comments (RHC1)

Base: de3b7e760. 22 repairs of the first review were read and tried, and seven new faults are repaired, one commit each. Two of them are in the released 0.1.10 and belong on the list for 0.1.11: (1) and (2).

## Verdict

With the eight commits of this branch the rules for HTML, CSS and JSON, the pages with scripts and the comments can go out. Without them they cannot, because a project with valid JSON fails without any setting (4) and because scripts of pages and of Vue, Svelte and Astro components are passed over with exit 0 (1, 2, 3).

## The 22 repairs

The hashes are those of the task; the same commits stand on the base under other hashes.

All of them were taken out together (`git apply -R` of the source of each, the tests stay) and the tests were run: the tests of each fail without it and pass with it, with one exception: 852d0c260 has only a unit test in a crate whose tests no job runs (see 8). The one that changes only text is marked.

| Commit | Title | Result |
| --- | --- | --- |
| a01a6327b | Read every script of a page that a browser runs | right |
| 8aaed23c3 | Check a style attribute with any white space before its equals sign | right |
| 963910c43 | Read no style sheet out of an XML file | right |
| 07d3cc8cd | Read long brackets of Lua and a # literal of Nim as text | right; the neighbours Julia and Elixir had it already |
| 24edd6e4c | Read tags, ticks and byte marks of pages as they are written | right |
| f507d3044 | Show no comment inside character data | right |
| 852d0c260 | Read every script of a page to its end | too narrow: `<!--` in a title, an attribute, a text area, a style or a template still hid every script behind it. Repaired (3). Its unit test fails without it, but is never run: repaired (8) |
| 9f9c5ca38 | Leave comments in JSON to json-syntax | right |
| 7c1064abf | Name JSON that is not searched for repeated keys | made valid JSON an error in a project without any config. Repaired (4). Silent for .jsonc and tsconfig.json. Repaired (5) |
| c352f8563 | Warn that a page is not checked instead of calling it wrong | right |
| b03938fe5 | Let ignore_non_dom leave out elements that HTML does not have | right |
| 4a26b9c1e | Leave out styles with character references | only for attributes: the style of an svg has them too. Repaired (6) |
| 2cc820769 | Correct three sentences about rules for HTML and JSON | right, text only |
| 83cf51225 | Share the names of classic scripts of a page, not of modules | right, but handlers and scripts that are not checked were no users of a name. Repaired (7) |
| 18276b425 | Refuse nested rules that stand for too many selectors | right: without it the system ends the process for lack of memory. Long selectors at the limit take 3.6 s in a debug build |
| 98733bb74 | Keep the space behind a code point in a CSS string | right: 6,000 random strings, 3,448 changed by the fix, and css-tree reads the same value from each before and after |
| 1a8cef6fe | Read INDEX.HTML as a page | right for `rasp check`; `rasp lint` still passes over INDEX.HTML, see below |
| 93d0a366a | Read only CSS in a style element | `<style type>` without a value was left out without a word. Repaired (6) |
| 99e61fd87 | Keep the same selector in two layers apart | right; two `@media` blocks are kept apart the same way |
| 93cee72f6 | Check two options of CSS rules with the settings | right |
| 271310c5b | Read CSS between <!-- and --> | right for one pair of marks around everything |
| f84a63f9b | Show the line that css-empty-source really names | right, the test compares the page with the program |

One test of the first review, `a_byte_mark_moves_no_finding_in_a_page`, compares the time of two runs and fails at random (10ms against 5ms). The session with the branch wip-review-lint-fixes-1 repaired it in ff7891c3, so it is not repaired here a second time. That commit has to go in.

## New findings, repaired

Each was tried with the released 0.1.10 too. (1) and (2) are in it. The silence of (5) is in it as well, but that is no candidate for 0.1.11: nothing is lost there and the file is broken for every other reader. The rest is about things that 0.1.10 does not have: `html = true`, the css-, html- and json- rules from Biome, the message about JSON that cannot be searched.

1. **Lint a Vue file whose script tag spans several lines** (high, green although something is broken, **in 0.1.10, for 0.1.11**). Prettier writes long tags this way:

   ```
   <script
     setup
     lang="ts"
   >
   debugger;
   </script>
   ```

   0.1.10 and the base: "no problems", "Linted 2 files", exit 0, no rule ever looked at it. Now the finding and exit 1. Commit 1b217cc4, one line; the file is the same as in v0.1.10, so it applies there. Svelte and Astro were right already. Test: `the_tag_of_a_script_in_a_component_may_span_several_lines`.
2. **Find the scripts of a component behind a <!-- that starts no comment** (high, green although something is broken, **in 0.1.10, for 0.1.11**). Vue, Svelte and Astro: `<div title="<!--">`, a string `"<!--"` in the first script, `content: "<!--"` in a style, `<!-- a --!>` or `1 <!-- 2`, and every script behind it is passed over: exit 0. Commit 592fbe11. It does not apply to 0.1.10 as it is: the three functions `ends_a_name`, `length_of_comment` and `length_of_text` stand in html.rs, a file that 0.1.10 does not have, and have to come along in mod.rs (20 lines). Rarer than (1), so when the list for 0.1.11 is full, (1) goes first. Checked with 0.1.10 and no settings at all: without the `<!--` it shows no-debugger, with any of the six forms nothing, in all three languages. Test: `a_mark_of_a_comment_in_a_component_hides_no_script`.
3. **Find the scripts behind text that is no markup** (high, green although something is broken). `<title><!--</title><script>debugger;</script>` with `html = true` and no-debugger: "0 errors", exit 0. The same for `<a title="<!--">`, `<textarea>`, `<style>`, `<noscript>` and `<script type="text/template">`. A script inside of an attribute or a text area was checked although nobody runs it ("Unterminated string"). Test: `text_that_is_no_markup_hides_no_script_and_holds_none`.
4. **Warn about valid JSON that is not searched for repeated keys** (high, healthy projects fail). `{ "b": "\ud800" }` or 600 nested arrays and no config: 0.1.10 ends with 0, the base with 1 and an error. Now a warning and 0. Test: `valid_json_that_cannot_be_searched_for_repeated_keys_makes_no_error`.
5. **Name a settings file with comments that cannot be read** (medium). `"strict": true,, "strict": false` in tsconfig.json or a .jsonc file: nothing, exit 0. Now a warning. Test: `a_settings_file_with_comments_that_cannot_be_read_is_named`.
6. **Read a style in a drawing as the XML that it is** (medium). `<svg><style><![CDATA[ a {} ]]></style></svg>` and `font-family: &quot;Inter&quot;` in the style of an svg, found on a public page: "invalid CSS", exit 1. Test: `a_style_in_a_drawing_is_read_as_xml_and_a_type_without_a_value_is_css`.
7. **Count what handlers and unchecked scripts of a page use and declare** (medium, false alarms). `<button onclick="pay(price)">`: pay and price are "declared but never used". `var shop = {{ shop }};` in one script, `shop.name` in the next: "not defined". Test: `a_page_uses_its_names_in_handlers_and_in_scripts_that_are_not_checked`.
8. **Test the scripts of a page where the tests are run** (a test that proves nothing). The crate of the linter has `test = false` and every job leaves out `rasp-oxc-*`. The unit test of 852d0c260 is never run, so its repair could be taken out and everything stayed green. Tests: `a_comment_or_an_end_in_another_form_hides_no_script` and `text_that_is_no_markup_hides_no_script_and_holds_none`, with the program itself. The 46 unit tests of the loaders were run once by hand in a crate of their own: all pass.

## Measured

- Scripts of 500 public pages beside parse5: 3,743 of 3,744 are found at the same place, none too many. The missing one never ends, and browsers do not run it.
- Comments of the same pages (15,900) beside parse5: 2 missed, 14 too many (inside `noscript`, `iframe` and scripts).
- 1,540 public style sheets beside css-tree and Biome 2.6.4: 95 are called invalid, most of them rightly (star hacks, leftovers of SCSS); the rest is under "Open". 34 s and 376 MB with a debug build. The findings on the files that both read are the same but for 10 css-duplicate-selectors, which are the same selector in two layers.
- 100 of 461 pages are not checked by the html- rules and each of them is named. Biome cannot read 101 of them.
- The base against this branch on the 500 pages: the html- and css- rules change one finding (an svg with `&quot;`, an error before). The linter loses 681 no-undef, 48 no-unused-vars and 3 wrong parse errors, nothing new.
- Hostile inputs for HTML, CSS and JSON (nesting, open quotes, open comments, open tags, 0.8 MB each): every one ends with a message or a result, none with a crash, and time grows with the size. For components with the release build: 100,000 open comments, styles or tags end within 0.1 s; tags that are open more than 20,000 deep are refused with a message and exit 2, as before.
- `--fix` in a Vue file with `\r\n`, a tag over several lines and `é` in the second script changes the right bytes.
- Instructions (`scripts/bench.py count --limit 3`, both builds made as in the job "No command gets slower"): all 31 commands between -0.5% and +0.1% of the base, the binary +0.04%.

## Tests

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: clean.
- Windows: a bare `cargo check --target x86_64-pc-windows-msvc` ends here in the C code of psm for lack of a Windows compiler, so `scripts/clippy-elsewhere.py x86_64-pc-windows-msvc` was run, which brings a stand-in for it and checks every crate and every test with `-D warnings`: clean.
- The repairs of the page and component loaders were taken out again (html.rs, vue.rs, svelte.rs, astro.rs and mod.rs as before 852d0c260, which is eca51e6a on the base) and tests/lint_html_scripts.rs run: the five tests for (1), (2), (3), (7) and (8) fail, the other 12 pass. With the repairs 17 of 17 pass.
- As a user that is not root: tests/honest_files.rs (30 of 30), the four test files of this area and 31 others that take a permission away: all pass but the flaky one named above, and tests/sql_dialects.rs did not end within my limit of 4 minutes there (as root it passes, 167 of 167).
- The whole suite (`cargo test --workspace`): built by cargo, and because one after the other would have taken over an hour, the 917 test programs were run several at a time by a small script, the unit tests by cargo. About 12,200 tests pass (8,600 in the test files, 3,640 unit tests), one fails. Some tests compare with other programs and failed until the versions of CI were there (oxlint, knip, Prettier 3.10.3); with them they pass. Two failed only on the overloaded machine and pass alone: the flaky `a_byte_mark_moves_no_finding_in_a_page` and `long_lists_are_merged_without_comparing_every_pair` of rasp-dart. The one that stays red is in tests/skills.rs, and it is red on the base too, see "Open".
- tests/hard_inputs.rs with the release build of this branch (`--ignored --skip every_case`): all pass that ended, among them `check_grows_with_the_file` and `lint_grows_with_the_file`. `fmt_grows_with_the_file` did not end within 15 minutes on the loaded machine; this branch changes nothing in the formatters, and "fmt cold" and "fmt warm" need the same instructions as before.
- Not run here: anything on a real Windows or macOS. This branch adds no path, no process and no file access; the line ends `\r\n` are in the tests.

## Open, proven and not repaired

- `rasp lint` passes over scripts in INDEX.HTML, as it does over A.JS and A.Vue: the linter compares endings with their letters as written. Alone such a file gives "no file was checked", beside others nothing.
- Time grows with the square of the number of findings with a fix, for css-useless-escape-in-string and its like (known from the first review): 3,448 fixes in 180 KB take 26 s in a debug build and 21 s in a release build (measured while other builds ran). The edit that Biome offers in place of the whole text is built from the start of the file, so it brings nothing. None of the 1,540 public style sheets comes near it.
- Biome's parser refuses some valid CSS, and that is an error, not a warning: `:is()` and `:where()` without a selector (7 public files), names with `…` or `•` from Tailwind (7), `@container style(--n > 2)` (1), `"\0"` in a string. Biome 2.6.4 refuses the same. An owner may prefer a warning, as for HTML.
- More than one pair of `<!-- -->` in a style sheet, or one behind a comment or `@charset`: "invalid CSS".
- no-comments lists `<!-- -->` inside of an attribute, a title or a text area, where it is text. None in 500 public pages.
- `<script language="VBScript">` without a type is read as JavaScript.
- A `"<!--"` in the text of a component, in braces (`{"<!--"}`), followed by a script and later by a real comment, still hides that script, as it does in a page.
- Names declared with `var a, b;` in a script with template tags: only `a` counts as declared, so `b` may be called "not defined" in the next script. Without (7) `a` was as well.
- Not of this area, and red on the base as well: `every_skill_is_short_and_named_after_its_folder` in tests/skills.rs, because plugin/skills/rasp-config/SKILL.md has 455 words since de3b7e76 and fewer than 450 are allowed. CI will be red until six words go.
- The unit tests of all crates `rasp-oxc-*`, rasp-oxlint and rasp-biome-rules are switched off (`test = false`). The vendored ones need crates that are not in the workspace (insta, markdown).

## For the release notes

- Vue components whose `<script` tag spans several lines are linted now. Before, they were counted as checked and never read, so a project may see findings in them for the first time. (0.1.11 too, if (1) goes in.)
- Scripts in Vue, Svelte and Astro files behind an attribute, a string or a style with `<!--` are linted now. (0.1.11 too, if (2) goes in.)
- A .jsonc file or a tsconfig.json that cannot be read gives a warning now.

READY 9dd3e999b8f6cd915db163db51b0a46ea490bea7
