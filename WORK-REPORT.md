# SWC: the `rasp fmt` rows of the weekly sweep

Branch `sweep-fmt`. Sweep: run 51937996931 on main 027838e27, 1195 projects.
"0.1.6" is the released binary, "main" the sweep's binary, both run next to each other on the pinned commits.

## How the finish line was reached

| Group | Projects | Repaired here | Repaired elsewhere | Explained |
| --- | --- | --- | --- | --- |
| exit 1 `fmt` | 42 | 0 | 6 (lockfiles only) | 36 |
| exit 1 `fmt --check (after fmt)` | 33 | 0 | 5 (lockfiles only) | 28 |
| template code, 3 commands each | 14 | 11 | 0 | 3 |
| error exit `fmt --check` and `(after fmt)` | 19 | 0 | 0 | 19 |

Each explained row now ends with a line that tells what to write to pass, see faults 3 and 4.

Before and after, with release builds of main and of this branch on the 14 template projects: `fmt --check` after `rasp fmt` exited with 2 in all 14; now it exits with 0 in 11 and with 2 in 3. A second `rasp fmt` changes nothing.

## Faults and fixes

1. **Keep a template tag in a conditional comment whole.** `<!--[if IE]><script src=<%= url %>>` became `src="<%=" url %>`, in 0.1.6 and on main. The page now counts as server code. Test: `a_tag_in_a_conditional_comment_stays_whole` in `tests/fmt_server_tags.rs`.
2. **Format HTML pages around template tags that stay on one line.** A page with one `<%= BASE_URL %>` was left whole. This is the construct of 11 of the 14 projects (`public/index.html` of Vue CLI, EJS views). Tags are hidden as whole pieces and come back byte for byte. The result is kept only when the order of tags and elements, the state in which each tag stands (text, tag, value, quote) and each `${…}` are the same as before. A page with control tags must also close each element, and no blank beside a control tag may appear or vanish. Tags over several lines, `<%!`, `<%name`, `</%`, lines that start with `%` or `##`, and Markdown code blocks stay as they were: left. The check for `{{ }}` and `{% %}` is untouched.
3. **Tell how to pass a run that leaves files alone.** The note named the kind and the files, but not the way out. Now it adds: "to leave these files out, list them in `exclude` under [files] in rasp.toml", and for a kind that can be asked for: "to have rasp change them, write `include = ["migrations"]` under [fix]".
4. **Tell how to leave a file out that was not checked.** Same for the exit 2 of `fmt --check`.

### An existing sample changed

`tests/fmt_unchecked.rs` (two places) and `tests/fmt_freemarker_velocity.rs` (one) used `<%= name %>` as the example of a page that is left. Fix 2 formats that page safely, so the sample is `<%! name %>` now. No assertion changed.

## Group by group

### Exit 1 of `fmt`: main is right, 0.1.6 was wrong

