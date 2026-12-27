NOT SAFE yet: the review still runs. The repairs below are done, their tests pass, and each test fails without its repair.

# RV74: review of land-74

## Repairs on this branch, one commit each

1. `src/deep_json.rs`: a `//` comment also ends at U+2028 and U+2029. Before, `//` and U+2028 in front of many brackets in biome.json hid them from the count of the depth, and the run ended with a stack overflow.
2. `src/env/mod.rs`: references of a .env file that multiply each other stop at 1 MiB for the whole file. Before, a file of 60 short lines filled the memory.
3. `src/env/dotenv.rs`: a value without quotes ends at its first ` #`, also after a tab. Before, `A=1<tab># one #two` was read as a longer value.
4. `src/i18n/splice.rs`: the comment behind a YAML value stays when the value is filled in. Before, it was deleted.
5. `src/i18n/write.rs`: only whole, valid tags are written raw into Android strings, and `&` in an address becomes `&amp;`. Before, the file could become invalid XML.
6. `src/schema/yaml.rs`: a YAML file without any text holds nothing to check, as on main. The batch reported `null` against the schema.
7. `src/migrate/mod.rs`: names and lines of the project reach the terminal with their control characters shown. Before, they were sent raw.
8. `src/pipeline/init.rs`: the branch in the workflow of `rasp init --ci github` is written so that YAML and the patterns of GitHub read exactly that branch. Before, a name with an unusual sign gave a workflow that does not parse, and `+` or a leading `!` meant something else.
9. `crates/rasp-oxc-formatter-css/src/format.rs`: an unclosed bracket is named at once, also when comments or texts hold closing brackets. Before, 401 times `/*)*/(` in SCSS never ended.
10. `src/i18n/extract.rs`, `src/i18n/mod.rs`: `rasp i18n extract --check` fails when a text is left for a person (exit 1) or a file was not read (exit 2), and no longer says "no hardcoded strings" then. The fault is on main too; the batch adds one more way into it, "nested too deeply". Texts below a namespace that is built at runtime now count as well, which main let pass.
11. `src/i18n/mod.rs`: texts, keys and paths of `rasp i18n` reach the terminal with their control characters shown.
12. `src/fmt/depth.rs`: `clippy -D warnings` failed on the batch, for an assert without a message and a function of 121 lines. The job "Clippy" of the CI would have failed.
13. `src/fmt/depth/tests.rs`: a new test took the `cfg` line of the one below it, so the step "Test a build without the optional languages" did not compile.
14. `crates/rasp-write/src/room.rs`: a run that is killed between the creation of its folder in `.git/rasp-staged` and the lock in it left the folder behind for the next runs too. This is on main as well, and it made `tests/killed_runs.rs` fail once here.
15. `src/pipeline/mod.rs`, `src/hooks/run.rs`, `src/hooks/install.rs`, `src/loc/mod.rs`, `src/cli.rs`, `src/ruff_capture.rs`: names of tasks and hooks, findings inside `rasp run` and `rasp ci`, names of unknown options and paths of Python files in `rasp fmt --check` sent control characters raw. The batch promises in `tests/hostile_project.rs` that nothing of a project does; the test now covers these commands too. `rasp fmt --diff`, `rasp grep` and `rasp files` stay exact, as they are a patch or made for other programs.
16. `_typos.toml`: the Polish and German texts of the new `tests/i18n_written_files.rs` made the job "Spelling" fail with 14 errors. The file is on the list of such tests now.
17. `site/src/pages/docs/i18n.astro`: `rasp fmt --check` on rasp itself failed for this page (a union of two batches), so the job "rasp checks itself" would have failed.
