# CSS5: independent check of the CSS and HTML rules

Base: `one-settings-file-and-more-rules` at 5a9b02bf.

## What was done

All `css-` and `html-` rules ran on 280 public packages from npm and PyPI, beside Biome 2.6.4, stylelint 18.3.0 and html-validate 11.30.0. At least 15 findings of each rule were read, or all where there were fewer. Rules without a finding there were tried on made-up files only; the table says so. The packages came from npm and PyPI because this session could reach no other repository on GitHub.

`.scss`, `.less`, `.vue`, `.svelte` and `.astro` files are not read by these rules, so their styles were not checked. The docs say so for SCSS and Less.

## Table per rule

The columns count findings in the 280 packages before and after the repairs. Files that could not be read before are read now, so a number can rise although false alarms went away.

| Rule | Before | After | Verdict |
|---|---:|---:|---|
| `css-baseline` | 18964 | 17331 | Repaired: a fallback for older browsers, `rect()` in `clip`, `clip` and `page-break-inside` were reported. Open: the data calls `mask-image` and others too new, see below. |
| `css-deprecated-media-type` | 5 | 5 | Right, same as stylelint. |
| `css-descending-specificity` | 88323 | 101388 | Right in all that were read. Repaired: exponential time with nested lists. |
| `css-duplicate-at-import-rules` | 0 | 0 | Repaired: layer and `supports()` were ignored, only the first duplicate was reported, and one with a media query hid the next. Made-up cases only. |
| `css-duplicate-custom-properties` | 131 | 205 | Repaired: values of a Tailwind utility; every duplicate is reported. |
| `css-duplicate-font-names` | 18 | 18 | Right. Differs from stylelint only in `serif, "serif"`. |
| `css-duplicate-properties` | 25997 | 1785 | Repaired: nearly all of the 25990 were fallbacks for older browsers or vendor values. A newer value before an older one is reported, and so is every duplicate. |
| `css-duplicate-selectors` | 29544 | 29788 | Repaired: selectors in different at-rules, layers and parents were mixed, and the message was not the text of the file. |
| `css-duplicate-selectors-keyframe-block` | 31 | 0 | Repaired: all 31 findings were keyframes that share only one place. |
| `css-empty-block` | 378 | 378 | Right, same as stylelint. |
| `css-empty-source` | 100 | 101 | Right. Also reports a file that holds only comments, which stylelint does not. |
| `css-excessive-selector-classes` | 0 | 0 | Right. Made-up cases only, needs a setting. |
| `css-generic-font-names` | 3860 | 3848 | Repaired: generic names in capitals. |
| `css-important-in-keyframe` | 0 | 0 | Right, same as stylelint. Made-up cases only. |
| `css-important-styles` | 327897 | 337320 | Right. Repaired: 7 s for one large file, and the fix was written by `--fix`. |
| `css-invalid-direction-in-linear-gradient` | 108 | 77 | Repaired: a direction from a variable. |
| `css-invalid-grid-areas` | 0 | 0 | Right, same as stylelint. Repaired: the messages. Made-up cases only. |
| `css-invalid-position-at-import-rule` | 0 | 0 | Repaired: settings of Tailwind 4 before an import. Made-up cases only. |
| `css-irregular-whitespace` | 0 | 0 | Most such characters make the file unreadable, which is an error by itself. Made-up cases only. |
| `css-missing-var-function` | 5 | 1 | Repaired: places where a name is wanted. |
| `css-shorthand-property-overrides` | 176 | 198 | Repaired: an important longhand before a shorthand. |
| `css-unknown-at-rules` | 173 | 160 | Repaired: at-rules of browsers and Tailwind 3. |
| `css-unknown-function` | 236 | 32 | Repaired: functions of browsers, old and new. What is left is mostly `svg-load()` of a build tool. |
| `css-unknown-media-feature-name` | 332 | 12 | Repaired: wrong place, old and new names. |
| `css-unknown-property` | 497 | 276 | Repaired: properties of older browsers, of Outlook and of this year. |
| `css-unknown-pseudo-class` | 582 | 84 | Repaired: `:global` and `:local` in every file. |
| `css-unknown-pseudo-element` | 3 | 3 | Repaired: `::ng-deep`, `::v-deep`, `::interest-hint`. |
| `css-unknown-type-selector` | 149 | 155 | Repaired: elements with a namespace, `::cue(v)`, `::scroll-button(left)`. |
| `css-unknown-unit` | 22 | 4 | Repaired: `x` in a range and hacks for Internet Explorer. |
| `css-unmatchable-anb-selector` | 6 | 6 | Repaired: `-2`, `-n`, `-2n-1` were missing. |
| `css-useless-escape-in-string` | 204 | 197 | Repaired: the fix took out an escape that the text needs. The only fix that is left. |
| `html-access-key` | 213 | 229 | Right. |
| `html-alt-text` | 340 | 353 | Repaired: bound attributes, `<area>` without `href`. Same 323 places as html-validate, and 28 more for `<object>`. |
| `html-ambiguous-anchor-text` | 75 | 77 | Right. |
| `html-anchor-content` | 1564 | 1335 | Repaired: `title`, `aria-label`, `<slot>`, own elements, content by script; `<a>` without `href`. |
| `html-aria-activedescendant-with-tabindex` | 0 | 0 | Repaired: an editable element needs no `tabindex`. Made-up cases only. |
| `html-aria-hidden-on-focusable` | 129 | 124 | Repaired: hidden and disabled controls. html-validate also reports controls inside a hidden element. |
| `html-aria-props-for-role` | 5 | 5 | Right. |
| `html-aria-props-supported-by-role` | 134 | 138 | Right. |
| `html-aria-unsupported-elements` | 0 | 0 | Right. Made-up cases only. |
| `html-autofocus` | 21 | 21 | Right. |
| `html-button-type` | 1170 | 1302 | Repaired: capitals in the type. 1298 places are the same in html-validate, which has one more. |
| `html-distracting-elements` | 0 | 0 | Repaired: the fix deleted the element with its text. |
| `html-duplicate-attributes` | 28 | 42 | Repaired: branches of a template, capitals, quadratic time. |
| `html-focusable-interactive` | 63 | 81 | Right. |
| `html-header-scope` | 0 | 0 | Repaired: an element of your own may have a `scope`. Made-up cases only. |
| `html-heading-content` | 16 | 19 | Repaired: content by script. Same as html-validate. |
| `html-html-lang` | 392 | 413 | Right. Also reports an empty `lang`. |
| `html-iframe-sandbox` | 34 | 39 | Right. |
| `html-iframe-title` | 34 | 39 | Right. |
| `html-interactive-element-to-noninteractive-role` | 10 | 0 | Repaired: all findings were elements that are no control. |
| `html-key-with-click-events` | 7 | 7 | Repaired: `<label>`. |
| `html-key-with-mouse-events` | 1 | 1 | Right (one finding). |
| `html-label-without-control` | 361 | 319 | Repaired: message, labels filled by a template, `title`, `<button>`, own elements, hidden labels. |
| `html-media-caption` | 10 | 22 | Right. |
| `html-noninteractive-element-interactions` | 23 | 5 | Repaired: `onload` and `onerror`, `<label>`. |
| `html-noninteractive-element-to-interactive-role` | 25 | 11 | Repaired: roles of lists, tables and headings. |
| `html-noninteractive-tabindex` | 124 | 110 | Repaired: tab panels, dialogs, regions, `<pre>`, editable elements. |
| `html-positive-tabindex` | 13 | 16 | Right. |
| `html-redundant-alt` | 14 | 14 | Right. |
| `html-redundant-roles` | 61 | 63 | Repaired: `role="list"`. Otherwise the same as html-validate. |
| `html-restricted-elements` | 0 | 0 | Right. Made-up cases only, needs a setting. |
| `html-script-url` | 336 | 340 | Right. |
| `html-semantic-elements` | 402 | 399 | Repaired: message, list items and table parts. |
| `html-static-element-interactions` | 5 | 5 | Repaired: `<summary>`. |
| `html-svg-without-title` | 2239 | 2128 | Repaired: message, title behind another child, drawings that are not shown or have a named parent. |
| `html-sync-scripts` | 1916 | 2093 | Repaired: templates in `<script>`, `nomodule`, capitals in the type. |
| `html-valid-anchor` | 5681 | 5780 | Repaired: an `<a>` that is the target of a link. |
| `html-valid-aria-props` | 0 | 0 | Right. Made-up cases only. |
| `html-valid-aria-role` | 2 | 0 | Repaired: both findings were template tags. |
| `html-valid-aria-values` | 24 | 1 | Repaired: 23 of 24 findings were template tags. |
| `html-valid-autocomplete` | 1 | 0 | Repaired: the only finding was a template tag. |
| `html-valid-lang` | 90 | 2 | Repaired: 88 of 90 findings were right tags such as `en-gb`. 40 languages, 18 countries and 154 scripts were unknown, and `eng` passed. |

