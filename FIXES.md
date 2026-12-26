# PHP against mago 1.66.3 on 69 public projects

Base: `train-ci-parts` (c1f7ce467). Merged later: `train-ci-parts` at 4773365a8 and `land-59` at 561e3a780. `main` did not hold #982 yet.

rasp was compared with the official mago 1.66.3 (the pinned build, checksum equal to the one in `src/tools/php.rs`), with the configuration of each project. Where a project has no mago config, mago got the PHP version that rasp takes from the root `composer.json`.

## Faults and fixes

One commit each. Every test named here failed with the binary of the base and passes now.

| Fault                                                                                                                                                      | What a user saw                                                                                                                                                                                                                                | Fix                                                               | Test                                                          |
| ---------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------- | ------------------------------------------------------------- |
| `rasp lint` and `lint --fix` ignored a mago config above a package that has its own `composer.json`, and nested configs with another name than `mago.toml` | tempestphp/tempest-framework: 2,696 findings where mago has 17, and `--fix` changed 42 files against the config                                                                                                                                | The nearest mago config decides, then the nearest `composer.json` | `lint_reads_the_mago_config_above_a_package`                  |
| `lint --fix` changed what a program does or deleted comments                                                                                               | `if ($x) $a = $a;` lost its body, so the next statement became the body. `__construct(readonly int $x)` in a readonly class lost the property. Merged `isset` calls lost the comments between them. Shown with small files; no project was hit | These fixes are left out where they are not safe                  | `a_fix_that_can_change_what_the_program_does_is_not_applied`  |
| `lint --fix` wrote `[]` in projects that allow PHP 5.3                                                                                                     | composer/semver (17 files) and picocms/Pico (4 files) no longer parse on PHP 5.3                                                                                                                                                               | `array-style` is not applied below PHP 5.4                        | `arrays_stay_long_where_php_reads_no_short_ones`              |
| `rasp fmt` wrote the constant `SELF` as `self`                                                                                                             | `index.php` of bcit-ci/CodeIgniter stops with an undefined constant. mago does the same                                                                                                                                                        | The case of a constant named `SELF` or `PARENT` is kept           | `a_constant_named_self_keeps_its_name`                        |
| `rasp fmt` added a line break after the last text of a template                                                                                            | PHP prints it. 61 files in 8 projects; 11 View tests of CakePHP failed after `fmt`. mago does the same                                                                                                                                         | No line break is added there                                      | `unusual_files_keep_their_text`                               |
| `lint --fix` removed an import that only the page of a Blade template uses                                                                                 | laravel/breeze, `update-profile-information-form.blade.php`: `instanceof MustVerifyEmail` is then false without a word                                                                                                                         | `no-redundant-use` is not applied in `*.blade.php`                | `an_import_that_only_the_page_of_a_blade_template_uses_stays` |

A last commit adds one sentence to `DIVERGENCES.md`: lint leaves out findings about the syntax of a newer PHP. That was so before, but not written down.

## Projects

Commands: `rasp fmt .` and `rasp lint .`, against `mago fmt` and `mago lint` over the PHP files that git tracks. "Before" is the base, "after" is this branch. The two format columns show the base. This branch differs from it only in the 61 files with an open last line and in `index.php` of CodeIgniter.

