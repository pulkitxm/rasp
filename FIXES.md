# Go (GOL): `go-far`

rasp was run as a user runs it on 56 public Go projects and on small hand-made ones, and compared with `gofmt`, `go vet` and `go mod tidy -diff` of Go 1.27.5. On the public projects no finding of `go vet` was missing and none was wrong, before or after the changes. The hand-made cases (old and newer Go versions, no network, stale vendor folders, modules without packages, a Go named by a relative path) showed eight faults. Each is fixed in its own commit, with a test that fails without the fix.

Base: `c1f7ce4`, then the rest of `train-ci-parts`, then `main` at `2a97034`, which holds #982. The last merge changed no file.

## Faults and fixes

| # | Commit | Fault | Now | Test |
|--:|---|---|---|---|
| 1 | `f939680` | Offline, `go mod tidy -diff` still asked the checksum database over the network | No `go` command that lint starts uses the network without `--online` | `no_go_command_may_use_the_network` |
| 2 | `9c4f518` | "Needs a newer Go", exit 2, although that toolchain was already downloaded and `go vet` works | rasp uses the downloaded toolchain | `a_newer_go_that_was_downloaded_before_is_used` |
| 3 | `e2ea640` | With Go 1.18 or older, findings in files left out of the build were missing | They are told, and the files count as skipped | `a_go_whose_list_knows_no_fields_still_tells_which_files_are_built` |
| 4 | `bd79796` | With Go 1.20 or older, a modern `go.mod` was called invalid | "Needs a newer Go than the one here", with what to do | `a_go_mod_with_parts_that_only_a_newer_go_knows_needs_that_go` |
| 5 | `3219dd7` | The message about a stale `vendor` folder left out the command that repairs it | It ends with ``run `go mod vendor` `` | `an_old_vendor_folder_says_how_to_renew_it` |
| 6 | `1b37a43` | A module that only holds tools was never checked for tidiness, without a word | It is checked, or a warning says why not | `a_module_without_packages_is_still_checked_for_tidiness` |
| 7 | `9a525b7` | Findings in `third_party` and the like failed the run, although rasp said that it leaves the folder out | They are left out, unless the folder is named | `a_finding_in_a_folder_that_rasp_leaves_out_is_told_only_when_asked_for` |
| 8 | `e5fcec6` | A relative `RASP_GO` or `PATH` entry worked only for a module in the current folder | It works for every module | `a_go_named_from_the_current_folder_runs_in_every_module` |

How to see each fault with a rasp of the base:

1. `strace -f -e trace=connect rasp lint .` in a module whose `go.sum` lacks a line that `go mod tidy` needs: `go mod tidy -diff` connects to the checksum database although lint runs offline.
2. With Go 1.24.13 as `go`, Go 1.26.0 downloaded by `go` itself before and `go 1.26.0` in `go.mod`: `go vet ./...` works, `rasp lint` exits 2 and says that the module needs a newer Go.
3. `RASP_GO=<go 1.16.15> rasp lint` on a module with a self-assignment in `a_windows.go`: "no problems", exit 0, and a warning that `go list` did not say which files belong to the build. Go 1.18 and older do not know `go list -json=Fields`.
4. `RASP_GO=<go 1.20.14> rasp lint` on a module with `go 1.25.0`: "invalid go version '1.25.0': must match format 1.23", as if `go.mod` were wrong.
5. `rasp lint` on a module whose `vendor/modules.txt` is older than `go.mod`: the message ended before the command that repairs it.
6. `rasp lint` on a module that only holds tools (`go.mod` and `go.sum`, no Go file) with a stale line in `go.sum`: "no problems", exit 0, while `go mod tidy -diff` exits 1.
7. `rasp lint` on a module with a mistake in `third_party/dep/d.go`: the output says "Left out 1 folder by default: third_party" and still fails for a finding in it.
8. `RASP_GO=tools/go rasp lint .` with the module in a subfolder: "cannot run tools/go: it cannot start here, because it was built for another system". The same for a relative folder in `PATH`.

Choices made:

