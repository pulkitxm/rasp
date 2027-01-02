# LKR9: rasp checks links and lints PHP itself, with the repairs of a second reader

This is `links-and-php-2` on top of `settings-with-all-reviews` (8274f3c7, the finished branch: it got ready while this one was tested, so this one moved onto it), and after it one commit for each fault that an independent reader named in READ-FIRST.md (points 1 to 6) or that came up on the way. READ-FIRST.md is gone.

## What was wrong, and what is proven

Each point was shown with a program on the old code first. All six were right.

| Point | On the old code | Now | Test that fails without it |
| ----- | --------------- | --- | -------------------------- |
| 1. A busy host stalls the run | 60 links to a host that answers `503` with `Retry-After: 3600`: still running when the test was stopped after 60 s; each link costs a minute | The host is asked at most 4 times and a warning counts the links. A host may cost 5 minutes of pauses, failed requests and answers later than 5 s | `a_busy_host_that_names_a_long_pause_is_left_alone`, `a_host_that_only_costs_time_is_given_up`, `a_host_that_was_left_alone_is_not_asked_again`, `an_accepted_answer_makes_no_pause` |
| 2. `basic_auth` reaches a foreign host | `https://evil.dev/?https://a.dev/` gets the password for `https://a.dev/` | Scheme and host must fit as a whole, a dot is a dot, the path counts from its start, the query never | `a_password_stays_away_from_a_host_that_only_names_its_own`, pairs of patterns and addresses in `src/logins.rs` |
| 3. Private addresses in the text are asked | A server on 127.0.0.1 was asked, `http://localhost:1` was a broken link | Not asked and named in a warning, unless a setting names the host: new `private_hosts` under `[lint.links]`, or `hosts`, `base_url`, `remap` of lychee. Also for names that lead to such an address, and behind a proxy | `a_private_address_is_asked_only_when_a_setting_names_it`, `a_name_of_a_private_address_...`, `a_proxy_is_not_sent_to_a_private_name`, `tests/links_online.rs` |
| 4. Anchors that a script makes | `#/route` and `#!/y` were missing anchors | Only the page is asked; on GitHub also `#L3C5-L4C6`, `#issuecomment-1`, `#discussion_r1`, `#diff-...` | `an_anchor_that_a_script_makes_is_not_looked_for`, `some_pages_are_asked_elsewhere` |
| 5. Sites that turn programs away | `403` and `999` were errors | A warning for each host; `404` and `410` stay errors, also of the same host | `a_site_that_turns_programs_away_is_still_asked_for_its_other_pages` |
| 6. PHP that the oldest version cannot read | An `enum` with `^7.4` was passed over without a word | A warning of `mago/semantics` that names the version | `lint_warns_about_syntax_that_the_oldest_php_of_the_project_cannot_read` |
| `unstable_options_match_nightly_rustfmt` is red | nightly rustfmt writes `quote!(ignore = 2.0)` for `2.` with `float_literal_trailing_zero = "Always"`, rasp left it | rasp follows the setting in quoted code | `a_float_in_quoted_code_follows_its_setting`, and the test itself |

Found on the way, each with its own commit and test: `rasp config migrate` did not name settings of lychee below the top folder, and the token for the GitHub API went along when that address led to another host.

Another reader, who had not written the repairs, went through points 1 to 5 and found nine faults in them. All are repaired in the commits they belong to; among them: a host that was given up came back after a late good answer, a proxy was still sent to private names, `https://a.dev.*` still fitted `a.dev.evil.dev`, and patterns such as `^https://a\.dev(/.*)?$` stopped the run.

## Choices

- `403` and `999` only. `401` stays an error: the page says that it needs a login, and `basic_auth` or `accept` is the answer to that.
- A `basic_auth` pattern that names a query, two addresses or a group around its host is refused with a message. Leaving it without effect would only show as a broken link.
- An anchor that a script makes gives no warning, because nobody could do anything about it. The docs say so.
- A redirect to a private address stays an error, as before.
- An attribute on one line is still passed over for PHP 7, which reads it as a comment. One of several lines is told.
- `eval/php_lint.py` leaves the new PHP warnings out of its comparison with mago, which does not know `composer.json`.