| Project                              | Commit                                     | PHP files | changed by `fmt` |        not equal to mago | findings of mago | rasp before | rasp after |
| ------------------------------------ | ------------------------------------------ | --------: | ---------------: | -----------------------: | ---------------: | ----------: | ---------: |
| adminerevo/adminerevo                | `d11a2e87cc0da5e631d442c4b59819f92117a733` |       168 |              168 |                        2 |             5544 |        5544 |       5544 |
| amphp/amp                            | `73c38b323ff8d790abf0f76c56fcc892bda4111a` |        43 |               42 |                        0 |              114 |         114 |        114 |
| Automattic/_s                        | `a783f9786c5474b9fe62babeb63eefc7763ac658` |        22 |               22 |                        1 |               91 |          91 |         91 |
| awesomemotive/easy-digital-downloads | `7fb4ce3a47757101e8d49c8533e1be0330d66e37` |      4021 |             3992 |                      158 |            62715 | not counted |      61204 |
| azjezz/psl                           | `4db9868970620c76e890ddfab7988a7a3efa28b4` |      3605 |              637 |                        0 |             5940 | not counted |       5940 |
| bcit-ci/CodeIgniter                  | `3658d731eaabe6117298a105ffb5b9dd59e190ce` |       282 |              281 |                        6 |             7777 |        7772 |       7772 |
| bobthecow/psysh                      | `111c530b15f68e789806765b44a2ae2630ca9e57` |       688 |              422 |                        0 |             3382 |        3358 |       3358 |
| briannesbitt/Carbon                  | `05dde16e4a413e72ac500454b4890fb5e4c27057` |      2022 |             1026 |                        0 |             3527 |        3527 |       3527 |
| brick/math                           | `07741d2dadda938a69fb89f21fd8dc187178bb4b` |        37 |               20 |                        1 |              389 |         389 |        389 |
| cakephp/cakephp                      | `f932e50413875a6d4ccd1ddd990ed4140057a19d` |      1740 |             1674 |                        8 |             9944 |        9944 |       9944 |
| codeigniter4/CodeIgniter4            | `ae4a23e6093f0384f265f2af3b60635e07563f22` |      1296 |              870 |                       82 |             6553 |        5907 |       5907 |
| composer/composer                    | `d188823570c1b64623d06a411133076d1ddf38d1` |       657 |              577 |                       21 |             4647 |        4309 |       4309 |
| composer/semver                      | `029b293af9e68ad9b1f362e523de2787f6ee4d11` |        23 |               16 |                        0 |             1647 |        1647 |       1647 |
| doctrine/lexer                       | `03d378b5a25b3ee5f3afbf6a54cf9531ea9406a9` |         8 |                3 |                        0 |               35 |          35 |         35 |
| doctrine/orm                         | `2153ccb10d3891fb2d8c25fab5c625b7621717bb` |      1531 |             1190 |                        0 |             4058 |        4050 |       4050 |
| drupal/core-utility                  | `cb4c7e78c14a0cf3b88b5e9796ab35acc8cfcf11` |        30 |               30 |                        0 |              382 |         382 |        382 |
| elementor/hello-theme                | `6686398615105951eb57378f258592d9333e232e` |        41 |               41 |                        0 |              475 |         475 |        475 |
| erusev/parsedown                     | `4e433a8d57078645b55d21fd12c887d3ba6ca01e` |         6 |                5 |                        0 |              484 |         484 |        484 |
| filamentphp/demo                     | `0ae999b6d0c4244d8299c1e5d4ff447a1398e4f7` |       346 |              259 |                        1 |             1214 |        1214 |       1214 |
| FreshRSS/FreshRSS                    | `f90b58eb95599445acd8388db477991344504760` |       681 |              666 |                        1 |            18501 |       18501 |      18501 |
| getgrav/grav                         | `91d22f05fe45f2728dc819640dbb826dd665e690` |       957 |              736 |                        1 |             9245 |        9245 |       9245 |
| guzzle/guzzle                        | `dfbaf6b379273eb0be1f22ca8357774ebb6eb5a7` |       154 |              114 |                        0 |             1636 | not counted |       1259 |
| joomla/joomla-cms                    | `394c836acc89ccc70b47d1beaa9eeb7e8e0b96da` |      3314 |             3296 |                       46 |            21538 |       21538 |      21538 |
| laravel/breeze                       | `5d77b78aef4f1cf2243bbab9d7bb088d86a9b7ce` |       160 |               88 |                        0 |              305 |         305 |        305 |
| laravel/framework                    | `140cabc12ca4dacf61c87e63390694dafa89ff8f` |      3232 |             2162 |                       19 |            25221 |       25212 |      25212 |
| laravel/laravel                      | `a61022aaf79c999f26d5e3054ec5cd59d7cce6a2` |        27 |               17 |                        0 |              170 |         170 |        170 |
| laravel/pint                         | `62a356ffd3003b17878afd12e76527d1912815aa` |       340 |              122 |                        2 |              659 |         659 |        659 |
| livewire/livewire                    | `46705cf7725d3c19b2154653a868d128d4e0fa43` |       825 |              565 |                        4 |             3917 |        3917 |       3917 |
| matomo-org/device-detector           | `992a4eb74e5b5319f6c5209d32112fb3b9c0237c` |        70 |               27 |                        0 |              207 |         183 |        183 |
| nette/latte                          | `c969a0bf5fac42760524df7b83e9ff225cda23c8` |       255 |              194 |                        0 |             2494 |        2494 |       2494 |
| nette/utils                          | `a3f9e75b5f669d6fa509343d14b450a66212c7a6` |        49 |               48 |                        0 |              726 |         726 |        726 |
| nikic/FastRoute                      | `7bf572c21c879f53a70c8d53cc8f9b41e2b0b423` |        47 |               47 |                        0 |               52 |          52 |         52 |
| nikic/PHP-Parser                     | `de4244d3d60edae5f385335541c455da9335fefd` |       342 |              342 |                        0 |             2705 |        2704 |       2704 |
| pestphp/pest                         | `698d5be5639a06f10784fca64128ca00afe9cd42` |       789 |              503 |                        1 |             3045 |        3045 |       3045 |
| PHP-CS-Fixer/PHP-CS-Fixer            | `2616a4119359c2499b78ba824a33166d5583593c` |      1504 |              899 | mago overflows its stack |          not run |     not run |    not run |
| phpmailer/phpmailer                  | `c761bdd05888f919d5ff5efc77d0323a192ca7ad` |       155 |              119 |                        0 |              399 |         399 |        399 |
| phpmyadmin/phpmyadmin                | `29b8e48da06a6416fb97a894f1f12c96d8178987` |      1256 |             1059 |                        2 |             6421 |        6421 |       6421 |
| phpstan/phpdoc-parser                | `1828a1da28608bac8db534397b886ff610fd4e10` |       136 |              136 |                        0 |              331 |         311 |        311 |
| picocms/Pico                         | `5e8e0a03f4a14d4f70a109e8f5d905fbbad897f6` |         6 |                6 |                        0 |              312 |         312 |        312 |
| ramsey/uuid                          | `cfd1768f056b9dc42dc5f4756de4d9feef885cea` |       194 |              118 |                        0 |              701 |         701 |        701 |
| reactphp/event-loop                  | `bcc0ed9ac093273fa45caa0a8fed8689748c901f` |        47 |               29 |                        0 |              223 |         223 |        223 |
| roots/sage                           | `225c7991b13038803e447f42497cb4978cc8396d` |        27 |                4 |                        0 |               41 |          41 |         41 |
| roundcube/roundcubemail              | `59c64c800f4ffa1b979cd5106f34985d076320f9` |       561 |              387 |                        2 |            12619 |       12617 |      12617 |
| sebastianbergmann/phpunit            | `6041e0fbf502af2db4fa5c09779cb2a0b8e28d86` |      6605 |             4486 |                     1644 |            29805 |        5436 |       5436 |
| Seldaek/monolog                      | `b68d165f6e9fe355967ea5d59da48cb0985b25bd` |       230 |              230 |                        0 |             1192 |        1192 |       1192 |
| slimphp/Slim                         | `ac00f5b242be32668e39e11c72cf301b97bec331` |       125 |               59 |                        0 |              363 |         335 |        335 |
| smarty-php/smarty                    | `9ec3f10379582ca3623859c64f99ff978a49fa96` |       379 |              370 |                        0 |             5164 |        5152 |       5152 |
| spatie/laravel-permission            | `db611cce43cef7df427b80d0b6b42285cb9d4bbf` |       110 |               58 |                        0 |              413 |         413 |        413 |
| symfony/console                      | `eb4702f0b13c265ed0af561c94881057b74090a4` |       403 |              298 |                        0 |             2238 |        2238 |       2238 |
| symfony/demo                         | `2057831c670e25acfd093d3bf07ed4646f0f37fd` |        51 |               39 |                        0 |               98 |          98 |         98 |
| symfony/http-foundation              | `5eb85e1b0462cfae69a4c401df548f6cba5417d7` |       229 |              178 |                        0 |             1389 |        1389 |       1389 |
| symfony/polyfill                     | `a195e2d577c5639084e115d8d7b556654e7fc2e4` |       349 |              239 |                       60 |             2697 |        2222 |       2222 |
| symfony/twig-bridge                  | `b8c1634828e59fda7b75e0aff344dcb30be20167` |       132 |              114 |                        0 |              478 |         478 |        478 |
| tempestphp/tempest-framework         | `54b2aa8a9bf4d3cc9b555945f333da0ff4b263ee` |      2829 |               22 |                        0 |               17 |        2696 |         17 |
| thephpleague/commonmark              | `e2a3df68b1ab87afda1929016432f63f9c429809` |       514 |              323 |                        0 |              614 |         499 |        499 |
| thephpleague/csv                     | `6d7193569ee9945455e97787c53225098e2b4907` |       177 |              152 |                        0 |              698 |         698 |        698 |
| thephpleague/flysystem               | `53fd5d4aa1946d00b12406ad21743146b952aa79` |       196 |              131 |                        1 |              724 |         729 |        729 |
| thephpleague/plates                  | `ba16152fed0f667a0ca2f1f0c5090f71c11cb0e7` |        35 |               22 |                        0 |              151 |         151 |        151 |
| twigphp/Twig                         | `141d3d9cddb936e4fc744ac2f73c5aa948c55d8e` |       485 |              340 |                        0 |             2550 |        2550 |       2550 |
| vlucas/phpdotenv                     | `ba37876e98122ca15151247ce1187d20ee8bf4e0` |        54 |               24 |                        0 |              105 |         105 |        105 |
| webmozarts/assert                    | `b0d359fa709f74e89a1bd1e83c502aed6209f4eb` |       230 |               14 |                        0 |             1071 |        1071 |       1071 |
| woocommerce/action-scheduler         | `67fb3c3630fe20b427eb12d8589f14fde8254832` |       150 |              145 |                        0 |             2588 |        2585 |       2585 |
| WordPress/classic-editor             | `bb8d0cc7bfafa7458d90503c44e3c7723cb7324c` |         1 |                1 |                        0 |              304 |         304 |        304 |
| WordPress/performance                | `9d53322d201b79c49f317c733e956112791120a1` |       247 |              240 |                        8 |             5049 |        5015 |       5015 |
| WordPress/twentytwentyfour           | `a38224418bd1c0428567b6d988c737e8116eb46c` |        57 |               57 |                        0 |                7 |           7 |          7 |
| WordPress/two-factor                 | `df3e9fda247a539722a32ad58c835f664d027537` |        32 |               32 |                        0 |             1105 |        1105 |       1105 |
| wp-cli/wp-cli                        | `257f5ccd868e86392153a03d2a466473ba0beb7b` |       209 |              205 |                        2 |             2234 |        2080 |       2080 |
| yiisoft/yii2                         | `c14bc870d42f882a4b34ff3620b138f33a4d1176` |      1110 |              682 |                        0 |             7583 |        7474 |       7474 |
| Yoast/PHPUnit-Polyfills              | `6e1fd705e4c12a9c2eb2a5fab22bd0ff6aeff55a` |       127 |              115 |                        0 |              456 |         213 |        213 |