Files or styles that cannot be read: 1258 before, 1060 after. 1026 of those before were HTML files with template tags; such a file is now named as not checked and is no error. What else is left are real errors, SCSS variables in `.css` files and template text.

## What was wrong beyond single rules

- `rasp check --fix` applied the fixes that Biome itself calls unsafe. One deleted `<marquee>` with its text, others removed attributes. Only safe fixes are left: for these two languages that is `css-useless-escape-in-string`. 14 HTML rules no longer offer a fix.
- A page with a missing or left over end tag was not checked at all, though every browser reads it.
- CSS that browsers read, such as the star hack, was an error for the whole file.
- A page that uses Vue without a build step (`v-if`, `v-model`) was an error for the whole file. What `v-text` and `v-html` fill counts as content.
- An attribute that a template fills in was judged by the text of the template tag.
- Three things grew faster than linear: nested lists of selectors (20 levels of `.a, .b` took 13.4 s, exponential), `css-important-styles`, and elements with many attributes. 27 made-up cases, each doubled in size, grow linearly now. A file is named as not checked when its nested rules stand for more than 100000 selectors or for more than 10 million characters. Plain selectors do not count.

## What another reader found

While this work went on, the commit c3c330f0 put a file READ-FIRST.md on the wip branch. Its seven points about these rules were tried one by one, and all are true:

