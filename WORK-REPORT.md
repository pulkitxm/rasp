# LNK2: rasp checks links and lints PHP itself

**One test is red and needs a decision:** `unstable_options_match_nightly_rustfmt` in `tests/rustfmt_parity.rs`. See "Open" at the end.

Base: `one-settings-file-and-more-rules` at 5a9b02bf.

## What was wrong

- `rasp lint` downloaded and started two programs for Markdown links (lychee) and PHP (mago). It could not check either without a network the first time, nor on a system that has no build of the two.
- The code that replaces both (branch `built-in-links-and-php`, 20ae20fb) stood on 0.1.9 and had never been compiled in that form.
- Links that begin with `/` could only be checked with a `lychee.toml`; rasp.toml had no setting for them.

## What changed

1. The difference of 20ae20fb from 47d35c65 ("Release 0.1.9") was put onto the base with `git merge-tree`. Four files were in conflict: `Cargo.toml` (versions of the base kept, `rasp-links` added and raised to 0.1.10), `src/pipeline/step.rs`, `site/src/data/guides/lint.ts` and `site/src/pages/docs/languages.astro` (the text of both sides kept).
2. Links are checked by the new crate `crates/rasp-links`. PHP is linted by the linter crates of mago 1.66.3, in a second copy of rasp, so a hostile file costs no other file its findings.
3. `root_dir` under `[lint.links]` in rasp.toml: the folder in which links that begin with `/` are looked up. The path starts at the folder of the rasp.toml that names it, and it wins over the one of lychee.
4. `rasp config migrate` takes the settings of lychee over, from `lychee.toml` and the lychee part of `Cargo.toml`, `pyproject.toml` and `package.json`: `root_dir`, `timeout`, `max_retries`, `max_concurrency`, `host_concurrency`, `host_request_interval`, `max_cache_age`. It compares the link findings before and after, like for the other tools.
5. Docs: the page on languages says what is built in, what rasp still downloads and why, and how to move from lychee and mago.
6. `.github/workflows/train-checks.yml` is gone.
7. Found on the way: rasp refused to format some Rust files with `format_code_in_doc_comments`, because a code example in a doc comment that is never closed made it take the next example for comments. Repaired, with a test. The build without the optional languages did not compile after the merge (the base finds PHP scripts without an extension, the branch made the PHP linter optional). Repaired.

## Choices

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

## Windows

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

## Measurements

Both builds as in the CI job "No command gets slower". The build of this branch was made before three last small changes (the text of a finding without an address, the build without PHP, the check of code examples in Rust docs); it was not built again, because one build takes 25 minutes.

- Instructions: no command needs more than 0.9% more (`lint cold` +0.9%, `lint one` +0.8%, `fmt rust` +0.6%, all others at most +0.4%). The limit is 3%.
- Size: 206,079,504 bytes against 199,063,712 (+3.5%), stripped 155,392,688 against 149,566,224 (+3.9%). In return rasp no longer downloads the two programs.
- Time of `rasp lint` without a cache, best of three, base against this branch: laravel/framework 0.92 s and 0.80 s, composer/composer 0.24 s and 0.23 s, kubernetes/website 3.49 s and 1.34 s, mdn/content 5.36 s and 2.28 s. With a cache the two are equal within 0.1 s. Memory for infection/infection: 123 MiB and 77 MiB.

## Tests and checks

All on Linux in this container, with the official tools at the versions of `scripts/install-parity-tools.sh` (Go was there already).

- Tests: 12,541 tests in 941 binaries. They ran in several runs, because the profile `parts` ends a run after an hour. 12,539 pass. One passes only without the proxy of this container (below), and one is red (see "Open"). Two tests came after this count and pass too. Small repairs were made between the runs: on the final code ran all unit tests of the program and the tests about links, PHP, rustfmt and scripts (2,058). The tests about docs, schema, skills and migration ran on the code before the two repairs under 7, the rest on earlier states of this branch. Let CI run all of them once.
- As a user that is not root: all 30 tests of `tests/honest_files.rs` and every test that takes a permission away, 53 files in all, passed.
- Of the four commits, the first two were also looked at alone: the first passes `scripts/licenses.py --check`, and `cargo check --all-targets` was fine on the second before the repair of the build without PHP went into it.
- clippy as in CI for Linux, and `scripts/clippy-elsewhere.py` for Windows and macOS: clean. `cargo fmt --all --check`: clean.
- The build without the optional languages: `cargo nextest run --locked --no-default-features --bin rasp`, as in CI: 1,378 tests passed. CI does not run clippy on that build; here it names 84 points of style, mostly in the stand-ins for the languages left out.
- `tests/hard_inputs.rs` with the release build (instructions grow with the size of a file): 5 of 5.
- `scripts/licenses.py --check`, `scripts/test_licenses.py`, schema and site build (346 pages): fine. `rasp --deny-warnings` and `rasp fmt --check` on this repository: fine.
- cargo-deny 0.19.0: bans, licenses and sources fine. Advisories names paste (RUSTSEC-2024-0436) and unsafe-libyaml (RUSTSEC-2024-0449) as unmaintained, exactly as on the base.
- Nothing ran on macOS or Windows; only clippy did, for both.

Two tests meet the network of this container and not rasp: `a_host_that_is_not_there_is_told_once` in `crates/rasp-links/tests/web.rs` fails while `HTTPS_PROXY` is set, because the proxy here answers for hosts that do not exist, and passes without it. `init_without_a_network_gives_a_short_list_of_what_is_missing` passes once `NO_PROXY` does not name the hosts of PyPI.

## Open

1. `unstable_options_match_nightly_rustfmt` allows 0 files that "keep a number or a comma that rustfmt changes", and finds 1. The test draws every ninth file of all crates in `Cargo.lock`, so the new crates moved another file into the sample: `darling_core-0.21.3/src/from_meta.rs`, where nightly rustfmt with `float_literal_trailing_zero = "Always"` writes `quote!(ignore = 2.0)` for `quote!(ignore = 2.)`. rasp leaves it alone on purpose, because a macro sees the difference; the same test for the stable rustfmt allows 1 such file. With this one limit set aside in a copy, the test passes and 0 of 2,446 files differ. I did not raise the limit, because the task forbids it. If you agree that this is the known case, `numbers: 0` becomes `numbers: 1` in that test. Every other change of `Cargo.lock` draws a new sample too, so look again after the merge with the other branches.
2. The comparison of web links covers 12 hosts only. Start "Link checker parity" with `online` once for more.
3. `php-lint-parity.yml` compares with v0.1.10 (1d51d125) and starts by hand.
4. `wip-links-and-php-2` is still on GitHub: this environment refuses to delete a branch (HTTP 403). Its code is the same as here, so it can be deleted.

## For the release notes

- rasp checks links in Markdown and lints PHP itself. lychee and mago are no longer downloaded, so both work without a network and on every system that rasp runs on. The findings are the same, and large documentation sites are checked about twice as fast.
- New: `root_dir` under `[lint.links]` in rasp.toml, for links that begin with `/`.
- `rasp config migrate` takes over the settings of lychee.
- `RASP_LYCHEE` and `RASP_MAGO` have no effect any more; rasp warns when one is set.
- Fixed: with `format_code_in_doc_comments`, rasp refused Rust files in which a code example of a doc comment is never closed.
- The program grows by about 4%.

READY 217d5fd27e3057c9165b65f97300d4a40a90b352
