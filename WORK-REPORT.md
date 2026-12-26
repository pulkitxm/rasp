# rasp i18n, rasp schema and rasp env on real projects

Branch `i18n-schema-env-far`, from `origin/main` with `options-honest` merged first and `origin/main` merged twice later (#1007, and #1017 before the last checks).

Compared with: ajv 8.20 with ajv-formats 3.0.1 and ajv-draft-04, js-yaml, the JSON-Schema-Test-Suite, SchemaStore's own test files, dotenv 18.0.10, and for Rails the locale data of rails-i18n 8.1.2 and the behaviour of i18n-tasks (Ruby 3.3.6). rasp names no version of these tools in `.github`, so the newest ones were used. There is no single official tool for the other catalogs; there, findings were sampled and compared with the source files and with how the library of the project looks a message up.

## Projects

52 clones, each read at this commit and deleted afterwards.

- json-schema-org/JSON-Schema-Test-Suite `5010d028b8ad1ae1cce4ee85e495730cd38f374a`
- excalidraw/excalidraw `c2afe49b0c37eef1983e65fc6a4a15d873a1fd0c`
- elk-zone/elk `8b6ffc779891afa4282fd50545e90719a5e575b7`
- ixartz/Next-js-Boilerplate `bdb82ed7a8527830f67c11cd9964d57386f30d97`
- umami-software/umami `71b7be542490e6b7b342e4cf6873af592fbc1833`
- outline/outline `5583d46d23148dcb0113663df40770307f3229dd`
- amannn/next-intl `c77af0fe980178c3a6644662b078b30b8532886a`
- bluesky-social/social-app `946700f30a6fcb239e477a9f5eaf3aeffff344b5`
- lingui/js-lingui `cad97969d2a8276b5e6602717915fecdd0545bd1`
- AmruthPillai/Reactive-Resume `f9e51412bd0be3115be7c5ec71885488bff27e07`
- documenso/documenso `1af80278910157ec04783552cfeafd2ce017fbad`
- homarr-labs/homarr `50215d248b070d2119310217477a3231f071c0ba`
- open-webui/open-webui `8f8ff29b4c6e869049ccc915b2d73ab5ff3f03d4`
- koel/koel `e08ec09b8a40dbfc4c74b3481345d57ac36126a7`
- jellyfin/jellyfin-web `3f312646a9728348749fe448cfd371e8e0a1352c`
- actualbudget/actual `4d014ef3a288a4590607eda3dc3a1b3ed79e3fb3`
- danny-avila/LibreChat `94707095c46a8b656f3a0e37ea8829fc5dbababe`
- hoppscotch/hoppscotch `f690151d3f262c97305f87ddf141c6c39699b21e`
- openedx/frontend-app-learning `48d2d200076edfa6f4c0a7641c94d10e6fd08431`
- openedx/frontend-app-authn `df89614cb3da5d1d8662e4e1f2dde3f036a09dfb`
- opencollective/opencollective-frontend `e68ac50ffd7bc1616c107327684821eadebfd66f`
- formatjs/formatjs `a1697005c4d5e809d72f85ff152c07cfe504cde1`
- publify/publify `aea9fdbbcb40cf67574d6cac71d1d04b39095998`
- solidusio/solidus `1b847ce6b1a3a27d1402e0518bd91005f2fcb21c`
- AlchemyCMS/alchemy_cms `17cff4038b5d350b55b5cb282f4c8880244a95c0`
- lobsters/lobsters `af5497b5caad2f5a601737e382b692d389a8d10f`
- fatfreecrm/fat_free_crm `351f7935b49a330132e23959b4f37ff9627ae6c0`
- diaspora/diaspora `d382e334db882976a42e39a90e00cfe2619c3398`
- openstreetmap/openstreetmap-website `bec6dd7e8ff0e0be13e4ee7cda5f220289602c08`
- redmine/redmine `fc87628ed9077d4cd855025d987e2bd63e7d8d07`
- loomio/loomio `d0c7fc4d12952da26a705a5942277bc1afe16bc6`
- forem/forem `4e295eb694c64a3b5309663381998488b2316150`
- consuldemocracy/consuldemocracy `1aa7ab02bf206969c2647f425ea490dd1ddc8149`
- mastodon/mastodon `aa681189f3ef03f319cdb8674c3bdb623f6da4f1`
- chatwoot/chatwoot `611e861c3cd3b48824a7a69c2e626432bf05899d`
- halo-dev/halo `fa2493a8eb2808a69d678b67101bd1fc1d8fd7b5`
- vbenjs/vue-vben-admin `1b296d3f6580c5af56256958903bdc8ac30d4516`
- directus/directus `7ef25318fc81c6d713b03e8ba2cc78ee1989facf`
- misskey-dev/misskey `47f2f6348930485ee41977a70073bb6b0ba1560a`
- formbricks/formbricks `2925cf6e69cfa2db0ccf50a669270013dddd7c5a`
- Infisical/infisical `6d2043bf134500ea5dcf1e602c2b90759a259932`
- makeplane/plane `6f1405541db8882ba343e8cf428ad1f56568735c`
- baptisteArno/typebot.io `34badb968ef8085c42bdc394428df6aaefb80d49`
- immich-app/immich `18a49e627ffde727216f720b693f501db71f21a5`
- zulip/zulip `c34b9078a0acf58b65bf3f3dd500ac9004468251`
- lobehub/lobe-chat `e7fb61d4d099871746328c66b3224ca23bfca7a1`
- calcom/cal.com `f54cedca20f59de526c432f06d26e26ecd71b9ee`
- SchemaStore/schemastore `8fcc218aed2d6dce873937c7b43de300403fdaa2`
- CycloneDX/specification `52dc6af1178c975df9b4e880ed34fee682daa7de`
- vega/vega-lite `64c38b5a350b63b0817b214baec57c5cc278156d`
- triggerdotdev/trigger.dev `33ff850594f22d5bb0303c45cc9a5be500c6e039`
- dubinc/dub `583cebf4b435774dbf3bcd74c8eecf489a479820`

## Results

### i18n: findings of `rasp i18n check` before and after

One number means no change. The table was made before the last five commits of this branch; on 8 of the projects, cloned again, the final binary gives exactly the same findings as the one before the two commits about speed. The big numbers that stay are messages that really are not translated.

| project | parse-error | duplicate-key | missing-key | extra-key | undefined-key | unused-key | placeholder-mismatch | markup-mismatch | plural-forms | invalid-message | empty-value | key-naming | untranslated |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| LibreChat | 0 | 0 | 196761 | 1992 | 10 → 0 | 189 → 187 | 88 → 78 | 0 | 3 | 0 | 0 | 0 | 603 |
| Reactive-Resume | 0 | 0 | 0 | 0 | 0 | 0 | 186 → 0 | 0 | 2198 | 0 | 5740 → 5738 | 0 | 2138 |
| actual | 0 | 0 | 0 | 0 | 814 → 0 | 2 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| alchemy_cms | 0 | 0 | 1141 → 1193 | 177 → 115 | 4 → 7 | 60 → 0 | 14 | 1 | 0 | 0 | 49 → 17 | 11 → 0 | 100 |
| cal.com | 0 | 0 | 33221 | 46 | 41 → 35 | 2356 → 2364 | 202 → 219 | 326 | 176 | 36 → 0 | 1 | 0 | 570 |
| chatwoot | 0 | 0 → 1005 | 18228 → 16110 | 3883 → 1666 | 90 → 43 | 379 → 305 | 437 → 167 | 22 | 0 | 276 → 0 | 560 → 12 | 0 | 244389 → 245320 |
| consuldemocracy | 0 | 0 | 219376 → 134722 | 88540 → 932 | 175 → 0 | 203 → 16 | 41 → 7 | 109 → 208 | 0 | 11 → 0 | 45 → 9 | 0 | 228 → 987 |
| diaspora | 0 | 0 | 59063 → 58207 | 4030 → 2267 | 21 → 2 | 288 → 35 | 496 → 283 | 160 | 0 | 24 → 0 | 204 → 106 | 0 | 340 → 281 |
| directus | 3 → 0 | 0 | 101637 → 111486 | 21 | 3 → 2 | 229 → 228 | 27 → 19 | 0 | 0 | 60 → 2 | 4 | 2 → 0 | 789 |
| documenso | 0 | 0 | 1902 | 230 | 0 | 0 | 35 → 26 | 7 → 3 | 186 | 0 | 5436 | 0 | 32 |
| elk | 0 | 0 | 0 → 8475 | 19104 → 46 | 805 → 2 | 0 → 8 | 0 → 110 | 0 | 0 | 0 | 0 → 1 | 0 | 0 → 159 |
| excalidraw | 0 | 0 | 2862 | 702 | 5 → 0 | 25 | 8 | 20 | 0 | 0 | 7798 | 0 | 31 |
| fat_free_crm | 18 → 0 | 0 → 7 | 0 → 2265 | 0 → 154 | 107 → 33 | 0 → 97 | 0 → 29 | 0 | 0 | 0 | 0 | 0 | 0 → 209 |
| forem | 0 | 55 | 901 → 895 | 1119 → 1106 | 221 → 17 | 64 → 20 | 11 → 2 | 4 | 4 → 0 | 40 → 0 | 4 → 2 | 0 | 1655 → 1654 |
| formatjs | 0 | 0 | 1907 | 2 | 206 → 137 | 8 | 11 → 2 | 1 | 24 | 1 | 0 | 0 | 242 |
| formbricks | 0 | 0 | 72 | 0 | 2 → 1 | 0 | 553 → 4 | 14 | 319 | 1 | 0 | 0 | 248 |
| halo | 0 | 0 | 0 | 0 | 0 | 2 | 6 → 0 | 0 | 0 | 0 | 0 | 0 | 9 |
| homarr | 0 | 1 | 0 | 0 | 0 | 126 | 143 → 102 | 9 | 572 | 0 | 46659 | 0 | 420 |
| hoppscotch | 0 | 0 | 45214 | 342 | 27 | 178 | 156 → 123 | 3 | 0 | 0 | 0 | 0 | 5987 |
| immich | 0 | 0 | 72458 | 114 | 1 | 60 | 128 → 64 | 5 → 0 | 1661 | 7 | 1 | 0 | 115 |
| infisical | 0 | 0 | 279 | 0 | 0 | 174 → 161 | 4 | 4 | 0 | 0 | 1 | 0 | 17 |
| jellyfin-web | 0 | 0 | 75616 | 0 | 0 | 0 | 55 | 35 | 0 | 2 | 0 | 0 | 165 |
| js-lingui | 0 | 0 | 2 → 4 | 4 | 88 → 22 | 0 | 7 → 0 | 4 → 0 | 6 → 5 | 4 | 63 → 30 | 0 | 0 |
| lobe-chat | 0 | 0 | 31466 | 1813 | 87 → 67 | 41 | 592 → 607 | 47 | 1189 → 1157 | 90 → 0 | 41 → 6 | 0 | 1293 |
| lobsters | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 1 | 0 | 0 |
| loomio | 0 | 17 | 1304 → 1388 | 3493 | 393 → 8 | 16 → 13 | 42 → 22 | 138 | 0 | 0 | 50 → 4 | 0 | 1139 |
| mastodon | 0 | 0 | 163878 → 163867 | 1686 → 0 | 154 → 0 | 46 → 0 | 469 → 117 | 76 → 72 | 1090 | 11 → 8 | 10 → 6 | 0 | 636 |
| misskey | crash → 0 | crash → 0 | crash → 61092 | crash → 6 | crash → 10 | crash → 33 | crash → 26 | crash → 7 | crash → 0 | crash → 2 | crash → 19 | crash → 0 | crash → 239 |
| next-intl | 0 | 0 | 0 | 0 | 268 → 9 | 0 | 0 | 0 | 0 | 0 | 2 | 0 | 12 |
| open-webui | 0 | 0 | 0 | 0 | 8 → 0 | 160 → 71 | 107 → 0 | 0 | 435 | 192 → 0 | 0 | 831 → 0 | 4212 → 4213 |
| opencollective-frontend | 0 | 0 | 0 | 0 | 0 | 0 | 68 → 51 | 17 → 8 | 1227 | 1 | 0 | 1 → 0 | 46386 |
| openstreetmap-website | 0 | 0 | 86216 → 86678 | 1746 → 82 | 87 → 41 | 461 → 3 | 632 → 102 | 0 | 0 | 6 → 0 | 79 → 80 | 0 | 958 → 959 |
| outline | 0 | 0 | 550 | 200 | 0 | 317 → 5 | 2 | 6 | 0 | 1 → 0 | 0 | 299 → 0 | 6663 |
| plane | 0 | 0 | 0 | 0 | 0 | 1 | 0 | 0 | 71 | 0 | 0 | 0 | 214 |
| publify | 0 | 0 | 0 | 9 → 0 | 4 → 0 | 0 | 0 → 2 | 0 | 0 | 0 | 0 | 0 | 89 → 84 |
| redmine | 40 → 0 | 12 → 63 | 11 → 438 | 45 → 330 | 44 → 31 | 1218 → 324 | 39 → 131 | 1 → 9 | 0 | 0 | 33 → 26 | 0 | 638 → 13710 |
| social-app | 0 | 0 | 13208 | 2912 | 0 | 5 → 0 | 8172 → 6 | 2804 → 6 | 661 → 1235 | 0 | 93948 → 87230 | 2 → 0 | 34 → 118 |
| solidus | 7 → 0 | 18 → 38 | 949 → 1506 | 3886 → 5540 | 340 → 33 | 8 → 0 | 101 → 6 | 0 | 0 | 0 | 10991 → 3841 | 0 | 390 → 519 |
| typebot.io | 0 | 0 | 1997 | 12 | 2 | 11 | 4 | 0 | 0 | 0 | 0 | 0 | 45 |
| umami | 0 | 0 | 265 | 22256 | 0 | 167 | 13 → 0 | 39 | 48 | 0 | 0 | 0 | 383 |
| vue-vben-admin | 0 | 0 | 0 | 4 | 2 | 5 | 0 | 0 | 0 | 0 | 0 | 0 | 5 |
| zulip | 0 | 0 | 0 | 0 | 11 → 0 | 2130 → 204 | 2702 → 770 | 1664 → 66 | 285 | 109 → 51 | 102812 → 80702 | 562 → 0 | 527 |

Where a number rose, the new findings were sampled, not all read; the ones read are right and were hidden before. The main causes: files that could not be parsed (redmine, solidus, fat_free_crm), misskey (crashed), solidus `es-MX.yml` (keys given twice), chatwoot (`ur.yml` and `ur_IN.yml` give the same keys).

### i18n: writing (`rasp i18n translate --apply`)

The whole YAML or JSON file used to be written again, without its comments, with other quotes, and with words such as `on`, `no` or `12:30` unquoted. Now each entry is written in place.

| Project, locale | Existing lines changed before | After |
|---|---|---|
| openstreetmap-website fr | 819 | 0 |
| forem fr | 398 | 27 in the first round, all of them the values that were replaced; 3 in the last run |
| loomio ca | not measured | 9, all of them replaced values |
| solidus de, excalidraw de-DE | not measured | 0 |

Also run with the new writer: elk, redmine, diaspora, mastodon, chatwoot, misskey, directus. Up to 4 lines per project changed; the ones looked at were replaced values. zulip (gettext) has 85 changed lines, which were not looked into one by one.

### schema: verdicts

| Set | Before | After |
|---|---|---|
| SchemaStore test files (4,575) | 74 valid files refused, 6 invalid files passed, 3 parse errors, 3 schemas not loaded | equal to ajv, except 7 empty YAML files (SchemaStore expects them to fail, and rasp fails them), 1 file with a BOM after its first line, and 28 files whose remote schema neither tool could load offline |
| CycloneDX 1.2 to 1.7, normal and strict, and vega-lite specs, valid and spoiled (1,526) | not measured; vega-lite's published schema did not load | all equal to ajv |
| JSON or YAML files of the projects with a catalog schema, findings of rasp checked with ajv | not measured | 120 of 130 files equal; 1 differed and is fixed; 9 could not be judged by the script (its js-yaml or its schema copy failed) |
| JSON-Schema-Test-Suite (9,028) | see "Known differences" | 8,099 cases where suite, ajv and rasp agree |

SchemaStore, CycloneDX and vega-lite were measured with the last schema change; the test suite before the last two schema commits (star in the catalog, regex). The projects' own files say only whether the findings of rasp are right, not whether one is missing.

### env: values compared with dotenv

| Set | Before | After |
|---|---|---|
| 126 env files, 2,249 variables | 2,241 equal | 2,249 equal |

Five `.envrc` files are shell scripts and give 9 syntax errors.

## Faults and fixes

One commit each. Each has a test, except number 35, which main's own test covers. With the binary from before the work, all tests that were in the new test files at that time (34 for i18n, 11 for schema and env) failed. Three tests came later and were not run without their fix: star of the catalog, regex, YAML list of maps. The faults behind them were seen on real projects first. The test of #1007 failed here before `1c808b879`.

1. `d3a2af71e` i18n: read a component whose scripts hold other letters
2. `d09b1fe1b` i18n: read a YAML catalog that has tags
3. `84fc8a2b8` i18n: give a YAML mapping the keys of its merge key
4. `424fdb51c` i18n: file a Rails catalog under the locale its root names
5. `b006e6122` i18n: read the last of two equal keys, as the loaders do
6. `4c330e6a7` i18n: find no keys inside a quoted YAML text over several lines
7. `f36b32bf3` i18n: keep the base language as source beside a small regional file
8. `b83e7571c` i18n: compare gettext catalogs with the template beside them
9. `451e7e6ce` i18n: read each message with the syntax of its own framework
10. `27c0da073` i18n: count a placeholder in a plural branch once
11. `9bf08a31a` i18n: ask a Rails catalog for the plural forms of its language
12. `363038479` i18n: accept a sentence with dots as a key
13. `08a7a401d` i18n: read an empty source text as its id or as empty on purpose
14. `3cd32cf0c` i18n: report undefined keys only from files that read the catalog
15. `275da2371` i18n: read a key that is joined from parts as a prefix
16. `614bb2f11` i18n: use every form of a key that has a context or a count
17. `c93a45662` i18n: read Ruby calls in every form and know the keys Rails reads
18. `abb01d03f` i18n: read keys in Vue attributes that hold an expression
19. `c2230215f` i18n: use the key that a sentence in a constant names
20. `1b1866fb4` i18n: use the keys that the children of Trans give
21. `99bb2b265` i18n: write into JSON and YAML catalogs without changing the rest
22. `7f42f0b68` i18n: write a new gettext entry with the ids of the source
23. `c39aae561` i18n: write valid Android strings, plurals and arrays
24. `c69110138` i18n: keep the blank lines of a .strings file
25. `5f0836a12` schema: read YAML merge keys and tags as other tools do
26. `24565517d` schema: name the line of the list item that a finding is about
27. `f00a3814c` schema: follow only the $schema key at the top of a file
28. `bfbea6c94` schema: accept a schema that asks for the $schema key
29. `3d1f892af` schema: check the keywords beside a $ref, as ajv does
30. `2b73b3a6d` schema: take contentMediaType and contentEncoding as notes
31. `a4c4c5ae2` env: read quotes, comments and colons as dotenv does
32. `3190b72d4` env: check a value after its references are replaced
33. `e2003bf94` schema: keep a star of the catalog inside one folder
34. `13fb04770` schema: accept a regex that a script accepts
35. `1c808b879` i18n: warn for one configured locale without a file, refuse when none has one
36. `83b710a54` i18n: write into the maps of a YAML list in place

Two commits after these, `3618d251f` and `ecd3c09c4`, repair no fault that a user sees. They take back work that the commits above had added to `i18n check` and `env check` (see "Checks"), and have no test of their own.

`bd8a4c501` only adapts the new tests to the stricter lints of main and adds three sentences to the pages of i18n and env.

Changed expectations in older tests: some unit tests in `src/i18n` got the new arguments of the functions they call, and one assertion in `write.rs` (JSON wrapped in its locale, on one line) now expects the entry on that same line, because the file keeps its form.

## Decisions

- **A configured locale without a file.** `options-honest` refuses it (exit 2), #1007 on main warns and goes on. Both tests hold now: `rasp i18n check` warns when at least one configured locale has a file and refuses when none has one. Every other command still refuses.
- **Keywords beside `$ref` in drafts 4 to 7.** The specification ignores them, ajv reads them. The task asks for the verdict of ajv, so rasp reads them.
- **`contentMediaType` and `contentEncoding`** are notes in every draft, as in ajv.
- **A key that a file gives twice** is still reported at its first line; its value is now the last one, as every loader reads it.
- **Undefined keys** are not reported from tests, specs and stories, nor from vendored and minified files.

## Known differences

i18n:

- Keys that a gem brings along (devise, doorkeeper, administrate, kaminari) are reported as undefined, as i18n-tasks does.
- Lazy Rails keys inside a `render layout:` block (openstreetmap-website), the YAML files beside ViewComponents and Handlebars block helpers are not resolved.
- Lists of data that no code names (languages of umami, `mantine-react-table` in homarr) are reported as unused.
- CLDR asks for `many` in Spanish, French, Italian and Portuguese; many projects leave it out, and rasp reports it.
- A regional locale is compared as a whole; a key that it leaves to its base language is reported as missing.
- A function of the project itself has to be named in `[i18n.usage] functions`.
- A YAML or JSON file with a form that cannot be edited in place (such as a flow mapping in YAML) is still written again as a whole, and then loses its comments.

schema, against ajv, all in the JSON-Schema-Test-Suite:

- 312 values are refused by the suite and rasp and passed by ajv, and 123 are passed by the suite and rasp and refused by ajv: formats (`hostname`, `iri`, `uri`, `email`, `date-time`), `unevaluatedItems`, `unevaluatedProperties`, `$dynamicRef`, big numbers and keys named like members of every script object. rasp was left with the suite.
- In 368 cases ajv and rasp agree against the suite, mostly formats that the suite calls a note only, and keywords beside `$ref`.
- 9 valid values are refused only by rasp: `hostname` with a mixed-case `XN--` prefix, `iri` and `iri-reference`. This is in the library.
- 63 cases need a schema from `localhost:1234`, which was not served; in 54 more ajv itself could not read the schema, and rasp agreed with the suite in all of them.
- `format: regex` refuses `\A`, `\8` and `(?!a)*`, which ajv accepts.
- A YAML tag that rasp does not know is dropped and its value is checked; js-yaml refuses the file.

env:

- `KEY=abc#def` keeps the `#def`, as docker compose and python-dotenv do; dotenv cuts it.
- `"a\tb"` becomes a tab.

## For others

- **`--no-default-features` does not compile on main**: `cargo check --no-default-features` says "cannot find function `byte_range` in module `python`" (`src/cli.rs`, the lean module is `src/python_lean.rs`). The announced repair was not on main yet (still so at `ca7944cbe`).
- **#1007 and options-honest contradict each other** on a configured locale without a file, see "Decisions". Whoever lands options-honest without this branch meets the failing test `a_configured_locale_without_a_file_is_named` in `tests/i18n.rs`.

## Checks

All on Linux, on the merged tree with #1017, unless noted.

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: clean.
- Windows and macOS: plain `cargo check --all-targets --target x86_64-pc-windows-msvc` stops here in the build script of `psm`, which needs the Microsoft assembler. `scripts/clippy-elsewhere.py`, which CI uses for this, is clean for both systems.
- `cargo test --workspace --no-fail-fast`: 9,114 passed, 0 failed, 13 ignored. The tools for the tests that failed without them were put in place in the versions of `.github/actions/parity-tools`: ripgrep, ruff, oxlint, knip, vulture, prettier and its plugins. The versions of the other tools there were not compared.
- As a user that is not root: the tests of `tests/honest_files.rs` and 12 more files that take permissions away pass on the final build. 12 further files were run so before #1017 and the two commits about speed; all passed except two tests in `rust_unchecked.rs`, which need a download and root's Rust toolchain and could not work for that user.
- The four new test files, 30 times each in 12 processes at once on 4 cores, three copies of each file: 360 of 360 runs pass.
- `scripts/bench.py count` against main (#1007), built as in the job "No command gets slower", before #1017 was merged: no command more than 0.1% up, binary 1.0% larger.
- That script does not measure the commands of this area, so they were counted with valgrind on a made project (3 catalogs of 2,000 messages, 100 components, 100 data files, 300 variables): `i18n check` +2.2%, `schema validate` -5.4%, `env check` +0.1%. Before `3618d251f` and `ecd3c09c4` it was +7% for `i18n check` and nearly three times as much for `env check`.

## Not tried

- Remote schemas over the network; everything ran with `--offline` and a filled cache.
- The tests on macOS and Windows themselves; only the lints were run for both.
- Machine translation agents; `translate` was only used with `--print-prompt` and `--apply`.

FIX READY b22057c16606fc0051b7dd9f81561be29b86f086
