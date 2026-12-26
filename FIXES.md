# RBY: Ruby on public projects

rasp on 92 public Ruby projects (gems, Rails applications, scripts) against RuboCop 1.93.0 with rubocop-ast 1.54.0, parser 3.3.14.0, prism 1.9.0 and rubocop-performance 1.27.0, each with the configuration of the project. For 80 of them RuboCop gives a result to compare: 81,527 files with 391,080 findings of the cops that are built into rasp. RuboCop refuses the other 12; rasp names a reason for each of them too and does not pass.

The result is close to the same. Seven faults were found and fixed. The largest: a project in a folder below, with a `Gemfile` and a `.rubocop.yml` of its own, had the `Exclude` and `Include` of its cops ignored when rasp ran from above.

## Faults and fixes

1. **The `Exclude` and `Include` of a cop in a project below were ignored.** `rasp lint` at the top of SeleniumHQ/selenium reported 72 findings that `cd rb && rubocop` does not; opentelemetry-ruby had about 300 and sorbet about 650. `rasp lint --fix` also changed files that the project leaves out, and an `Include` hid findings without a word. Paths of files are now taken from the folder that rasp starts from, and the patterns from the folder of the configuration. Test: `the_paths_of_a_cop_count_from_the_folder_of_a_project_below`.
2. **`Lint/ScriptPermission` was missed when rasp ran in a folder below the top.** `cd tools && rasp lint` said nothing about a script that `rasp lint` reports at the top. Test: `a_script_that_cannot_be_executed_is_reported_in_every_folder`.
3. **The message about an old setting named the wrong file.** With `inherit_from: .rubocop_todo.yml`, `rasp lint` in jnunemaker/httparty and rest-client/rest-client blamed `.rubocop.yml`, while the setting is in the inherited file. Now the message says so, as `rasp fmt` and RuboCop do. Test: `an_old_setting_is_reported_with_the_file_that_holds_it`.
4. **Invalid programs passed for Ruby 3.3 and later.** `foo { next &a }`, `return &b`, `break &a` and `def ({}).foo; end` were read as valid; Ruby and RuboCop refuse them. Found in the test data of sorbet. Test: `first_errors_match_rubocop_since_ruby_33`.
5. **`AllowedNames: e, id, _, ip, to` allowed nothing.** zammad/zammad writes the list as one text, in which RuboCop looks for the name. rasp reported 137 parameters that RuboCop allows. Test: `a_list_of_names_that_is_written_as_one_text_allows_each_name_in_it`.
6. **`Style/MethodCallWithoutArgsParentheses` in files with `coding: binary`.** RuboCop does not report a method that holds bytes such as `"\xff"`; rasp did, 12 times in rapid7/metasploit-framework. Test: a case in `crates/rasp-ruby/tests/cops.txt`.
7. **`# rubocop:disable Rails` without the installed plugin was called a cop without a department.** The run is not complete then and says so, but the finding was wrong (opf/openproject). Test: `the_department_of_a_plugin_that_is_not_installed_is_no_cop_without_a_department`.

Each of these tests fails without its fix.

## Results

`missing / extra` counts the findings that only RuboCop or only rasp has. `Formatted` counts the files that `rubocop -x` or `rasp fmt` changes: the same / different. `Fixed` does so for `rubocop -a` and `rasp lint --fix`. An empty field was not run.