- `hex_literal_case` inside of `quote!` is left as it is. The comparison with nightly rustfmt allows it, and no public file showed a difference that counts.
- Three repairs concern commits of `settings-with-all-reviews` itself, because nothing could be released without them:
  - ced3c0de: that branch did not compile for Windows (`has_told_that_it_waits` is used on Unix only; strict clippy refuses it).
  - 849be97c: `a_comment_and_a_reference_in_the_style_of_a_drawing_are_those_of_xml` was red. It wanted the column of the digit in `2pixels`, rasp names that of the unit, as in the neighbouring tests. The test still holds one exact place.
  - 2bb8aed0: `every_test_program_that_sends_a_signal_can_do_so_in_the_background` was red, as the new test in `tests/config_migrate.rs` did not call `signals::are_heard()`.
- 59897f7a: the own test about a host that was left alone failed by chance on a loaded machine. It no longer depends on the order in which the answers come, and also checks the reasons. With the old fault put back it fails 4 of 4 times.
- fb6c1b76 cleans what strict clippy finds in the newest commits of `settings-with-all-reviews` (three files, behaviour unchanged). Without it the job "Lint" of CI is red there.

The sections below are those of the first part, brought up to date where the repairs changed something.

## The first part: what was wrong

- `rasp lint` downloaded and started two programs for Markdown links (lychee) and PHP (mago). It could not check either without a network the first time, nor on a system that has no build of the two.
- The code that replaces both (branch `built-in-links-and-php`, 20ae20fb) stood on 0.1.9 and had never been compiled in that form.
- Links that begin with `/` could only be checked with a `lychee.toml`; rasp.toml had no setting for them.

## The first part: what changed

1. The difference of 20ae20fb from 47d35c65 ("Release 0.1.9") was put onto the base with `git merge-tree`. Four files were in conflict: `Cargo.toml` (versions of the base kept, `rasp-links` added and raised to 0.1.10), `src/pipeline/step.rs`, `site/src/data/guides/lint.ts` and `site/src/pages/docs/languages.astro` (the text of both sides kept).
2. Links are checked by the new crate `crates/rasp-links`. PHP is linted by the linter crates of mago 1.66.3, in a second copy of rasp, so a hostile file costs no other file its findings.
3. `root_dir` under `[lint.links]` in rasp.toml: the folder in which links that begin with `/` are looked up. The path starts at the folder of the rasp.toml that names it, and it wins over the one of lychee.
4. `rasp config migrate` takes the settings of lychee over, from `lychee.toml` and the lychee part of `Cargo.toml`, `pyproject.toml` and `package.json`: `root_dir`, `timeout`, `max_retries`, `max_concurrency`, `host_concurrency`, `host_request_interval`, `max_cache_age`. It compares the link findings before and after, like for the other tools.
5. Docs: the page on languages says what is built in, what rasp still downloads and why, and how to move from lychee and mago.
6. `.github/workflows/train-checks.yml` is gone.
7. Found on the way: rasp refused to format some Rust files with `format_code_in_doc_comments`, because a code example in a doc comment that is never closed made it take the next example for comments. Repaired, with a test. The build without the optional languages did not compile after the merge (the base finds PHP scripts without an extension, the branch made the PHP linter optional). Repaired.

## The first part: choices

- `php-lint-parity.yml` starts by hand only. The merged file ran on every push and would have cost an hour each time. My first push of work in progress started it once (run 53269095086); I cancelled that run.
- `RASP_LYCHEE` and `RASP_MAGO` have no effect any more, and rasp says so when one is set, as it does for the other replaced tools.
- A `root_dir` that is no folder is a warning, not an error, because lychee does the same. Every link that begins with `/` then counts as broken.
- `host_concurrency` is 4 when nobody sets it, as on the base. The old branch had lowered it to 1. The base has a new test, `link_checks_and_clang_tidy_follow_their_lint_settings` in `tests/journeys/coverage.rs`, that expects the links of one host to be checked together, and the docs of the base say 4. The test is unchanged; the crate, its own tests and the docs follow it.
- A `lychee.toml` with a setting that rasp.toml does not have is kept, and rasp goes on reading it.

## Lines of the base that are gone

