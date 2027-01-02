# What an independent reader found

Your part is origin/wip-css-and-html-rules-check-5: points 1 to 5 of its section, 6 and 7 as sentences in the docs. Found by reading only: prove each point first, then one commit for each repair with a test that fails without it. Afterwards move the work onto origin/wip-settings-with-all-reviews (later settings-with-all-reviews), the new base of 0.2.0, and follow the table of the reader where both changed the same. Delete this file, finish with your report and READY. The contents of 0.2.0 freeze on Sunday at 06:30.

I read both branches by diff and ran nothing, so every result below is derived from the code. `R/` stands for `crates/rasp-biome-rules/src/`. "New base" is `wip-settings-with-all-reviews`. I found no loosened test and no certain panic.

## wip-js-rules-check-5

1. **Fix writes broken code.** cf43d079e, `R/lint/correctness/no_string_case_mismatch.rs:100`
   - Input: `s.toUpperCase() === 'a"b'` becomes `"A"B"`. Only backslashes are guarded. Sure.
   - Repair: take the new base's guard, which also refuses quotes. Add this input as a test.

2. **Fix changes characters.** cf43d079e, `R/lint/complexity/no_unnecessary_template_expression.rs:233`
   - Input (script file): `` `${"\1"}${"2"}` `` becomes `"\12"`, a newline. `push_part` handles only `\0`. Sure.
   - Repair: take `join` from the new base, which offers no fix here. Drop this branch's `\x001` expectation.

3. **Fix damages a doc comment.** Old fault, `R/lint/correctness/use_single_js_doc_asterisk.rs:237`
   - Input: the line ` ** **bold** x` becomes ` ***bold** x`. Fairly sure.
   - Repair: take `last + 1` from the new base. Keep `is_an_item_of_a_list` from here.

4. **False alarm in Rust.** 5a29513fe, `src/rules.rs:1012`
   - Input: `// region: helpers`, the form rust-analyzer folds. `no-comments` now reports it but still keeps `// endregion`. The docs promise both stay. Sure.
   - Repair: accept `region:` outside scripts. Test it in Rust.

5. **Quadratic time.** cf43d079e, `R/utils/module_kind.rs:59-81`, called at `no_redundant_use_strict.rs:124` and `no_global_dirname_filename.rs:78`
   - Input: a browserify bundle with thousands of `"use strict"` functions. Each one walks the whole tree looking for `import.meta`, and may read `package.json` again. Sure about the growth, not the seconds.
   - Repair: compute the kind once per file as a service, like `Constructed`. Add a growth test.

6. **Differences from Biome are undocumented.** The site changes cover only the two comment rules. Missing are `useArrowFunction`, `noComponentHookFactories`, `noRedundantUseStrict`, `noGlobalDirnameFilename`, `noThisInStatic` and the doc-comment list exception. The differences make sense.
   - Repair: add one sentence per rule.

## wip-css-and-html-rules-check-5

1. **Exponential memory.** fa541fa49, `R/css.rs:82`; `no_duplicate_selectors.rs:144`
   - Input: `& & {` nested 40 times. Each level counts as one selector, but the text doubles. Sure.
   - Repair: count `&` as the new base's `selectors()` does. Keep its `& &` test.

2. **Large files skipped.** fa541fa49, `R/css.rs:99`
   - Input: over 100000 flat selectors plus one nested rule. Flat selectors count too, so the whole file goes unchecked with a wrong message. Sure.
   - Repair: add to the total only below a parent, as the new base does. Test it.

3. **Real fault lost.** 3c37f55f0, `R/css/fallback.rs:42`
   - Input: `height: 100dvh; height: 100vh`, or `padding: 1px; padding: 1px 2px`. Any difference in units or parts counts as a fallback, even in the wrong order. Sure.
   - Repair: report when the earlier value has the newer unit, function or keyword. Otherwise say in the docs that order is ignored.

4. **Exact duplicate import lost.** d524cc765, `no_duplicate_at_import_rules.rs:87`
   - Input: `@import "a.css"; @import "a.css" screen; @import "a.css";`. The third is silent. Sure.
   - Repair: remember separately that an import without media was seen. Test three imports.

5. **Language tags wrong both ways.** 3953be3a4, `R/html/lint/a11y/use_valid_lang.rs:145`
   - `lang="eng"` and `en-english` now pass. `bs`, `lb` and `ar-PS` are still reported, because Biome's lists lack them. The rule's comment still lists `en-babab` as invalid. Sure.
   - Repair: report three-letter codes that have a two-letter form, and add the missing codes. Correct the comment.

6. **Labels skipped.** dcfd1880e, `no_label_without_control.rs:120`
   - Input: `<label>{{ t('name') }}</label>` without a control is silent. Sure; intended but undocumented.
   - Repair: skip only when the whole label is one template tag, or document it.

7. **Smaller gaps.** Any `-webkit-` media feature passes, typos included (121fe7010, `R/css/utils.rs:171`). Above 512 combined selectors, a nested rule and its children are skipped silently (ed8187b7f, `no_duplicate_selectors.rs:295`).
   - Repair: document both, and name the skipped rule.

## Overlap with the new base

The new base already holds the reworked commits of both reviews.

| Place | Right version |
|---|---|
| `noStringCaseMismatch`, template expression, JSX svg title | New base |
| `useSingleJsDocAsterisk` | Both combined |
| `noFlatMapIdentity`, `noProcessGlobal`, `useStaticResponseMethods` | JS branch |
| `useArrowFunction`, `noUselessContinue`, `useSimpleNumberKeys` | JS branch; the new base's tests expect the old, wrong output |
| `expected.json`, `commonJsValid.js` | JS branch |
| `R/lib.rs` | New base, plus `Wanted`, line ends and the whole-file check for `useStrictMode`. The new base rechecks only one statement, so a later `with` can slip through. |
| Comment guard, `context/mod.rs` | New base, plus `applies` |
| `css-duplicate-selectors` | CSS branch; it treats equal layer names as one |
| Selector limit | New base's counting, CSS branch's "not checked" outcome |
| `css-useless-escape-in-string` | New base's single-pass fix, plus `is_needed_escape`, which protects `<\/style>` |
| Fix range, `native.rs` | New base's `change_between` |
| Unreadable HTML | New base's message, plus the CSS branch's tolerant `read` |
| `<!--` and CDATA | Both |

## Verdict

- **wip-js-rules-check-5: yes**, after repairs 1 to 5 and the merge above. Its report still says "In progress" and "tests not run yet", so the full test run must pass before the freeze.
- **wip-css-and-html-rules-check-5: yes**, after repairs 1 to 5. Repairs 6 and 7 can be documentation only. Its report says "The other checks are still to run", and `scripts/biome-parity.py` will fail until it has the list of intended differences.
