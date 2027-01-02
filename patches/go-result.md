# Go and C/C++: result

Commits on part-go (base 5a9b02bf, worktree /home/user/work/go/tree):
6cdd45de every type error of a Go package; 09f19f3d C file with many errors; 05a68bcb header with many errors; ae8342fd clippy follow-up (two flags became one value).

## Go, 26 projects, debug build of 6cdd45de (rasp-new)
| project | modules | go files | tool | rasp | tidy | cold | warm | no modules downloaded | subfolder | one file | planted | reachable for vet / for the compiler | rasp found | planted, second run the same | fixed one by one | restored |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| chi | 1 | 91 | 0 | 0 | 0 | ok | ok | ok (19 named) | ok | ok | 10 | 4 / 5 | 5 | ok | ok ok ok ok | ok |
| cli | 2 | 95 | 1 | 0 | 0 | ok | ok | ok (94 named) | ok | DIFF | 9 | 0 / 0 | 0 | ok | ok ok | ok |
| cobra | 1 | 36 | 0 | 0 | 0 | ok | ok | ok (36 named) | ok | ok | 10 | 4 / 8 | 7 | ok | ok ok ok ok | ok |
| errdefs | 2 | 12 | 0 | 0 | 0 | ok | ok | ok (8 named) | ok | ok | 5 | 1 / 5 | 5 | ok | ok ok | ok |
| fsnotify | 1 | 38 | 0 | 0 | 0 | ok | ok | ok (37 named) | ok | ok | 10 | 5 / 6 | 6 | ok | ok ok | ok |
| fzf | 1 | 94 | 1 | 0 | 0 | ok | ok | ok (93 named) | ok | ok | 10 | 0 / 3 | 3 | ok | ok ok | ok |
| gcfg | 1 | 26 | 0 | 0 | 0 | ok | ok | ok (0 named) | ok | ok | 11 | 7 / 8 | 8 | ok | ok ok | ok |
| gjson | 1 | 2 | 0 | 0 | 1 | ok | ok | ok (2 named) | ok | ok | 5 | 1 / 5 | 5 | ok | ok ok ok ok | ok |
| go-cmp | 1 | 42 | 7 | 7 | 0 | ok | ok | ok (1 named) | ok | ok | 11 | 6 / 7 | 7 | ok | ok ok ok ok | ok |
| go-internal | 2 | 105 | 8 | 8 | 0 | ok | ok | ok (64 named) | ok | ok | 11 | 2 / 3 | 3 | ok | ok ok ok ok | ok |
| go-isatty | 1 | 10 | 0 | 0 | 0 | ok | ok | ok (10 named) | ok | ok | 6 | 5 / 5 | 5 | ok | ok ok | ok |
| go-multierror | 1 | 14 | 0 | 0 | 0 | ok | ok | ok (0 named) | ok | ok | 5 | 1 / 5 | 5 | ok | ok ok ok ok | ok |
| gofumpt | 2 | 31 | 1 | 0 | 0 | ok | ok | ok (12 named) | ok | ok | 11 | 2 / 2 | 2 | ok | ok ok | ok |
| golang-lru | 2 | 14 | 0 | 0 | 0 | ok | ok | ok (2 named) | ok | ok | 10 | 3 / 7 | 7 | ok | ok ok | ok |
| goldmark | 1 | 85 | 0 | 0 | 0 | ok | ok | ok (11 named) | ok | ok | 11 | 1 / 1 | 1 | ok | ok ok | ok |
| gopsutil | 1 | 270 | 7 | 7 | 0 | ok | ok | ok (254 named) | ok | ok | 11 | 2 / 3 | 3 | ok | ok ok | ok |
| lo | 2 | 106 | 0 | 0 | 0 | ok | ok | ok (96 named) | ok | ok | 10 | 5 / 5 | 5 | ok | ok ok | ok |
| logrus | 1 | 57 | 0 | 0 | 0 | ok | ok | ok (57 named) | ok | ok | 9 | 4 / 4 | 4 | ok | ok ok | ok |
| mux | 1 | 17 | 0 | 0 | 0 | ok | ok | ok (0 named) | ok | ok | 6 | 5 / 5 | 5 | ok | ok ok ok ok | ok |
| pflag | 1 | 80 | 0 | 0 | 0 | ok | ok | ok (0 named) | ok | ok | 6 | 5 / 5 | 5 | ok | ok ok | ok |
| testify | 1 | 62 | 0 | 0 | 0 | ok | ok | ok (42 named) | ok | ok | 11 | 4 / 8 | 7 | ok | ok ok ok ok | ok |
| toml | 1 | 30 | 0 | 0 | 0 | ok | ok | ok (1 named) | ok | ok | 9 | 3 / 3 | 3 | ok | ok ok | ok |
| uuid | 1 | 23 | 0 | 0 | 0 | ok | ok | ok (1 named) | ok | ok | 5 | 1 / 5 | 5 | ok | ok ok ok ok | ok |
| vscode-go | 36 | 26 | 0 | 0 | 0 | ok | ok | ok (13 named) | ok | ok | 11 | 8 / 10 | 10 | ok | ok ok | ok |
| wire | 1 | 207 | 0 | 0 | 0 | ok | ok | ok (206 named) | ok | ok | 8 | 5 / 6 | 6 | ok | ok ok | ok |
| zap | 5 | 140 | 0 | 0 | 0 | ok | ok | ok (127 named) | ok | ok | 11 | 3 / 3 | 3 | ok | ok ok ok ok | ok |