`rasp fmt` exits 1 when a file that must be left alone is not formatted, as `site/src/data/guides/fmt.ts` says. 0.1.6 rewrote those files. The behaviour came with 027838e27 (#971), a landing of several branches.

- **Migrations**, compared by checksum: Mintplex-Labs, Wei-Shaw, centrifugo, dotfyle, drizzle-orm, eventcatalog, rallly, nest, pgmq, pi-hole, rxdb, spark-jobserver, artcraft, Front-End-Checklist, trpc, basejump, memos, turborepo, pentagi, spring-boot-demo, ServerBox, opencode.
- **Recorded output**: FinceptTerminal, Microsoft365DSC, new-api, huginn, iptv, ktor, langchain, namida, and also in ServerBox and opencode.
- **Listed in a checksum file**: lightdash, quine-relay, terraform-hcloud-kube-hetzner, sql-server-maintenance-solution. I checked that the lists name the files: `SHA256SUMS` lists `QR.rb`, `SHA256SUMS.txt` all nine SQL files, `packer-template/security-bundle.sha256` the scripts, and lightdash writes the list in `scripts/playground-bundle/build-learn.ts`. After `rasp fmt` of 0.1.6 `sha256sum -c` fails for 6 files of terraform-hcloud-kube-hetzner and for `QR.rb`; after main for none.
- **Encrypted** with sops: sops-nix, system-manager.
- **Lockfiles only**: HandBrake, zml, bitwarden/server, Pester, pydantic, pip. Commit 57a19be27 on `wip-sweep-stable` ("Pass over every lockfile when formatting") repairs these; not repeated here, and no entry in the list.

### Error exit of `fmt --check`

I looked at the bytes of the files of each project (of Proton only some). 0.1.6 left the same files with a warning and exited with 0 or 1. Main names them and exits 2, as documented, because a check that did not read a file must not pass (3cb76ec30, #960, and the landings of 2026-12-25). No file was formatted before and is left now.

- **Not UTF-8**: RxJava and RevokeMsgPatcher `.github/ISSUE_TEMPLATE/config.yml` (a byte 0x85, GBK), HandsOnLLM (21 READMEs in UTF-16), PHPMailer `examples/contents.html` (Latin-1), CodeIgniter `Utf8_test.php` (cp1251), Screenshot-to-code `layout.css` (cp1252), hugo `fakejson.json` and `fake.js` (a GIF and a PNG), school-management-system (two cursor files named `.html`), douyin (7z archives named `.md`), Proton (984 headers of the Steam SDK).
- **NUL byte**: mirai `FlashImageProtocolTest.kt`, ktor `SSESessionParserTest.kt`, memos `web/src/components/MemoEditor/view/useSearchMatchHighlight.ts`.
- **Over 10 MiB**: Droid-ify, alacritty, pydata-book, vllm (the page crosses the limit through `fmt`, so only the row after it).
- **Holds only comments**: flutterfire `movie_insert.gql`.
- **Written for Ruby 2.2**: fpm `cpan.rb`; the message names the setting.

### Template code

0.1.6 left the same 17 pages, so none was lost. Formatted now: vue-element-admin, express, socket.io, dashy, dev-sidecar, vue-manage-system, vue-admin-better, iview-admin, ant-design-vue-pro, form-generator, gaia. All 14 pages pass `rasp fmt --check` afterwards. Compared on 12 of them, 10 equal Prettier 3.10.3 byte for byte; Prettier splits a tag over lines in ant-design-vue-pro and adds the missing end tags to `header.html` of express, rasp does neither.

Still left, and right so:

- hacker101 `_layouts/page.html`: `<a href={{ link.url }}>`. Quotes around the value change what a link with a blank means.
- caddy `browse.html`: `class='layout{{if eq $.Layout "list" ""}}current{{end}}'`. The printer of classes would change the outer quotes to the ones that stand inside.
- guidance `graphpaper-inline.html`: an 850 KB bundle, `<%` stands in its JavaScript.

A page with an Enjoy directive (`#include(...)`, spring-boot-demo `demo-template-enjoy`) was formatted by 0.1.6 and is left by main. That is documented (DIVERGENCES.md, "HTML: pages with FreeMarker or Velocity code stay as written"): the syntax is the one of Velocity, where a moved line changes the page. Left as it is.

## Was a file formatted before and is not any more?

I compared the lists of formatted files of both binaries for 71 of the 73 projects (0.1.6 took longer than my limit of 5 minutes on Proton and mirai). Each file that only 0.1.6 formatted falls into one of these:

- It is a kept file of the kinds above.
- Main reads the project's own settings, where 0.1.6 used its defaults: lightdash (13379 files against 472), trpc (1469, 2), turborepo (443, 9), new-api (1591, 66), all through `.oxfmtrc.json` or `.oxfmtrc.jsonc`.
- Main equals the tool, 0.1.6 did not. Compared with Prettier 3.10.3: nest (3 files), opencode (2) and seven files of other projects; with prettier-plugin-svelte: dotfyle (4). All 0 lines apart, where 0.1.6 had 4 to 16.
- Documented differences: minified files, Hugo shortcodes (48 pages of hugo), blanks at line ends in Markdown code (vllm), the last line break of a YAML block text (iptv, douyin), chart templates of Helm (vllm).

No loss found.

`fmt --check` also exits 2 on SQL that no dialect reads: pgmq `security_upgrade_split_owner.sql`, rxdb `dump.sql`, spring-boot-demo (Quartz tables for DB2, H2, Informix), bitwarden `MySql/Init.sql`. The sweep has no row for these, 0.1.6 passed over the first without a word. Not touched here.

## Checks

- Random EJS pages, 9600 in four runs (text, output and control tags, tags in attributes, scripts, `pre`): 3025 were formatted, the rest left. Rendered with `ejs` before and after formatting, all give the same document (parse5, blanks as a browser reads them). A second run changed no page of the three runs in which I tried it.
- Each new test fails with a release build of main and passes 30 times out of 30 on busy cores.
- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and `scripts/clippy-elsewhere.py` (Windows and macOS, all targets) are clean. `cargo check --target x86_64-pc-windows-msvc` alone stops in the build script of `psm`, because there is no `cl` here; the script puts a stand-in there and covers more.
- `scripts/bench.py count` against a build of 0f7815811: every command within 0.1%, except `lint cold` +1.1% (limit 3%). The binary is 14 KB larger.
- As a user that is not root: honest_files, honest_fmt, left_files_fail, fmt_unchecked, kept_files_checked, unchecked_files, hostile_trees, scoped_files, mcp_unread, lint_locked_folder, cache_clean_together, ci_linters, ci_unchecked, agents, daemon, java_closed_files, proto_bare_system, ruby_built_in, rust_killed_fix pass. sql_dialects passes too. In rust_unchecked 68 of 70 pass; `rustup_installs_no_toolchain_unless_asked` needs `/root/.rustup` and `a_finding_in_included_documentation_is_shown_with_its_crate` needs the certificates of this container, which that user does not have. Both pass as root.
- The entries of the list were matched with the functions of `eval/gate.py` against the results of the sweep: each of the 107 entries is used, and no `fmt` row of my projects is left but the repaired ones.
- `cargo test --workspace --no-fail-fast`: run once over the whole workspace on the final code, with the doc tests; the test files of rasp-cli went in three parts next to each other, those of most other crates were started directly from the same build. No failure is left that comes from rasp. 97 tests failed only because their reference tools were missing here or had another version; with the versions that CI installs (Prettier 3.10.3 instead of 3.10.2, knip, vulture, ruff, oxlint, ripgrep) all pass but three. `help` and `help_short` in oxlint_parity see `Usage: <bin>`, because the npm package was compared and not the binary that CI downloads; `sorting_threads_and_stdin` in grep_parity sorts by creation time, which the musl build of ripgrep that I took refuses.

## Tests that ever failed

- `honest_left` (2 tests), with the first version of fix 2: it formatted a page with an element that is open across a control tag. The tests were right; the rule that each element must be closed came from them.
- `a_tag_in_a_conditional_comment_stays_whole`: found fault 1.
- `a_page_with_server_code_is_named` in `fmt_freemarker_velocity`: used `<%= name %>` as the example, see above.
- `a_check_that_could_not_read_a_file_tells_how_to_leave_it_out`: my own mistake, it expected that `-q` hides the line; `-q` keeps the whole list of files that were not checked.
- `a_run_that_is_asked_to_stop_puts_the_files_back` and `saves::the_text_from_before_is_never_lost_when_a_build_that_was_stopped_broke_a_page` in audit_fix: the first full run was started in the background of a shell, which makes programs ignore Ctrl-C, and these tests send it. Both pass when it is not ignored.
- The 97 tests that need reference tools, see above.

## Not tried

- macOS and Windows: only linted, not run.
- The sweep itself on this branch. I ran 0.1.6 and main on the pinned commits of 71 projects and this branch on the 14 template projects.
- Proton and mirai: no comparison of the formatted files with 0.1.6, which needs more than 5 minutes there.

## Left over

The branch `wip-sweep-fmt` still exists: the remote refuses its deletion from this session with HTTP 403. It holds the same code and an older draft of this report, so it can be deleted.

## Entries for `eval/wide.toml`

`eval/wide-new-sweep-fmt.toml`, 107 entries, each for one project, class and command, with file and message in the reason. The gate records no message and no tool for the classes "exit 1" and "error exit", so `message`, `tools` and `files` cannot narrow them. `command = "fmt"` also covers the second run. There is no entry for the six projects with lockfiles only, which `sweep-stable` repairs, and none for the 11 repaired template projects: when those rows come back, they are faults.


FIX READY 57bbdff0a4658d870aa22452e95bffa3e0131a46