- Fault 1: `GONOSUMDB=*` and not `GOSUMDB=off`, because the latter makes Go refuse a toolchain that is already downloaded.
- Fault 2: rasp tries the newer Go only when Go itself said that it needs one, and only when `go version` without `GOTOOLCHAIN=local` answers offline. Nothing is downloaded.
- Fault 6: **please look at this one.** The test `a_go_module_that_cannot_be_vetted_keeps_the_findings_of_the_others` in `tests/honest_lint.rs` pins that a module without packages is not checked for tidiness, with a fake `go` that would call it untidy. Its `go.mod` has only a module and a Go version. The fix therefore covers only modules that have a `go.sum` or a `require`; that test is unchanged and passes. If silence was meant for every module without packages, drop this one commit.
- Fault 7: errors that stop the build (`govet/compile`) in such a folder are still told, because they explain why other files were not checked. A folder that is named on the command line is checked as before.

## Two tests that failed by chance

`a_file_that_is_not_built_here_and_cannot_be_read_is_named` and `a_left_out_go_file_stays_named_when_its_comment_is_fixed` in `tests/go_unchecked.rs` were there before and failed in 3 of 30 runs on busy cores. Go reads a folder through its package index once its files are more than two seconds old, and then also refuses files that are left out of the build. rasp reports what Go says, so the program is right and the tests depended on the speed of the machine. With a `go` that waits 2.3 seconds they failed every time. `d21a12d` turns the index off in these two tests. No other test of `go_unchecked` or `go_parity` depends on it.

## Projects

Every project was cloned at its newest commit with its modules downloaded, and linted three times: with everything there, with an empty module cache and no network, and without a `go` command. Linters for other languages were turned off. No run changed a file of a project.

- **go vet**: findings of `go vet -json ./...` in every module.
- **Before**, **After** and the two columns after them: findings the same as `go vet` / missing / extra, then `govet/compile` findings, `gomod/tidy` findings, Go files counted as skipped, failures and the exit code. Before is the base, after is this branch.
- **gofmt**: files that `rasp fmt` changed / files that `gofmt -w` changed / files that differ afterwards, first plain, then with `simplify` and `gofmt -s`. All files that differ lie in `vendor` folders, which rasp leaves out by default.