planted 232; reachable for vet 87, for the compiler 127, rasp 125. cobra and testify: 8 against 7 in the list; the list is the union of vet and compiler, which place some generic errors in other columns. That reading is inferred, not looked up; the comparison by file and line found nothing missing.
The rest of the planted errors sit in packages that cannot be reached because an import is broken; rasp names those files as not reached.
Explained: cli (an embedded file was removed by the harness, so nothing loads: skipped with a note, exit 0), gofumpt (a testdata module that is not downloaded, named), errdefs and fzf (exit 2 from go.sum / rubocop on top of the findings).
fixed one by one: 4 steps in the first projects, 2 later.

## C and C++, 5 CMake projects, BASE binary (11 steps each: clean, planted, fixed, 30 errors, header broken / one source / back / gone, flag in the database set / gone)
| project | files | difference |
|---|---|---|
| tinyxml2 | 2 | only "30 errors": 19 told |
| cjson | 23 | only "30 errors": 10 told |
| yaml-cpp | 8 of the library | only "30 errors": 19 told |
| spdlog | 7 | only "30 errors": 19 told |
| benchmark | 8 of the library | only "30 errors": 19 told |
The sweep with the repaired binary was stopped before it began; the repair is proven by the tests only.

## Tests, last run before the format-only change in ae8342fd
clippy -p rasp-cli --all-targets -D warnings: clean. go_unchecked 51, go_parity 9, go_tidy_order 1, clang_tidy_commands 33, _headers 36, _includers 20, _sources 18, _timeout 4, cfamily_lint_parity 45, cfamily_lint_cache 1: all passed.
Failing before, passing after: every_type_error_is_told_and_not_only_the_first_of_each_package, the_compiler_is_asked_offline_and_only_about_broken_packages, a_type_error_beside_cgo_is_told_once, a_file_with_many_compile_errors_is_read_to_its_end.

## Not run
client_golang, go-sqlite3, bubbletea, certmagic, example, esbuild, x, redis; the instruction count (scripts/bench.py); the whole test suite; macOS and Windows; cfamily tests other than those above.

## Open points
1. Missing go:embed file or module: exit 0 with a note, `go vet` exits 1, and type errors in that package stay untold. Reproduction: a/a.go with `//go:embed gone.txt` and `var X int = "x"`. Looks deliberate.
2. Errors only the compiler knows (function without a body, go:embed without the import) in a package nobody imports: clean, as `go vet`.
3. External tests beside an internal test that cannot load: the file is named as not loaded, its type error is not told.