mago's extra findings, all accounted for:

- "only available in PHP x": rasp leaves these out on purpose (Yoast/PHPUnit-Polyfills 243, guzzle 377, commonmark 115, yii2 109 and others).
- Files in folders that rasp leaves out by default, such as `vendor`, `third-party` or `ThirdParty`, and files that `.gitignore` names (phpunit 24,369, easy-digital-downloads 1,511, CodeIgniter4 646, composer 338).
- symfony/polyfill and thephpleague/flysystem: packages with a `composer.json` of their own get their own PHP version, so both sides differ. Files that are not UTF-8 are skipped, and rasp says so.

What makes the format differ from mago: the folders above, the PHP version of a nested `composer.json`, no comma after the argument of `exit` for older PHP, empty files, files that are not UTF-8, and code that mago lays out differently on its second run (rasp prints the settled result). One file, `plugins/speculation-rules/settings.php` of WordPress/performance, comes out broken from mago; rasp leaves it as it was.

For PHP-CS-Fixer the official mago overflows its stack, so there was no comparison file by file, and lint was not run. rasp formatted it in 338 s. Three test files with about 64,000 tokens each take most of that. rocketgeek/simple-custom-post-order and mustache/mustache.php could not be cloned.

Meaning was checked in two ways: the syntax tree printed by PHP-Parser before and after, and the opcodes of PHP 8.3 before and after. After `fmt` the trees differ only in CodeIgniter's `SELF`, apart from equal forms (brackets around `&&`, the comma at the end of a `list`, a final `?>`). After `lint --fix`, the output of all projects but PHP-CS-Fixer was compared after merged `isset` calls, imports and nullable types were made equal: no change of meaning. Removed imports were searched separately for other uses in the file, which found the Blade template. Not every difference in the opcodes was read one by one.