| Project | Commit | Files | Findings of RuboCop | Before: missing / extra | After: missing / extra | Formatted | Fixed | Note |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| activeadmin/activeadmin | 6ac1c4b80fe2 | 347 | 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |  |
| alphagov/govuk_publishing_components | eee377bac2b7 | 268 | 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |
| alphagov/whitehall | 265e13139311 | 1837 | 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |  |
| ankane/pghero | 3f4301cda71d | 65 | 1744 | 0 / 0 | 0 / 0 | 24 / 0 | 59 / 3 |  |
| ankane/searchkick | 5d98e4867b3c | 104 | 8105 | 0 / 0 | 0 / 0 | 63 / 0 | 85 / 11 |  |
| aws/aws-sdk-ruby-record | f512230500f3 | 72 | 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |
| basecamp/kamal | a60ddb0813e0 | 180 | 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |
| bblimke/webmock | 3f432c06b79e | 150 | 13911 | 0 / 0 | 0 / 0 | 124 / 0 | 92 / 50 |  |
| CanCanCommunity/cancancan | 021b13cf762b | 64 | 27 | 0 / 0 | 0 / 0 | 1 / 0 | 6 / 0 |  |
| chatwoot/chatwoot | 611e861c3cd3 | 3830 | 256 | 0 / 7 | 0 / 7 |  |  | a |
| chef/chef | 07e937e2f8a4 | refuses: the configuration names cops of an old plugin |  |  |  |  |  |  |
| chef/ohai | 6d9c9ac20a04 | 354 | 29464 | 0 / 0 | 0 / 0 | 288 / 0 |  |  |
| CocoaPods/CocoaPods | a4c819bb1be6 | 281 | 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |  |
| collectiveidea/delayed_job | 1e116deafef0 | refuses: old settings |  |  |  |  |  |  |
| danger/danger | 2c23cdb50809 | 222 | 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |
| DataDog/dd-trace-rb | e3bb41f046c3 | refuses: its version of standard needs an older RuboCop |  |  |  |  |  |  |
| decidim/decidim | 99bfaa825c37 | refuses: its own gem is missing |  |  |  |  |  |  |
| discourse/discourse | 0251c030af58 | 13564 | 0 | 0 / 0 | 0 / 0 |  |  |  |
| doorkeeper-gem/doorkeeper | 8c8de64ba35b | 341 | 172 | 3 / 0 | 3 / 0 | 2 / 0 |  | b |
| dry-rb/dry-validation | c136c6a1045e | 61 | 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |
| excon/excon | 2e4cd6756063 | 134 | 1232 | 0 / 0 | 0 / 0 | 48 / 0 | 44 / 22 |  |
| fastlane/fastlane | 9da0c9fff1c8 | 1447 | 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |  |
| fluent/fluentd | 545dd39c8f0f | 475 | 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |  |
| forem/forem | 0018fe737d08 | refuses: an unknown cop |  |  |  |  |  |  |
| freeCodeCamp/devdocs | ed8394ce3315 | 949 | 11955 | 0 / 0 | 0 / 0 | 477 / 0 |  |  |
| getsentry/sentry-ruby | 2183feeff9e9 | 456 | 0 | 0 / 0 | 0 / 0 | 0 / 1 |  |  |
| github-changelog-generator/github-changelog-generator | ea497d0e7ce1 | 40 | 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |
| hanami/hanami | 9574a93e9770 | 270 | 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |
| hashicorp/vagrant | 747762783149 | 1460 | 54955 | 103 / 0 | 103 / 0 | 889 / 2 |  | c |
| heartcombo/simple_form | 18f38aad0bde | 103 | 1184 | 0 / 0 | 0 / 0 | 99 / 0 | 73 / 29 |  |
| Homebrew/brew | 7b69e9a0f4a1 | refuses: its own files do not load |  |  |  |  |  |  |
| hotwired/turbo-rails | 87d07dc95748 | 122 | 2229 | 0 / 0 | 0 / 0 | 38 / 0 | 64 / 10 |  |
| httprb/http | 24d1b90db38d | 146 | 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |
| huginn/huginn | b06b84cc2eee | 520 | 15964 | 0 / 0 | 0 / 0 | 209 / 1 |  |  |
| inspec/inspec | c58109593d95 | 759 | 33281 | 0 / 0 | 0 / 0 | 351 / 0 |  |  |
| jnunemaker/httparty | ba2d8088d976 | refuses: old settings |  |  |  |  |  |  |
| kaminari/kaminari | e3d7834dbafe | 50 | 837 | 0 / 0 | 0 / 0 | 26 / 0 | 33 / 4 |  |
| karafka/karafka | b3193c689eeb | 3092 | 37 | 0 / 0 | 0 / 0 | 0 / 0 |  |  |
| licensee/licensee | 306b28e19810 | 95 | 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |
| lobsters/lobsters | af5497b5caad | follows `.standard.yml` | 74 / 0 (standardrb, h) | 74 / 0 (standardrb, h) |  |  |  |  |
| logstash-plugins/logstash-input-file | 9dd8b312c6bc | 60 | 3179 | 0 / 0 | 0 / 0 | 56 / 0 | 49 / 11 |  |
| lostisland/faraday-retry | 89e39390f529 | 12 | 12 | 0 / 0 | 0 / 0 | 1 / 0 | 2 / 1 |  |
| mastodon/mastodon | aa681189f3ef | 3397 | 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |  |
| newrelic/newrelic-ruby-agent | 75dea4db79f6 | 1313 | 33 | 0 / 4 | 0 / 4 | 1 / 1 |  | d |
| omniauth/omniauth | b247c2204021 | 53 | 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |
| open-telemetry/opentelemetry-ruby | 31f449f19419 | 857 | 817 | 443 / 207 | 573 / 16 | 4 / 42 |  | e |
| opf/openproject | 4a21f04bf3ea | 12045 | 2701 | 44 / 4 | 44 / 4 |  |  | b, g |
| paper-trail-gem/paper_trail | d54d86e11e6e | 213 | 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |
| postalserver/postal | 4f931a540890 | 306 | 107 | 0 / 0 | 0 / 0 | 15 / 0 |  |  |
| puppetlabs/puppet | e227c2754097 | refuses: a plugin without support for `plugins` |  |  |  |  |  |  |
| rails/propshaft | 378470ae0e9f | 58 | 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |
| rails/solid_queue | b9c646a8486e | 188 | 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |
| rapid7/metasploit-framework | d527337f5b75 | 1878 | 100774 | 786 / 12 | 786 / 0 |  |  | f, g |
| realm/jazzy | 7b522448c9ff | 39 | 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |
| resque/resque | 27a9c9464ee7 | 76 | 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |
| rest-client/rest-client | 2c72a2e77e2e | refuses: old settings |  |  |  |  |  |  |
| rom-rb/rom | 0e998ed4db44 | 406 | 173 | 0 / 0 | 0 / 0 | 2 / 4 |  |  |
| rubocop/rubocop | e60a2a5e4485 | 1789 | 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |  |
| rubocop/rubocop-rails | 8ceca48b54c6 | 320 | 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |  |
| rubocop/rubocop-rspec | ecc0a633c851 | 295 | 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |
| ruby-grape/grape | 644c010e8e75 | 429 | 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |  |
| ruby/debug | 891277a7504d | 139 | 9715 | 0 / 0 | 0 / 0 | 114 / 2 | 111 / 20 |  |
| ruby/irb | 9c2e5423ead9 | 116 | 0 | 0 / 0 | 0 / 0 | 0 / 1 | 0 / 0 |  |
| ruby/prism | 0051fc671333 | 155 | 9131 | 0 / 0 | 0 / 0 | 74 / 1 | 121 / 30 |  |
| ruby/rdoc | c8b29449aefd | 209 | 0 | 0 / 0 | 0 / 0 | 0 / 2 | 0 / 0 |  |
| ruby/ruby-dev-builder | 177772b01abb | 3 | 86 | 0 / 0 | 0 / 0 | 2 / 0 | 2 / 1 |  |
| SeleniumHQ/selenium | 8e3196d3672b | 402 | 120 | 31 / 72 | 31 / 0 | 1 / 0 |  | f |
| Shopify/liquid | 7e1eba28cd21 | 167 | 32 | 0 / 0 | 0 / 0 | 0 / 0 | 9 / 0 |  |
| Shopify/packwerk | 8f943343eb03 | 126 | 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |
| Shopify/ruby-lsp | 0caadc149622 | 194 | 60 | 1 / 0 | 1 / 0 | 0 / 2 |  | c |
| Shopify/shipit-engine | 4fc0af34f01b | 328 | 16 | 0 / 0 | 0 / 0 | 0 / 0 |  |  |
| Shopify/shopify-cli | fb29caa8a88d | refuses: an inherited file is missing |  |  |  |  |  |  |
| solidusio/solidus | 1b847ce6b1a3 | refuses: old settings |  |  |  |  |  |  |
| sorbet/sorbet | bec1a3b7b48a | 5906 | 38741 | 756 / 1219 | 753 / 567 |  |  | e |
| spree/spree | d44c52153159 | 4694 | 5870 | 9 / 0 | 9 / 0 |  |  | e |
| standardrb/standard | 239ecd138610 | follows `.standard.yml` | 0 / 0 (standardrb) | 0 / 0 (standardrb) |  |  |  |  |
| stripe/stripe-ruby | 8a94b432a24b | 1771 | 20 | 0 / 0 | 0 / 0 | 2 / 1 |  |  |
| teamcapybara/capybara | d9ae2d5b49aa | 258 | 18 | 1 / 0 | 1 / 0 | 6 / 0 | 9 / 2 | b |
| test-kitchen/test-kitchen | 62d7d940ed27 | refuses: its version of cookstyle needs an older RuboCop |  |  |  |  |  |  |
| testdouble/mocktail | 6d10cd926b71 | follows `.standard.yml` | not compared | not compared |  |  |  |  |
| theforeman/foreman | eb77e6d6c383 | 2531 | 462 | 0 / 0 | 0 / 0 |  |  |  |
| theforeman/puppet-foreman | e329f0666ef5 | 130 | 1234 | 0 / 0 | 0 / 0 |  |  |  |
| thoughtbot/administrate | 80384c3c1c3f | 319 | 4867 | 0 / 0 | 0 / 0 | 81 / 0 |  |  |
| thoughtbot/factory_bot | 6310dd355060 | follows `.standard.yml` | 0 / 0 (standardrb) | 0 / 0 (standardrb) |  |  |  |  |
| trailblazer/trailblazer | 33f180432ed6 | 7 | 88 | 0 / 0 | 0 / 0 | 2 / 0 | 6 / 0 |  |
| twilio/twilio-ruby | 940e6de6f375 | 66 | 0 | 0 / 0 | 0 / 0 | 0 / 3 |  |  |
| typhoeus/typhoeus | 34eccb51fec2 | 92 | 3827 | 0 / 0 | 0 / 0 | 57 / 1 | 74 / 14 |  |
| varvet/pundit | ea9e31a2d799 | follows `.standard.yml` | 0 / 0 (standardrb) | 0 / 0 (standardrb) |  |  |  |  |
| vcr/vcr | f6e1877fab74 | 89 | 2238 | 0 / 0 | 0 / 0 | 77 / 0 | 54 / 32 |  |
| yob/pdf-reader | 78a86dceafd3 | 164 | 9588 | 0 / 0 | 0 / 0 | 130 / 0 | 138 / 25 |  |
| zammad/zammad | fb5f344cd170 | 6688 | 0 | 0 / 137 | 0 / 0 |  |  |  |
| zdennis/activerecord-import | b504dcd73091 | 157 | 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |  |

