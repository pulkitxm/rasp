# Work report: the last parts of the old Terraform and Protocol Buffers branch

All four parts of `wip-infra-ready-2` (ebadd3def) are on this branch, with tests and a page. Nothing was dropped. That branch can be deleted.

| Part                                      | Where                                                                                | Page                                                                                |
| ----------------------------------------- | ------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------- |
| Rules across Terraform modules            | `crates/rasp-infra/src/tflint/own`, `src/tools/terraform.rs`                         | Languages (Terraform), `crates/rasp-infra/PARITY.md` "Own checks for Terraform"     |
| Removal of unused locals by `lint --fix`  | the same, `own/remove`                                                               | Languages, `rasp lint` guide, `PARITY.md` "Fix"                                     |
| `buf breaking` with the setting `against` | `crates/rasp-infra/src/buf/breaking`, `src/tools/proto_breaking.rs`, `proto_base.rs` | Languages (Protocol Buffers), `rasp lint` guide, Pipelines, `PARITY.md`, the schema |
| Scripts                                   | `scripts/terraform-cross.py`, `scripts/infra-parity.py --breaking`                   | `PARITY.md`                                                                         |

## Numbers

### buf breaking against the official buf 1.76.0

`python3 scripts/infra-parity.py WORK --breaking`: 28 public repositories, two real tags of each (`history` in `scripts/infra-corpus.json`), 2,128 files, all four categories, each in a folder of its own, against a branch, a tag and a folder.

- 23 folders in 21 repositories were compared. In 16 folders both programs stop, in 2 only buf stops, because of limits of its own.
- Identical findings for each of branch, tag and folder: FILE 550, PACKAGE 644, WIRE_JSON 185, WIRE 115. That is 1,494 for each form.
- Only official 0, only rasp 0, apart from two files that buf brings along itself (`google/protobuf/*.proto`): buf reports them as deleted, rasp counts them in its note. `PARITY.md` names this.
- About 13 s for one category with buf, 3.5 s with rasp.
- buf was only started by the script. rasp starts git and nothing else, without network.

### Rules across modules

- Random modules against `terraform validate` 1.17.3: 2,800 modules in four runs, no difference.
- 240 public repositories from the module mirror and Git checkouts of 86 of them (14,826 `.tf` files). In the checkouts the five rules that are on by default give 1,157 findings. 1,098 names were searched in the text of their folder and are declared nowhere, the other 59 were read by hand. Terraform itself names the same line for 412. For 192 it stops earlier or needs a registry.
- Two findings were false, both in one example of the ibm-cloud provider with a missing brace. They are fixed (fault 2) and a second run differs only by these two.
- The mirror leaves out symbolic links, so findings on names in linked files are only there. This is why the checkouts were taken.

### Removal of unused locals

- 86 checkouts: 1,446 values removed in 168 files of 160 folders. No comment was lost. 7 removed names are left, all in code that is commented out.
- `terraform validate` before and after in 147 folders: it could answer in 107. 100 are the same (18 valid, 82 with the same errors), 7 lost only an error inside the removed value, none has a new error. 40 cannot be initialised here, because registry.terraform.io is blocked.

## Faults and fixes

1. `rasp lint --fix --no-fix` changed files of the tools that rasp does not run through ruff or oxlint. Now the last of the two switches counts. This fault is on main too, tests `the_last_of_fix_and_no_fix_counts` and `a_diff_writes_nothing`. It is in the commit "Wire the Terraform rules, ...", because the removal of locals showed it.
2. A missing brace put a `variable` block into another block, and its uses became `terraform/unknown-reference`. Test `a_brace_that_is_missing_does_not_hide_what_is_declared`.
3. Deleted files of a module that could not be compared were lost (55 findings in the measurement). Test `deleted_files_of_a_module_that_cannot_be_compared_are_reported`.
4. A cached lint step of a pipeline did not see that the commit or the folder of `against` changed. Test `a_cached_lint_step_sees_the_folder_that_it_is_compared_with`.
5. A nested `rasp.toml` with `against` was not read when all `.proto` files beside it were deleted. Test `a_nested_config_is_compared_when_its_files_are_gone`.
6. Files that are behind a link now were not compared and nothing said so. A note names them now.
7. Main applies the fixes of ShellCheck and Dart rules with `--fix` also when `[rules]` turns the rule off, and the guide says so. The code that came over stopped that for every tool. Now it stops only the removal of locals. Test `a_rule_that_is_off_keeps_the_fix_of_shellcheck`. This is a commit of its own.

Fault 1 is on main. The others were in the old code that came over. Faults 3 to 6 are not commits of their own: they were fixed before the part they belong to was committed.

## Decisions

