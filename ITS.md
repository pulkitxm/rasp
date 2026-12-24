# Lane: make #816, #806 and #807 ready to merge

Test (ubuntu-latest), Test (windows-latest) and Format and lint pass on the heads named here, except where noted, and each merges with main (50e2106b8) without a conflict.

- #816 (reconcile-1-621, 26a634aba): migrated hooks get a shebang filter. The test has a Dockerfile, a Makefile and an sh script next to a python script, all without extensions.
- #806 (fmt-twice-fast): fb3db3c7c was green in CI. Another session then pushed 0459aa1d6 (main merged, one site test changed). On Linux that head passes clippy and all 482 test programs, three of them only without root or with a process that collects orphans. Its own CI runs were cancelled on 2026-12-24 at 19:49 UTC together with those of other branches, before the test jobs ran, and were not started again, so it needs a new CI run before the merge; Windows is not confirmed for it. On fb3db3c7c "Audit pages in Chrome (ubuntu-latest)" failed once: a_killed_audit_leaves_no_process_and_no_folder found a left folder. The branch does not touch the audit, the same job passed on dart-safe, and it was not run again.
- #807 (prettier-safe, 5d7ca7392): main is merged.
- The Lighthouse, layout and Pages jobs of #816 and #806 were cancelled, not failed.
- wip-pr-fixes-1-g5: Ruby files that rasp fmt did not check are named. Its last commit is the report.

Found, not fixed:
- `type T = /* d */ (| a) | z;` fails a debug assertion in union_type.rs.
- `rasp lint t.inl` prints nothing and exits 0, although no linter read the file.
- `rubocop --version` for the cache key has no time limit.
- Below a nested .rubocop.yml an Exclude of the .rubocop.yml above it is lost.