## Tests of the projects

Before, after `rasp fmt`, and after `rasp lint --fix`, with this branch (without the Blade fix, which came later).

| Project                     | Before          | After fmt                                                             | After fix                                              |
| --------------------------- | --------------- | --------------------------------------------------------------------- | ------------------------------------------------------ |
| composer/semver             | 2,318 pass      | same                                                                  | same                                                   |
| cakephp/cakephp, View tests | 1,032 pass      | same (11 failed with the base)                                        | same                                                   |
| nikic/PHP-Parser            | 1,945 pass      | same                                                                  | same                                                   |
| vlucas/phpdotenv            | 288 pass        | same                                                                  | same                                                   |
| phpstan/phpdoc-parser       | 1,866 pass      | same                                                                  | same                                                   |
| slimphp/Slim                | 482 pass        | same                                                                  | same                                                   |
| nikic/FastRoute             | 367 pass        | same                                                                  | same                                                   |
| ramsey/uuid                 | 2,299 pass      | same                                                                  | same                                                   |
| brick/math                  | 718 pass        | same                                                                  | same                                                   |
| nette/utils                 | 1 of 213 fails  | 2 fail: the new one reads the order of the imports, which `fmt` sorts | 3 fail: the new ones read unused imports by reflection |
| Seldaek/monolog             | 2 of 1,401 fail | 12 fail: the new ones that were read compare fixed line distances     | the same 12                                            |
| twigphp/Twig                | 2 of 3,134 fail | 5 fail; the same 2 when only PHP files are changed                    | as after fmt                                           |
| thephpleague/commonmark     | 6,912 pass      | 125 fail; all pass when only PHP files are changed                    | as after fmt                                           |
| erusev/parsedown            | 68 pass         | 64 fail; all pass when only PHP files are changed                     | as after fmt                                           |