- `against` takes a folder when it is absolute or starts with `./` or `../`. Everything else is a name of git, so a folder called `main` never hides the branch.
- An import that no folder of the project has stops the comparison with exit 2, as buf does.
- `terraform/unused-output` and `terraform/unused-module` are off until `[rules]` or an override names them, because another repository can use a module.
- A `run` task of a pipeline does not know the commit of `against`. The page says so. How a cached step sees files outside its folder is the work of `leftover-shell-infra-c` and not repeated here.
- `.github/workflows/infra-parity.yml` is unchanged. It does not run `--breaking`.
- Two kinds of tests of the old branch were not taken over: some that depend on time ("searched quickly"), and those about folders outside the project, which `leftover-shell-infra-c` covers.
- The number of examples in `tests/config_schema.rs` for the page Languages went from 10 to 12, because the page has two more.

## Checks

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: clean. `rasp lint`, `rasp fmt --check` and `rasp spell` on the changed files have nothing new; five ruff findings in `scripts/infra-parity.py` are on main too, and the new script has the same finding about its file mode as the others.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`: clean. There is no Microsoft compiler here, so empty programs stood in for `cl.exe`, `ml64.exe` and `lib.exe`. The Rust code is checked, C code is not.
- Each new test 30 times with four threads while a release build or other tests used the other cores: `proto_breaking`, `terraform_modules`, `terraform_unused_locals`, `lint_fix_switches`, `buf_breaking`, `terraform_own` and the two new tests of `buf_scale`. No run failed.
- As a user that is not root: `honest_files` (26), `terraform_unused_locals` (11), `proto_breaking` (27), `terraform_modules` (3), `lint_fix_switches` (1), `scoped_files` (5), `hostile_trees` (4), and in the crate `buf_folders` (12), `buf_breaking` (77), `terraform_own` (30). All pass.
- `scripts/bench.py count` against ca7944cbe, built from the final code as in the job "No command gets slower": the largest change is lint warm with +1.3 %, then lint with +0.5 % and lint cold with +0.2 %. Everything else is between -0.3 % and +0.0 %. The binary is 0.7 % larger.
- After the merge of main `infra-parity.py --breaking` ran again from fresh clones, with a build of 8f35fb6fa. `terraform-cross.py` ran again with the final build, for 2,400 random modules and for the 86 checkouts. The numbers are the same.
- `cargo test --workspace --no-fail-fast`: 9,093 tests passed, 104 failed, 13 are ignored on main too. The failed tests are in 18 files and all come from this container, see below. They pass with the official tools installed as in `.github/actions/parity-tools`.
- After fault 7 was fixed, all 652 test files of `rasp-cli` ran once more with these tools: 1 test failed, `a_rule_that_is_off_fixes_nothing`, because the first form of that fix went too far. After the correction the 221 files with a test of `lint` or `--fix` ran again on the final code: 4,644 tests, none failed.

## Tests that failed, and why

- `committed_schema_matches_the_generated_one`: the schema did not have `against` yet. It was generated again.
- `every_documented_rasp_toml_example_validates`: the page has two more examples than the test expects. The number was changed.
- `a_diff_writes_nothing`: fault 1.
- `a_rule_that_is_off_fixes_nothing`: the first form of the fix for fault 7 went too far. Now only Terraform is left out.
- `nothing_outside_of_the_project_is_cut`: a fault of the test. Its temporary folder began with a dot, which rasp skips. It has a prefix now.
- `only_chosen_deleted_files_are_errors`: a fault of the test. It wrote a README.md, which needs lychee. It uses a text file now.
- `large_inputs_end_in_time` of the old branch passed, but it measured the clock, and its file ended with one syntax error before any rule ran. It is now `large_inputs_are_read_to_the_end` and checks the number of findings.
- Windows check: three helpers in `tests/terraform_unused_locals.rs` were unused there. They are only for unix now.
- 17 files of the workspace run (12 `deadcode_*`, `fmt_js_unformatted`, `grep_parity`, `oxlint_parity`, `ruff_parity`, `tflint_parity`): the official tool that they compare with was not installed. With it all pass.
- `cargo_ends_with_rasp_and_leaves_no_lockfile`: the run was started with `nohup`, so every child ignored SIGHUP, and the test sends SIGHUP. Without `nohup` it passes in 0.4 s, and with it alone it fails again.

## What could not be tried

- macOS and Windows: only the check above.
- Modules and providers from registry.terraform.io: the host is blocked here. So `terraform validate` could not start in 40 of 147 folders, and calls of remote modules, for which the rules report nothing, were not compared with Terraform.
- The comparison of the whole corpus with the official `tflint` was not repeated, because the port of its rules did not change. `tflint_parity`, `terraform_parity` and `proto_parity` pass with the official programs.
- `wip-infra-rest` could not be deleted: the server refuses it for this session (HTTP 403). It holds nothing that is not on `infra-rest` and can be deleted.

FIX READY e163a4c0a8601139af2c55e316663472ed4d7da5
