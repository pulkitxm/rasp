**Red on release-0.1.11 at df2431b0:** the job "Format and lint", step "Test a build without the optional languages", test `a_manifest_that_may_hold_lychee_settings_reaches_the_links`. The code is right, the test expected a JavaScript file in a build without JavaScript. Repair: 990f1566 on `all-repairs-of-0-1-11`.

In work, 12:40 UTC. The state to take is `all-repairs-of-0-1-11` at 990f1566: release-0.1.11 at df2431b0, five small commits and that repair.

# Why the five commits behind the release line matter

They are not new repairs. They take back what "Count every folder that a manifest names in cached tasks" made worse than 0.1.10:

| Commit | Without it |
| --- | --- |
| 1d903a65 Leave a manifest that cannot lead out of its folder at once | `run warm` needs more than 3 % more instructions than 0.1.10 (CI measured +3.2 % on 09070229a, the job "No command gets slower" is red), `plan` +2.9 %. With it +1.4 % and +1.3 %. |
| 960e0a39 Never count a folder that the whole system or a person shares | react-native itself, with `/tmp` in its settings, is never cached any more. |
| 2f95e92b Keep the cache when something above a task cannot be understood | A project.json of Nx with a comment, or a variable in the Gradle settings above, switches the cache off for all tasks below. |
| 8cac6747 Read every TOML file above many packages once | Many crates parse the same files again. |
| 7ec94556 Try names of one tsconfig over several packages | A test only. |

# Known to be worse than 0.1.10, also with them

The first run in a large repository whose packages share one tsconfig: 200 libraries 0.5 s before and 8.1 s now, 500 libraries 1.3 s and 43.7 s, with tasks that do nothing. A cached run with 500: 0.13 s and 1.2 to 2.1 s. After each finished task all that is known about far folders is forgotten. This must be in the release notes.

# Tests so far

CI on 09070229a: 12,329 tests on Linux, 12,157 on macOS, Windows too. Two failed on each, `a_file_whose_comment_the_biome_style_would_drop_stays_as_written` and `a_named_value_of_an_empty_then_block_is_dropped_like_prettier`. Both are repaired since. The whole suite runs on 8cac6747 now.