Notes:

- a: the project puts a cop of its own in the place of `Style/OneClassPerFile`. The run without RuboCop says that it did not follow that cop and is not complete.
- b: comments that turn off cops of a plugin that is not installed. rasp does not judge them and says that the plugin was not followed.
- c: files that `Include` names and rasp does not read as Ruby: `Vagrantfile.spec`, `.rbi`. This is documented, but the run does not mention the files.
- d: files in hidden folders, which rasp reads and RuboCop does not. Documented.
- e: projects in folders below with a configuration of their own. RuboCop started at the top uses the settings of the top for some of them. Compared one by one with RuboCop started in the folder of the project, selenium, opentelemetry-ruby (22 folders), sorbet and spree agree in every finding; only the path inside the text of `Lint/DuplicateMethods` is longer.
- f: `third_party` and `external` are left out as code of others, and the run lists them in `leftOut`.
- g: RuboCop was stopped after 25 minutes; only the files it had finished are compared.
- h: standardrb takes the version of the running Ruby, 3.3, and so reports `Lint/ItWithoutArgumentsInBlock`; rasp takes the version of the project.

`Formatted`: with the four projects of note e and the projects with `.standard.yml` aside, 3,264 files are the same. Two differ, in vagrant and typhoeus: rasp keeps spaces at the ends of lines inside a string. The other numbers are files in hidden folders or files that are not Ruby. Prism read 3,276 formatted files: none is invalid, none changed its meaning.

