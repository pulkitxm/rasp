#780 IN
#783 CLOSE superseded by 38ac41b1f already merged into main on its own
#784 IN
#798 IN
#799 IN
#807 IN
TRAIN READY 5a9bdbde11d4ffadd6314b2d24fd4969fc7b597e
Run on Linux with rust 1.101.0, on this head unless said otherwise: `cargo fmt --all -- --check` ok; `cargo clippy --workspace --all-targets --locked --exclude 'rasp-oxc-*' --exclude rasp-oxlint -- -D warnings` ok; `cargo clippy --locked -p 'rasp-oxc-*' -p rasp-oxlint -- -D warnings` ok; the test binaries of `cargo test --workspace --locked --exclude 'rasp-oxc-*' --exclude rasp-oxlint`, run one by one with the parity tools of CI except swift-format: 532 binaries built at 66a544867 (after it only four workflow files and tests/config_schema.rs changed), 530 passed at once, config_schema failed on a wrong count, fixed in the last commit and 12 of 12 pass on this head, atomic_writes failed only because my runner passed on ignored signals and 4 of 4 pass with `cargo test` on this head; hostile_trees was run apart, 4 of 4 pass as an ordinary user (as root one of its tests fails, because root can read unreadable files); doc tests ok (there are none); `cargo test --locked --no-default-features --bin rasp` 608 passed; `PROPTEST_CASES=400 cargo test --locked --test fuzz_fmt` 21 passed; `rasp --deny-warnings` no problems; `rasp fmt --check` ok; `python3 scripts/licenses.py --check`, `python3 scripts/test_licenses.py`, `scripts/check-version.sh` and the eval unit tests ok; in site/ `npm ci && npm run build` ok, 256 pages. Not run: macOS, Windows, swift-format parity.