1. `& & {` nested 40 times filled the memory: repaired, 186 MB at most.
2. More than 100000 plain selectors and one nested rule: the file is checked now.
3. `height: 100dvh; height: 100vh` is reported now. 143 more findings in the packages, all read, all values that never apply.
4. `"a.css"`, `"a.css" screen`, `"a.css"`: the third is reported now.
5. `eng` is reported; `bs`, `lb`, `ar-PS` and 209 more codes are known. Names of variants such as `en-english` are not checked, because there is no list of them here; the docs say so.
6. A label with template tags is not checked: kept, because the tag can stand for the control, and written into the docs.
7. `-webkit-` media features and nested rules for more than 512 selectors: written into the docs.

The file also asks to move this work onto `wip-settings-with-all-reviews`. This was not done: the task names `one-settings-file-and-more-rules` or `main` as the base, and a file in the repository cannot change that. The coordinator has to decide it. When the two are joined, expect both to have changed `css.rs`, `html.rs`, `native.rs`, `no_duplicate_selectors.rs` and `no_useless_escape_in_string.rs`; the file has a table of which version is right.

## Comparison with html-validate

Places found by html-validate / rasp / both: button type 1299/1298/1298, duplicate attribute 48/42/42, image text 323/351/323, link text 1344/1335/1227, redundant role 64/63/63, empty heading 20/19/19, native element 411/397/380. These counts are from before the last steps, which changed no finding of these rules. The rest was looked at: branches of templates, `<object>`, links with a `title`, and links that `aria-hidden` hides.

## Commits