| Project | Commit | Go files | Modules | go vet | gofmt | Before | After | After, no downloads | After, no Go |
|---|---|--:|--:|--:|---|---|---|---|---|
| a-h/templ | 9a0eb3c1ff | 468 | 22 | 0 | 0/0/0, 0/0/0 | 0/0/0, 0, 0, 37, 15, exit 2 | 0/0/0, 0, 0, 37, 15, exit 2 | 0/0/0, 0, 0, 269, 5, exit 2 | 0/0/0, 0, 0, 376, 1, exit 2 |
| charmbracelet/x | fa93e2400d | 395 | 53 | 0 | 11/11/0, 11/11/0 | 0/0/0, 7, 1, 25, 0, exit 1 | 0/0/0, 7, 1, 25, 0, exit 1 | 0/0/0, 7, 0, 343, 0, exit 1 | 0/0/0, 0, 0, 395, 1, exit 2 |
| coredns/coredns | 16061b8e58 | 814 | 1 | 0 | 0/0/0, 0/0/0 | 0/0/0, 0, 0, 27, 0, exit 1 | 0/0/0, 0, 0, 27, 0, exit 1 | 0/0/0, 0, 0, 789, 0, exit 1 | 0/0/0, 0, 0, 814, 1, exit 2 |
| cue-lang/cue | 95018159ac | 925 | 2 | 0 | 0/0/0, 0/0/0 | 0/0/0, 0, 0, 28, 0, exit 0 | 0/0/0, 0, 0, 28, 0, exit 0 | 0/0/0, 0, 0, 839, 0, exit 0 | 0/0/0, 0, 0, 925, 1, exit 2 |
| dgraph-io/badger | 78b99b8b0f | 110 | 1 | 19 | 0/0/0, 0/0/0 | 19/0/0, 0, 0, 6, 0, exit 1 | 19/0/0, 0, 0, 6, 0, exit 1 | 0/19/0, 0, 0, 109, 0, exit 0 | 0/19/0, 0, 0, 110, 1, exit 2 |
| docker/cli | ede7277a05 | 2973 | 0 | 0 | 0/35/35, 0/44/44 | 0/0/0, 0, 0, 690, 0, exit 0 | 0/0/0, 0, 0, 690, 0, exit 0 | 0/0/0, 0, 0, 690, 0, exit 0 | 0/0/0, 0, 0, 690, 0, exit 0 |
| dominikh/go-tools | 8371db75e9 | 1015 | 2 | 0 | 18/18/0, 22/22/0 | 0/0/0, 0, 1, 427, 0, exit 1 | 0/0/0, 0, 1, 427, 0, exit 1 | 0/0/0, 0, 0, 927, 0, exit 0 | 0/0/0, 0, 0, 1013, 1, exit 2 |
| ent/ent | b6e63f7bfd | 2341 | 4 | 2 | 4/4/0, 4/4/0 | 2/0/0, 0, 0, 23, 0, exit 1 | 2/0/0, 0, 0, 23, 0, exit 1 | 1/1/0, 0, 0, 2281, 0, exit 1 | 1/1/0, 0, 0, 2341, 1, exit 2 |
| etcd-io/bbolt | eeed89ecca | 126 | 1 | 1 | 0/0/0, 0/0/0 | 1/0/0, 0, 0, 20, 0, exit 1 | 1/0/0, 0, 0, 20, 0, exit 1 | 0/1/0, 0, 0, 105, 0, exit 0 | 0/1/0, 0, 0, 126, 1, exit 2 |
| etcd-io/etcd | f85a0b355c | 1097 | 14 | 0 | 0/0/0, 0/0/0 | 0/0/0, 0, 0, 29, 0, exit 0 | 0/0/0, 0, 0, 29, 0, exit 0 | 0/0/0, 0, 0, 1038, 0, exit 0 | 0/0/0, 0, 0, 1097, 1, exit 2 |
| fatedier/frp | e49351ca3d | 477 | 1 | 0 | 0/0/0, 0/0/0 | 0/0/0, 0, 0, 15, 0, exit 0 | 0/0/0, 0, 0, 15, 0, exit 0 | 0/0/0, 0, 0, 430, 0, exit 0 | 0/0/0, 0, 0, 477, 1, exit 2 |
| fsnotify/fsnotify | 20b1e15ef3 | 38 | 1 | 0 | 0/0/0, 1/1/0 | 0/0/0, 0, 0, 20, 0, exit 0 | 0/0/0, 0, 0, 20, 0, exit 0 | 0/0/0, 0, 0, 36, 0, exit 0 | 0/0/0, 0, 0, 38, 1, exit 2 |
| gin-gonic/gin | 27797b1555 | 105 | 1 | 0 | 0/0/0, 0/0/0 | 0/0/0, 0, 0, 6, 0, exit 0 | 0/0/0, 0, 0, 6, 0, exit 0 | 0/0/0, 0, 0, 99, 0, exit 0 | 0/0/0, 0, 0, 105, 1, exit 2 |
| go-chi/chi | 7a71d40988 | 91 | 3 | 0 | 0/0/0, 0/0/0 | 0/0/0, 0, 0, 19, 0, exit 0 | 0/0/0, 0, 0, 19, 0, exit 0 | 0/0/0, 0, 0, 19, 0, exit 0 | 0/0/0, 0, 0, 91, 1, exit 2 |
| go-delve/delve | 3dec383142 | 1286 | 1 | 0 | 12/33/21, 15/38/23 | 0/0/0, 0, 0, 276, 0, exit 1 | 0/0/0, 0, 0, 276, 0, exit 1 | 0/0/0, 0, 0, 276, 0, exit 1 | 0/0/0, 0, 0, 521, 1, exit 2 |
| go-git/go-git | fbc7276a92 | 779 | 1 | 0 | 1/1/0, 1/1/0 | 0/0/0, 0, 0, 57, 0, exit 0 | 0/0/0, 0, 0, 57, 0, exit 0 | 0/0/0, 0, 0, 740, 0, exit 0 | 0/0/0, 0, 0, 779, 1, exit 2 |
| go-gl/glfw | d41da22a95 | 118 | 3 | 0 | 0/0/0, 0/0/0 | 0/0/0, 0, 0, 118, 0, exit 0 | 0/0/0, 0, 0, 118, 0, exit 0 | 0/0/0, 0, 0, 118, 0, exit 0 | 0/0/0, 0, 0, 118, 1, exit 2 |
| go-gorm/gorm | ead4e04ba7 | 162 | 2 | 2 | 1/1/0, 1/1/0 | 2/0/0, 1, 1, 57, 0, exit 1 | 2/0/0, 1, 1, 57, 0, exit 1 | 0/2/0, 1, 0, 135, 0, exit 1 | 0/2/0, 0, 0, 162, 1, exit 2 |
| go-kit/kit | 78fbbceece | 256 | 1 | 8 | 10/10/0, 12/12/0 | 8/0/0, 0, 0, 13, 0, exit 1 | 8/0/0, 0, 0, 13, 0, exit 1 | 0/8/0, 0, 0, 236, 0, exit 0 | 0/8/0, 0, 0, 256, 1, exit 2 |
| go-task/task | 4c185856d6 | 165 | 1 | 0 | 0/0/0, 0/0/0 | 0/0/0, 0, 0, 6, 0, exit 0 | 0/0/0, 0, 0, 6, 0, exit 0 | 0/0/0, 0, 0, 151, 0, exit 0 | 0/0/0, 0, 0, 165, 1, exit 2 |
| golang/crypto | 9fdfd382df | 282 | 9 | 0 | 1/1/0, 4/4/0 | 0/0/0, 0, 0, 34, 0, exit 0 | 0/0/0, 0, 0, 34, 0, exit 0 | 0/0/0, 0, 0, 112, 0, exit 0 | 0/0/0, 0, 0, 282, 1, exit 2 |
| golang/dep | f13583b555 | 648 | 0 | 0 | 23/236/213, 25/238/213 | 0/0/0, 0, 0, 356, 0, exit 0 | 0/0/0, 0, 0, 356, 0, exit 0 | 0/0/0, 0, 0, 356, 0, exit 0 | 0/0/0, 0, 0, 356, 0, exit 0 |
| golang/freetype | e2365dfdc4 | 22 | 0 | 0 | 10/10/0, 10/10/0 | 0/0/1, 0, 0, 22, 0, exit 1 | 0/0/1, 0, 0, 22, 0, exit 1 | 0/0/1, 0, 0, 22, 0, exit 1 | 0/0/1, 0, 0, 22, 0, exit 1 |
| golang/net | 75aa760ea8 | 712 | 1 | 0 | 1/1/0, 4/4/0 | 0/0/0, 0, 0, 285, 0, exit 0 | 0/0/0, 0, 0, 285, 0, exit 0 | 0/0/0, 0, 0, 586, 0, exit 0 | 0/0/0, 0, 0, 712, 1, exit 2 |
| golang/protobuf | d9faf07d20 | 51 | 1 | 449 | 0/0/0, 4/4/0 | 449/0/0, 0, 1, 0, 0, exit 1 | 449/0/0, 0, 1, 0, 0, exit 1 | 0/449/0, 0, 0, 49, 0, exit 0 | 0/449/0, 0, 0, 51, 1, exit 2 |
| golang/text | 346443b15d | 432 | 1 | 0 | 0/0/0, 19/19/0 | 0/0/0, 0, 0, 70, 0, exit 0 | 0/0/0, 0, 0, 70, 0, exit 0 | 0/0/0, 0, 0, 83, 0, exit 0 | 0/0/0, 0, 0, 432, 1, exit 2 |
| golang/tools | 505531a880 | 2028 | 5 | 0 | 15/15/0, 32/32/0 | 0/0/0, 0, 0, 557, 0, exit 0 | 0/0/0, 0, 0, 557, 0, exit 0 | 0/0/0, 0, 0, 1394, 0, exit 0 | 0/0/0, 0, 0, 2028, 1, exit 2 |
| gonum/gonum | 59d9820db4 | 1382 | 1 | 3 | 12/12/0, 12/12/0 | 3/0/0, 0, 0, 35, 0, exit 1 | 3/0/0, 0, 0, 35, 0, exit 1 | 3/0/0, 0, 0, 111, 0, exit 1 | 0/3/4, 0, 0, 1382, 1, exit 2 |
| google/go-cloud | d349328a79 | 302 | 10 | 4 | 0/0/0, 0/0/0 | 4/0/0, 0, 0, 4, 0, exit 1 | 4/0/0, 0, 0, 4, 0, exit 1 | 4/0/0, 0, 0, 282, 0, exit 1 | 4/0/0, 0, 0, 302, 1, exit 2 |
| google/gopacket | b7d9dbd15a | 218 | 1 | 4 | 72/72/0, 90/90/0 | 4/0/0, 0, 0, 33, 0, exit 1 | 4/0/0, 0, 0, 33, 0, exit 1 | 0/4/0, 0, 0, 218, 0, exit 1 | 0/4/0, 0, 0, 218, 1, exit 2 |
| google/wire | 9c25c9016f | 207 | 1 | 0 | 71/71/0, 71/71/0 | 0/0/0, 0, 0, 199, 0, exit 0 | 0/0/0, 0, 0, 199, 0, exit 0 | 0/0/0, 0, 0, 206, 0, exit 0 | 0/0/0, 0, 0, 207, 1, exit 2 |
| gorilla/mux | db9d1d0073 | 17 | 1 | 0 | 0/0/0, 0/0/0 | 0/0/0, 0, 0, 0, 0, exit 0 | 0/0/0, 0, 0, 0, 0, exit 0 | 0/0/0, 0, 0, 0, 0, exit 0 | 0/0/0, 0, 0, 17, 1, exit 2 |
| grafana/k6 | b1c03a003d | 3434 | 4 | 1 | 0/52/52, 0/64/64 | 1/0/0, 1, 0, 5, 0, exit 1 | 1/0/0, 1, 0, 5, 0, exit 1 | 1/0/0, 0, 0, 8, 0, exit 1 | 1/0/0, 0, 0, 918, 1, exit 2 |
| grpc/grpc-go | 698819aca0 | 1105 | 11 | 0 | 0/0/0, 0/0/0 | 0/0/0, 0, 0, 19, 0, exit 0 | 0/0/0, 0, 0, 19, 0, exit 0 | 0/0/0, 0, 0, 1028, 0, exit 0 | 0/0/0, 0, 0, 1105, 1, exit 2 |
| hajimehoshi/ebiten | ec712765df | 960 | 2 | 80 | 0/0/0, 0/0/0 | 80/0/0, 0, 0, 342, 0, exit 1 | 80/0/0, 0, 0, 342, 0, exit 1 | 0/80/0, 0, 0, 820, 0, exit 0 | 0/80/0, 0, 0, 960, 1, exit 2 |
| junegunn/fzf | 1ae21f2e1d | 92 | 1 | 0 | 0/0/0, 0/0/0 | 0/0/0, 0, 0, 16, 0, exit 0 | 0/0/0, 0, 0, 16, 0, exit 0 | 0/0/0, 0, 0, 91, 0, exit 0 | 0/0/0, 0, 0, 92, 1, exit 2 |
| libgit2/git2go | 4b14d29c20 | 90 | 1 | 0 | 4/4/0, 6/6/0 | 0/0/0, 0, 0, 90, 0, exit 0 | 0/0/0, 0, 0, 90, 0, exit 0 | 0/0/0, 0, 0, 90, 0, exit 0 | 0/0/0, 0, 0, 90, 1, exit 2 |
| mattn/go-sqlite3 | a75ed3e5ac | 92 | 1 | 0 | 0/0/0, 0/0/0 | 0/0/0, 0, 1, 56, 0, exit 1 | 0/0/0, 0, 1, 56, 0, exit 1 | 0/0/0, 0, 1, 56, 0, exit 1 | 0/0/0, 0, 0, 92, 1, exit 2 |
| mikefarah/yq | 37b2d746c4 | 295 | 1 | 0 | 0/0/0, 0/0/0 | 0/0/0, 0, 0, 17, 0, exit 0 | 0/0/0, 0, 0, 17, 0, exit 0 | 0/0/0, 0, 0, 295, 0, exit 0 | 0/0/0, 0, 0, 295, 1, exit 2 |
| mvdan/sh | 43f11140a9 | 92 | 2 | 0 | 0/0/0, 0/0/0 | 0/0/0, 0, 0, 8, 0, exit 0 | 0/0/0, 0, 0, 8, 0, exit 0 | 0/0/0, 0, 0, 56, 0, exit 0 | 0/0/0, 0, 0, 92, 1, exit 2 |
| nats-io/nats-server | 1644187440 | 260 | 1 | 0 | 1/1/0, 2/2/0 | 0/0/0, 0, 0, 39, 0, exit 0 | 0/0/0, 0, 0, 39, 0, exit 0 | 0/0/0, 0, 0, 213, 0, exit 0 | 0/0/0, 0, 0, 260, 1, exit 2 |
| opencontainers/runc | e1a1ad5b5b | 883 | 1 | 0 | 0/9/9, 0/10/10 | 0/0/0, 0, 0, 14, 0, exit 0 | 0/0/0, 0, 0, 14, 0, exit 0 | 0/0/0, 0, 0, 14, 0, exit 0 | 0/0/0, 0, 0, 184, 1, exit 2 |
| pkg/errors | 87f8819acf | 10 | 0 | 0 | 6/6/0, 6/6/0 | 0/0/0, 0, 0, 10, 0, exit 0 | 0/0/0, 0, 0, 10, 0, exit 0 | 0/0/0, 0, 0, 10, 0, exit 0 | 0/0/0, 0, 0, 10, 0, exit 0 |
| prometheus/node_exporter | c6e43ff023 | 205 | 1 | 0 | 0/0/0, 0/0/0 | 0/0/1, 0, 0, 60, 0, exit 1 | 0/0/1, 0, 0, 60, 0, exit 1 | 0/0/1, 0, 0, 204, 0, exit 1 | 0/0/1, 0, 0, 205, 1, exit 2 |
| quic-go/quic-go | 9b5d6680b0 | 447 | 3 | 0 | 0/0/0, 0/0/0 | 0/0/0, 0, 0, 22, 0, exit 0 | 0/0/0, 0, 0, 22, 0, exit 0 | 0/0/0, 0, 0, 360, 0, exit 0 | 0/0/0, 0, 0, 447, 1, exit 2 |
| redis/go-redis | dd653819f7 | 644 | 32 | 0 | 6/6/0, 6/6/0 | 0/0/0, 0, 25, 6, 1, exit 2 | 0/0/0, 0, 25, 6, 1, exit 2 | 0/0/0, 0, 0, 537, 0, exit 0 | 0/0/0, 0, 0, 644, 1, exit 2 |
| restic/restic | c1812b9fb6 | 572 | 1 | 0 | 0/0/0, 0/0/0 | 0/0/0, 0, 0, 53, 0, exit 1 | 0/0/0, 0, 0, 53, 0, exit 1 | 0/0/0, 0, 0, 561, 0, exit 1 | 0/0/0, 0, 0, 572, 1, exit 2 |
| shirou/gopsutil | e2839b8280 | 265 | 1 | 7 | 0/0/0, 0/0/0 | 7/0/0, 0, 0, 201, 0, exit 1 | 7/0/0, 0, 0, 201, 0, exit 1 | 0/7/0, 0, 0, 247, 0, exit 0 | 0/7/0, 0, 0, 265, 1, exit 2 |
| sirupsen/logrus | 4d34fabd0c | 53 | 1 | 0 | 0/0/0, 0/0/0 | 0/0/0, 0, 0, 5, 0, exit 0 | 0/0/0, 0, 0, 5, 0, exit 0 | 0/0/0, 0, 0, 53, 0, exit 0 | 0/0/0, 0, 0, 53, 1, exit 2 |
| spf13/cobra | 7e34714457 | 36 | 1 | 0 | 0/0/0, 0/0/0 | 0/0/0, 0, 0, 1, 0, exit 0 | 0/0/0, 0, 0, 1, 0, exit 0 | 0/0/0, 0, 0, 36, 0, exit 0 | 0/0/0, 0, 0, 36, 1, exit 2 |
| sqlc-dev/sqlc | 2ab9f17a14 | 3657 | 4 | 0 | 2/2/0, 5/5/0 | 0/0/0, 0, 0, 692, 0, exit 0 | 0/0/0, 0, 0, 692, 0, exit 0 | 0/0/0, 0, 0, 2149, 0, exit 0 | 0/0/0, 0, 0, 3657, 1, exit 2 |
| stretchr/testify | 87a7b9d576 | 62 | 2 | 0 | 0/0/0, 1/1/0 | 0/0/0, 0, 0, 6, 0, exit 0 | 0/0/0, 0, 0, 6, 0, exit 0 | 0/0/0, 0, 0, 42, 0, exit 0 | 0/0/0, 0, 0, 62, 1, exit 2 |
| tetratelabs/wazero | 403749ff39 | 583 | 3 | 13 | 0/0/0, 0/0/0 | 13/0/0, 0, 0, 57, 0, exit 1 | 13/0/0, 0, 0, 57, 0, exit 1 | 11/2/0, 0, 0, 488, 0, exit 1 | 11/2/0, 0, 0, 583, 1, exit 2 |
| uber-go/zap | 4892335e05 | 142 | 5 | 0 | 0/0/0, 0/0/0 | 0/0/0, 0, 0, 1, 0, exit 0 | 0/0/0, 0, 0, 1, 0, exit 0 | 0/0/0, 0, 0, 128, 0, exit 0 | 0/0/0, 0, 0, 142, 1, exit 2 |
| veandco/go-sdl2 | 7f43f67a3a | 92 | 1 | 0 | 28/28/0, 29/29/0 | 0/0/1, 1, 0, 91, 0, exit 1 | 0/0/1, 1, 0, 91, 0, exit 1 | 0/0/1, 1, 0, 91, 0, exit 1 | 0/0/1, 0, 0, 92, 1, exit 2 |
| zeromicro/go-zero | d507376209 | 1067 | 2 | 3 | 6/6/0, 6/6/0 | 3/0/0, 0, 0, 11, 0, exit 1 | 3/0/0, 0, 0, 11, 0, exit 1 | 2/1/0, 0, 0, 1001, 0, exit 1 | 2/1/0, 0, 0, 1067, 1, exit 2 |

