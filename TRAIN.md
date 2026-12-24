#853 IN
#857 IN
#862 CLOSE superseded by 9198b0dd9 it was merged into main on its own while this train was tested
#863 IN
#868 IN
#870 IN

The five that are left are merged and pushed. main moved during the work (#360, #783, #816, #848, #886, #862, #906), so main is merged into train-04 too. #783 already held the first step of #853; train-04 keeps the later version of #853. #886 rewrote part of the SQL check that #870 changes; both are combined. #816 and #868 both refuse a file in the place of a staged folder; one check with the wording of main is left.
#868 brings a workflow, first-run.yml, that runs one Linux job on pull requests touching src/tools or crates/rasp-write. It runs on the pull request of this train too.

TRAIN READY db143332e8ce8eb0d583c8756c66cdd061da5827
cargo fmt --all --check: pass. cargo clippy as in ci.yml (workspace with --all-targets, then the rasp-oxc crates and rasp-oxlint), -D warnings, Rust 1.101: pass. Every test binary of cargo test --workspace without the rasp-oxc crates and rasp-oxlint, with the parity tools of CI except swift-format: 492 binaries run on cb3c1147e, 4 failed. Two were real and are fixed in 8aa14171e (hooks_unstaged, one unit test of rasp); on that commit only the unit tests, hooks, hooks_unstaged, hooks_migrate_pre_commit, stopped_swaps, killed_runs, edited_meanwhile and sql_names were run again: pass. The other two fail only in this container: helper_memory_limit passes under an init that reaps at once, and the unreadable paths test of hostile_trees passes when not run as root. After 8aa14171e only #906 (workflow files) was merged. cargo test --no-default-features --bin rasp: 585 pass. Doc tests: pass. rasp --deny-warnings and rasp fmt --check on this repo: pass. npm ci and npm run build in site: pass; npm test in site: 168 pass, 1 cannot run here without WebKit (run before main was merged). scripts/bench.py count --limit 3 against main: pass, at most +1.6% (fmt warm). Not run here: Windows and macOS, the rasp-oxc crates' own tests, the fuzz step with 400 cases, first-run.py.