thephpleague/csv needs PHP 8.4, which was not there. webmozarts/assert brings no phpunit.

## Known differences and limits

- The lint finding itself, "unused import" in a Blade template, is still reported, as mago does. Only the fix is left out.
- `fmt` refuses a file when the output of mago has another meaning, for example with `($a ?? $b) ?? $c` or `- -$a`.
- Blank lines at the end of a file, after a final `?>` or text, are still trimmed.
- With `version = "2"` in a mago config, lint passes on only the line of mago that it refuses to run.
- An import or a line number that a program reads by reflection changes with `lint --fix` and `fmt`, as with mago.

## For others

- `rasp fmt .` also formats Markdown and HTML files that are test data: `cd commonmark && rasp fmt . && vendor/bin/phpunit` (125 failures), the same for parsedown (64) and Twig (3).
- Seen in passing and not looked into: `rasp fmt .` could not read `designs/*` CSS files of adminerevo/adminerevo and `docs.css` of FreshRSS/FreshRSS, and could not load `.prettierrc.js` of WordPress/performance without its module.

## Merges

`train-ci-parts` at 4773365a8 and `land-59` at 561e3a780 are merged. They conflict with each other in four files outside the PHP area, because both changed the same code. **Please look at the merge commit d481b4313:**

- `crates/rasp-write/src/free.rs` and `crates/rasp-oxlint/src/walk.rs`: the version of `train-ci-parts` stays. Both keep waits for a free file from adding up; this one also names the folder that could not be read.
- `src/process_tree.rs`: `kill_group` keeps the check for a child (`train-ci-parts`) and the repeated attempts on macOS (`land-59`). The macOS part could not be run here.
- `site/src/data/guides/check.ts`: the text names the fields of both.

`land-59` was removed from the remote later; `land-64` contains it and `train-ci-parts`. It has the same `walk.rs`, and slightly other versions of the other three files. Where they conflict with this branch, take those of `land-64`: this branch has no changes of its own there.

One test had to follow a fix: `tests/fmt_php_batches.rs` expects that `fmt` changes each of its sample files, and its page without a last line break needed only that line break. The page now holds `<?=$a?>`, which `fmt` lays out. The assertions are the same.

## Checks

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings` pass.
- `cargo check --all-targets --target x86_64-pc-windows-msvc` passes on the pushed commit. The container has no Windows headers, so a stand-in for the C compiler wrote empty objects. The Rust code is checked, the C code is not.
- Each new or extended test ran 30 times with 10 processes on 4 cores, before and after the merge of `land-59`: 180 of 180 pass both times.
- As a user that is not root: `honest_files` (26), `fmt_unchecked` (23), `scoped_files` (5), `java_closed_files` (4), `ci_linters` (19) after the merge of `land-59`; `hostile_trees` (4), `daemon` (31), `ruby_built_in` (50) and the tests of `sql_dialects` and `watch` that take a permission away, before it. All pass.
- Instructions, `scripts/bench.py count --limit 3`, the six fixes against `train-ci-parts` at f0d11bc57: no command changes by more than 0.5 percent.
- `cargo test --workspace --no-fail-fast` on the pushed commit: 8,955 pass, 1 fails, 13 are ignored. mago, ruff, oxlint, prettier, knip, vulture and ripgrep were there in the versions that `parity-tools` names; some tests of tools that are not installed here pass without checking anything. The one failure is `sorting_threads_and_stdin` in `grep_parity`: the static `rg` 16.0.0 says that it cannot read creation times in this container. The rasp of the base prints the same as this branch there.

## What could not be tried

- macOS and Windows.
- Other PHP versions than 8.3 for running projects. PHP 5.3 was not there, so the fault with `[]` rests on the grammar of that version.

FIX READY bc68e9da80087ee3716209801fcf6bc413e7cf2c