All of them drove the two external programs: download, checksums and start of lychee and mago, the certificate file that was written for lychee, the `LYCHEE_` family of variables, and the rows for the two in tables of tests. Removed tests, and what stands in their place:

| Gone                                                                                                                              | Now                                                              |
| --------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------- |
| `a_file_that_stops_mago_costs_no_other_file_its_findings`, `..._its_fixes`                                                        | the two `a_hostile_file_*` tests in `tests/php_lint.rs`          |
| `a_link_target_that_changed_while_lychee_ran_is_looked_at_again`                                                                  | `a_link_target_that_changed_during_the_check_is_looked_at_again` |
| `the_installed_lychee_starts_on_any_linux`, `mago_that_says_nothing_is_told`, `the_root_file_reads_back_as_the_same_certificates` | nothing is installed, started or written any more                |

30 tests returned early when the official mago or lychee was not there. They now always run.

## The first part: Windows

The five tests that failed before pass on the base: in the CI run of 5a9b02bf, 3714 of 3715 tests of part 2 and every test of parts 1 and 3 passed. The one failure there, `watch a_burst_of_writes_is_one_or_two_runs`, counts runs during a burst of writes, is not one of the five and has nothing to do with this work.

## Comparison with lychee 0.24.2

Without a network, 30 public repositories, 494,288 places with a link that lychee reports, no unexplained difference:

- 494,078 are the same.
- 181 (react.dev): the heading names its id in a comment, `{/*id*/}`. rasp reads that id, lychee reports a missing anchor.
- 21 (withastro/docs): a heading behind a tag in MDX. rasp finds it, lychee does not.
- 1 (grafana/k6-docs): an anchor in the README of a folder. rasp finds it, lychee does not.
- 7: an address without a scheme, such as `//host/page`, which lychee reads as a file or an error.
- 4 more places that only rasp sees, in a page of nodejs/node that is not UTF-8. lychee reports nothing for it. They are not in the total above.

rasp takes about a third of the time of lychee.

With a network, 104 links of 18 repositories on 12 hosts: 90 fine, 13 broken and 1 without its anchor for both, no difference. This container may reach only a few hosts, so the rest of the web was not compared here; the workflow "Link checker parity" asks web servers too when it is started with `online`.

`rasp lint` of the base and of this branch over all pages of two large sites: mdn/content 3075 findings on both sides; kubernetes/website 3827 and 3826. The one that is gone is a false alarm of lychee, which takes the name `Slack：@sreeram.venkitesh` for a file. 16 findings have a clearer message, such as "Empty URL found but a URL must not be empty" in place of "Error building URL for "" (Attribute: Some("href")): ...". All others are equal in every field.

## Comparison with mago 1.66.3

`eval/php_lint.py` over 31 public projects, each with its own config and once more with every rule, 60,909 files: 1,478,723 findings of 188 rules, none missing, none added, 6,686 fixed files and none fixed differently, the same exit codes. The findings are compared with the base running the official mago. One project also loads rules of its own through a PHP worker.

## Without a network

With an empty cache and no network at all (`unshare -n`), `rasp lint` reports the broken links and the PHP findings, `rasp lint --fix` applies the PHP fixes, and nothing is downloaded.

## Tests and measurements of this state

All of it ran on a machine with 4 cores and 16 GB, Linux x86_64. macOS was not tested.

- `cargo fmt --all --check`: no difference.
- Strict clippy as in CI over the workspace, and over the `rasp-oxc-*` crates: no finding. `cargo check --all-targets --target x86_64-pc-windows-msvc` and clippy for that target (`scripts/clippy-elsewhere.py`, with a stand-in for the C compiler, as `psm` needs the assembler of MSVC): no finding. Only compiled for Windows, not run.
- `cargo nextest run --workspace --no-fail-fast`, built from fb6c1b76, which has the same product code for Linux as the last commit: 12,919 tests in 7,601 s, 12,818 passed, 101 failed, 36 are skipped by their own mark. What became of the 101:
  - 97 need something that was not there during that run: knip, vulture, prettier, oxlint, ruff and ripgrep in the versions that the project pins. With them, all 97 pass.
  - `every_test_program_that_sends_a_signal_can_do_so_in_the_background`: repaired in 2bb8aed0.
  - `a_comment_and_a_reference_in_the_style_of_a_drawing_are_those_of_xml`: repaired in 849be97c.
  - `init_without_a_network_gives_a_short_list_of_what_is_missing`: `NO_PROXY` of this container names pypi.org, so the download that the test wants to fail works. Without that variable it passes.
  - `long_lists_are_merged_without_comparing_every_pair` (rasp-dart, not touched here): over its limit of 60 s while the machine compiled beside it. Alone it passes in 18 s.