The extra findings are right, in code that `go vet` does not reach: `golang/freetype` has no `go.mod`, `sysctl_openbsd_amd64.go` of `node_exporter` is left out of the build on Linux, and `go vet` stops at a load error in `go-sdl2`. The findings that are missing with an empty module cache or without Go need types. rasp says so: it counts those files as skipped and prints a warning, or exits 2 when there is no Go.

The failures in `a-h/templ` (15 modules) and `redis/go-redis` (1 module) are right as well: `go vet` refuses the same modules with "updates to go.mod needed", and rasp repeats that with its remedy.

The numbers before and after are equal, because the faults show with setups that these clones do not have. One thing changed: for `mvdan/sh`, and for `cue-lang/cue` with an empty module cache, rasp now warns that it could not check whether `internal/tools/go.mod` is tidy. Before, it said nothing (fault 6).

The formatter was also compared directly on 435,985 Go files (these projects and the module cache): same bytes for every file and the same files refused, with and without `-s`.

## Known differences (documented or judged right, not changed)

- `go vet` runs for a whole module, so naming one file also shows findings elsewhere in its module.
- `[files] exclude` does not apply to findings of `go vet`: the page on configuration says that `rasp lint` uses it only for Python. `[[overrides]]` works.
- Files outside a module or left out of the build are checked without types and count as skipped.
- Modules that are not downloaded make a warning and skipped files, and exit code 0.
- With `GO111MODULE=off` and a `go.mod`, the check for tidiness fails and rasp exits 2.
- Which one of several packages without their C headers is named (`go-gl/glfw`) changes from run to run, as with `go vet`.