`Fixed`: every difference is a correction that rasp does not make because it can change what the program does (documented). None of 1,276 fixed files is invalid or empty. For 33 projects `rubocop -a` ran again on the result of rasp: 30 end in exactly the files that RuboCop makes alone. In the other three (searchkick, turbo-rails, prism) the 4 files differ because the locale of the container makes RuboCop write `\u98F2` for a Japanese word, or because rasp also fixes JavaScript.

Further comparisons:

| What | Result |
| --- | --- |
| rasp with an installed RuboCop and the plugins of the project, 24 projects, 15,536 files | the same findings; selenium leaves out `third_party` (31), ruby-lsp one `.rbi` file, newrelic has 4 more in a hidden folder |
| 46 configurations: `inherit_from`, `inherit_gem`, `inherit_mode`, a missing plugin, a missing file, an unknown cop, old settings, ERB, patterns, `NewCops`, `DisabledByDefault`, target versions | the same findings and refusals, except for the differences below |
| 2,400 files from all projects: 700 as Ruby 4.0, 600 as Ruby 2.5, 400 with CRLF, 150 with a byte order mark, 300 without a last line end, 250 with tabs; 56,449 findings | 14 missing and 11 extra, all about the text or the number of syntax errors, except for `$4294967296` |
| `rasp fmt` on 1,100 of these files | the same bytes as `rubocop -x` |
| `rasp fmt --stdin-filepath` on 400 files, from the top and from the folder of the file | 381 give the same bytes as `rasp fmt`; the other 19 are refused, with the reason, since their project locks another RuboCop |
| pundit, standard and factory_bot against standardrb | the same findings |

## Known differences that stay