- Built again from the last commit: `html_and_json_rules`, `config_migrate`, `signals_heard`, `honest_files`, `links_online` and the web tests of `rasp-links`: 155 of 155.
- The tests of the area once more (links, PHP, `lint_cache`, `config_migrate`, `config_schema`, `docs_match`, `journeys`, rustfmt parity), with lychee 0.24.2, mago 1.66.3, rustfmt 1.100.1 and the nightly of 2026-09-25 beside rasp: 287 of 287 in 27 programs, `unstable_options_match_nightly_rustfmt` among them.
- As an ordinary user (useradd, a copy that belongs to that user, su): `tests/honest_files.rs` 34 of 34; the 147 unit tests of the modules of rasp that take a permission away; and the other 128 test programs that do so. 107 of these passed at once. The other 21 wanted `cargo`, clang-tidy, shellcheck or the pinned ripgrep, which only root had. With the first two in place 17 of them pass whole. In `missing_tools`, `rust_unchecked` and `unreadable_configs` one test each still wants the `cargo` of root, whose path is built into the test, or shellcheck, and in `grep_parity` 4 want ripgrep; these pass as root. None of the failures is about a permission of a file under test.
- `scripts/licenses.py --check` and `rasp schema` against `schema/rasp.schema.json`: both clean.
- `scripts/bench.py count --base <8274f3c7> --head <this branch> --limit 3`: passes. Of 31 commands the largest change is +0.8% (`lint one`, 4,579,393 to 4,615,312), `lint warm` needs 1.8% less. The program grows from 199,894,744 to 206,958,688 bytes (+3.5%), which are the two engines.

## Open

- A page that only a script fills: whether `#/route` exists is not looked at, and no message says so.
- `rasp config migrate` deletes the comments of a `lychee.toml` that it moves, like for the other tools, and does not say so.
- Repairs of this area that came up later stand on the branch `links-and-php-repaired-9-next`, which starts from here. Worth having in the release, if there is time: a tag with very many attributes on a web page ends the whole of `rasp lint --online` (lychee 0.24.2 too), a `user_agent` outside ASCII does the same, and an old `.lycheecache` hides missing anchors.
- `rasp fmt` takes time that grows with the square of the depth on `[` repeated in a `.gitlab-ci.yml`: 50,000 levels need 6.5 s in a release build, on the base too. Nothing is lost; the file is named as nested too deep.
- The branch `wip-links-and-php-repaired-9` could not be deleted from here: GitHub access of this session answers a deletion with HTTP 403. It holds the work up to this report and nothing else, and can go.

## What the release notes must say

- rasp checks the links in Markdown and lints PHP itself. It downloads neither lychee nor mago, and both work without a network and on every system that rasp runs on. `RASP_LYCHEE` and `RASP_MAGO` have no effect any more.
- New under `[lint.links]` in rasp.toml: `root_dir`, the folder for links that begin with `/`, and `private_hosts`, the hosts of a private network that rasp may ask. Without the second, an address in a private network, localhost included, is not asked any more, and a warning names it.
- `rasp config migrate` takes settings of lychee over.
- With `rasp lint --online`, a host that answers `403` or `999`, asks for a long pause, or takes too much time gives a warning and not an error. `404` and `410` stay errors.
- `basic_auth` of lychee counts only when scheme and host fit as a whole. A pattern that cannot be read that way stops the run with a message.
- A token for GitHub goes to the GitHub API only, also after a redirect.
- PHP that the oldest version in `composer.json` cannot read gives the warning `mago/semantics`.
- `rasp fmt` follows `float_literal_trailing_zero` in the code of `quote!` and its relatives, as nightly rustfmt does, and formats some Rust files with `format_code_in_doc_comments` that it refused before.
- The program is about 3.5% larger.

READY 2bb8aed0fefab0a46d66fd3c4169d60349e0999b