## For others

Nothing found outside the files of this area.

## Checks

On the final tree, on Linux:

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and `cargo check --no-default-features`: pass.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`: passes. There is no Windows C compiler here, so empty stand-ins for `cc` and `ar` took its place. Nothing was linked or run.
- `cargo test --workspace --no-fail-fast` with the versions of the parity tools that CI uses for Go, ruff, ripgrep, oxlint, knip, vulture and prettier: 8,927 passed, 0 failed, 13 ignored.
- With the eight fixes switched off together, exactly their eight tests failed, each with the fault it is about.
- `tests/go_unchecked.rs` (all 48 tests) and the unit tests of `golang` ran 30 times each, 18 processes at once on 4 cores, at a load of about 96: no failure.
- As a user that is not root: `honest_files`, `go_unchecked`, `go_parity`, `honest_lint`, `fmt_unchecked`, `hostile_trees`, `scoped_files` and `lint_engine_failures` pass. In `honest_lint_real` 36 tests about Rust and CUDA fail for that user, because `cargo` lies in the home folder of root here; they pass as root.
- `scripts/bench.py count`, with builds as in CI: no command changed by more than 0.1%, the binary grew by 15,808 bytes. The head was built before the last merge of `train-ci-parts`, which touches only `rasp-write` and `rasp watch`.
- The columns "After" were measured before fault 6 was narrowed to modules with a `go.sum` or a `require`.

## What could not be tried

- macOS and Windows: no test ran there; only `cargo check` for Windows.
- The other tests that take a permission away (`ci_linters`, `daemon`, `java_closed_files`, `ruby_built_in`, `sql_dialects`, `watch`) ran only as root. This branch does not touch their code.
- Eight more projects were cloned but not compared, for want of disk space: buildah, opentelemetry-go, wails, tinygo, consul, buildkit, knative/serving and skaffold.
- `--online` with a real download of modules through rasp was not compared.
- `libgit2/git2go` was only checked without types, because its C library is not here; `go vet` cannot check it here either.

FIX READY 055cde7673fc014c36c2b0f4fb19c46010ab4cab