- The text of a syntax error, and errors after the first, can differ for Ruby 3.3 and later (documented).
- `$4294967296`: RuboCop reads the number as 0, rasp keeps it.
- `Style/BlockDelimiters` is not reported for `meth do; foo; rescue; bar; end`, where the correction of RuboCop breaks the program.
- A byte order mark at the start of `.rubocop.yml`: RuboCop refuses the file, rasp reads it.
- Findings that are only a convention do not make `rasp lint` fail (by design).
- `return` in the default of a lambda parameter in a class is reported with another text.

## For others

- `land-59` and `train-ci-parts` conflict in `crates/rasp-oxlint/src/walk.rs`, `crates/rasp-write/src/free.rs`, `site/src/data/guides/check.ts` and `src/process_tree.rs`: `git merge-tree --write-tree origin/train-ci-parts origin/land-59`. None of them belongs to this area. This branch merges `land-59` and takes these four files exactly as `wip-land-64` resolved them at f707c7a46.
- `wip-land-64` holds a later change of the same Ruby files (18073f3f6, heredoc lines of several escaped spaces). It is not in `land-59` and so not in this branch. The two branches merge without a conflict.

## Choices

- The four conflicts between `train-ci-parts` and `land-59` are resolved with the files of `wip-land-64`, not with a version of my own, so that the branches can be combined.
- The clones are shallow; the commit of each is in the table.
- Corrections that rasp withholds because they can change what a program does stay withheld, also where RuboCop makes them.

## Checks

- Base: `train-ci-parts` at 4773365a8 and `land-59` at 561e3a780 are merged. `origin/main` did not hold #982 yet.
- `cargo fmt --all --check` passes.
- `cargo clippy --all-targets -- -D warnings` passes, and so does the form of the workflow with `--workspace`.
- Windows: a plain `cargo check --all-targets --target x86_64-pc-windows-msvc` stops in the build script of `psm`, since this container has no compiler for Windows. `python3 scripts/clippy-elsewhere.py x86_64-pc-windows-msvc`, which the workflow uses and which checks all targets too, passes.
- macOS: `python3 scripts/clippy-elsewhere.py aarch64-apple-darwin` passes.
- Each new test passed 30 of 30 times, 10 processes at once on 4 cores.
- The tests that take permissions away passed as a user that is not root: the 33 test programs of the workspace that do so, 2,482 tests, `honest_files` and `ruby_built_in` among them.
- The 28 test programs of the area pass with RuboCop 1.93.0 as the official tool, `ruby_parity` included.
- `cargo check --no-default-features` passes.
- The whole workspace: all 711 test programs that `cargo test --workspace --no-run` builds ran, each started directly in the folder of its package instead of by one `cargo test --workspace --no-fail-fast`, and `cargo test --doc --workspace` passes. 694 passed at the first run. The other 17 failed at first because of this container: knip, vulture, prettier, ruff and oxlint were missing or of another version, and the RuboCop of the container had gems that the tests do not expect. With the versions of `.github/actions/parity-tools` 16 of them pass. One test does not: `sorting_threads_and_stdin` in `tests/grep_parity.rs`, where ripgrep 16.0.0 itself stops with "creation time is not available on this platform currently".
- Tests that compare with a tool that is not installed here (actionlint, buf, dart, hadolint, ktlint, shellcheck, shfmt, swift-format, tflint) can pass without comparing. The workflow has these tools.
- The projects were compared once more at the end, with a program that holds all seven fixes but not `land-59`: the 76 projects with a RuboCop result whose clones were still there give the same numbers of missing and extra findings as the table.
- Instructions, as in "No command gets slower": the largest change is +1.3% (`lint warm`), all others are between -0.5% and +0.1%. This run reads no Ruby, so webmock was counted as well: `lint` -0.6%, `fmt --check` -0.1%. Both programs were built without `land-59`, so that only the changes of this area are measured.

## What could not be tried

- macOS and Windows themselves.
- The public projects with `land-59` merged. After that merge only the tests ran, among them the comparison with RuboCop in `ruby_parity`.
- openproject after fix 7: its row was measured before that fix, and the clone was deleted by then. The fix is shown by its test only. openproject and metasploit-framework were compared only in the files that RuboCop finished in 25 minutes.
- The 12 projects that RuboCop refuses could only be compared in the message and the exit code.
- `rubocop -a` against `rasp lint --fix` ran on 43 of the 92 projects; the largest take RuboCop hours.
- Three projects of the list do not exist any more under their name and were left out: rails/kamal, rolify/rolify, bbatsov/crafting-rails4-apps.

FIX READY 6f10ca46efe69f7809868830f5cfddefdd7e8ef5