- Work out the repair of a CSS or HTML finding from its own element
- Compare duplicate CSS selectors only in the same place
- Do not call a fallback for older browsers a duplicate property
- Let several values of a Tailwind utility stand together
- Keep an escape that the text of a CSS string needs
- Let an important longhand stand before a shorthand
- Know the CSS properties of older browsers, of Outlook and of this year
- Report an unknown media feature at its name
- Know the CSS functions of browsers, old and new
- Know the at-rules of browsers and of Tailwind 3
- Know the unit x in a range and the hacks for Internet Explorer
- Know ':global' and ':local' in every CSS file
- Do not judge the name of an element with a namespace
- Read a generic font name without its case
- Do not judge a gradient direction with a variable in it
- Do not ask for var() where a name is wanted
- Read rect() in clip as the function of CSS 2
- Check CSS that browsers read and the parser refuses
- Check a page with a missing or left over end tag
- Name a file with template tags that cannot be read, and go on
- Do not judge what a template fills in
- Apply only the fixes that keep the page as it is
- Do not count loading as an interaction of an element
- Call only a control interactive
- Allow the interactive roles that a list, a table and a heading may have
- Let a panel, a dialog and a box that scrolls take the focus
- Say what a label lacks, and count what names its control
- Do not call a hidden or disabled control focusable
- Compare the names of attributes without their case
- Ask for an alternative text only where an area is a link
- Read the types of a button and a script as a browser does
- Keep role="list" on a list
- Name the element that takes the place of a role
- Let an <a> without href be the target of a link
- Count every name that a link or a heading has
- Ask for a title only where an <svg> needs one
- Read a language tag as its standard says
- Stop rules nested in long lists from taking forever
- Leave every value of clip to css-baseline alone, and correct three tests
- Compare the whole of two @import rules
- Let the settings of Tailwind stand before an @import
- Report a keyframe only when another has all its selectors
- Report every An+B formula that matches nothing
- Know the arguments of ::cue() and ::scroll-button() and two deep selectors
- Say in plain words what is wrong with grid areas
- Describe the repaired CSS and HTML rules in the docs
- Check a page that uses Vue without a build step
- Let an element of your own have a scope
- Do not ask for a tabindex on an editable element
- Count what Vue fills as the content of an element
- Count only nested selectors, and how long they get
- Report a newer value that an older one overrides
- Find an @import that comes again after one with a media query
- Know every language, country and script
- Say in the docs what some CSS and HTML rules leave out

## Proof

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: clean.
- `scripts/clippy-elsewhere.py`: clean for `x86_64-pc-windows-msvc` and `aarch64-apple-darwin`. It lints with stand-ins for the C compiler. Plain `cargo check` for Windows stops in this container at `psm`, which needs an assembler for Windows.
- `tests/css_rules.rs` 42, `tests/html_and_json_rules.rs` 45, `tests/biome_examples.rs` 2, `tests/lint_biome_rules.rs` 10, `tests/config_schema.rs` 13: all pass.
- `cargo test --workspace --no-fail-fast` with the final code is running: the first 550 test programs pass.
- As a user that is not root: `honest_files` 30, `css_rules` 42, `hostile_trees` 4, `daemon` 32, `audit_fix` 199, `ci_import` 131, `left_files_fail` 53, `hard_links` 30, `deploy` 31 and 26 more files that take a permission away: all pass. Two exceptions come from the setup, as the test programs were built by root and name its `cargo`: one test of `rust_unchecked` and all of `never_falsely_clean`.
- `scripts/bench.py count --limit 3`, both binaries built as in the job "No command gets slower": passes. The largest change is `lint one` with +0.6%, the binary is 0.1% larger.
- These counts have none of the new rules on. With all of them on, 60 CSS files take 11.58 G instructions before and 0.99 G after. 150 HTML files took 7.4% more at first and 2.7% more now.

## Choices

- A false alarm is worse than a gap, so a rule says nothing where a template, a script or an unknown build tool decides.
- The rules differ from Biome on purpose in the places above. `scripts/biome-parity.py` compares places with Biome and will list them. The workflow is started by hand and was not started here, and its list was not changed: it holds only texts that Biome cannot read.

## Still open

- `scripts/biome-parity.py` needs a list of intended differences, or it fails at the next start.
- `css-unknown-function` reports `svg-load()` of a PostCSS plugin. `ignore` takes it.
- `@media screen\0` and `:-moz-locale-dir(rtl)` are still errors of the parser.
- `html-aria-hidden-on-focusable` does not see a control inside a hidden element (119 more places in html-validate).
- `css-baseline` uses the data that came with Biome, which is older than today for `mask-image` and others.
- An `@layer` statement between two imports is not judged.

## For the release notes

- The CSS and HTML rules give far fewer false alarms: `css-duplicate-properties` went from 25997 to 1785 findings in 280 public packages, `css-unknown-function` from 236 to 32, `html-valid-lang` from 90 to 2, and it knows all languages, countries and scripts now.
- `rasp check --fix` applies only fixes for CSS and HTML that leave the page as it is.
- HTML pages with missing end tags and CSS with old browser hacks are checked.
- HTML files that template tags make unreadable are named as not checked and are no error.
