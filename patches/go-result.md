# go and cfamily, interim

- base binary, go: every error of `go vet -json` is there with its place, in all planted runs so far (cobra, mux, uuid, go-cmp, zap, testify, go-isatty, golang-lru, vscode-go, go-internal, errdefs, fsnotify, gopsutil, wire).
- FAULT 1 (go): vet stops at the first type error of a package nobody imports and the compiler at ten; rasp kept both silent. Repair in part-go (module.rs compile_errors), test `every_type_error_is_told_and_not_only_the_first_of_each_package`.
- FAULT 2 (c family): past the error limit of clang (20) the rest was dropped silently. Repair in part-go (cfamily.rs), test `a_file_with_many_compile_errors_is_read_to_its_end`.
- tool missing, failing, killed, silent, output cut: never clean (12 fake tools).

Commits on part-go: 09f19f3d Read a C file with many compile errors to its end;6cdd45de Tell every type error of a Go package and not only the first;
