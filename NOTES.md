# Notes for the review of this branch

Decisions made on the way, each with its reason.

- **SQL findings that only 0.1.6 has.** Since #886 rasp reads a file that `ansi` cannot read in the dialect of its project.
  0.1.6 read such a file as `ansi`, lost its place and then asked for other indentation, spaces and case. Those findings are listed as known in `eval/wide.toml` with a count, so one more lost finding still fails the sweep.
- **Rules that read one column.** `AL02`, `AL09`, `CV03` and `ST08` now judge the columns of a templated file that hold no template part. They only report: a fix would rest on a stand-in for the template. A column is left alone when an earlier template part of its select may hide `FROM`, since it may then be a table. One case stays: a part right after an operator that holds both a value and `FROM`, as in `SELECT b + {{ c_and_from }}, t u`, is taken for a value.
- **`LT05` in `SET` statements and hints.** A line that is too long is reported again. rasp still changes nothing in it, since a break or a space there is part of the value.
- **`eval/gate.toml`** is that of main. The entries for #788 went away with #886.
- **`count` in `[[known]]`** counts lost findings per repo. A repo that was not compared keeps its entries and its counts.
- **Overlap.** The checks for private keys and links are also in #876. This branch holds the same commits and a few more.
- **clang-tidy findings that only 0.1.6 has.** Since #784 rasp reads a header with C++ in it, or with a `.cpp` file of the same name, as C++ (the next point has an exception), and a `.cu` file as CUDA. 0.1.6 read both as C and reported what C does not know, such as `unknown type name 'class'`, or a `const std::string &` parameter as a `const` one. clang-tidy itself gives these findings only when it reads the file as C.
- **Headers for C and C++ next to a `.cpp` file.** #784 reads such a header as C++. When all it has behind `__cplusplus` is `extern "C"`, rasp now reads it as C first, and as C++ when C finds an error that C++ does not. This gives back the warning `clang-diagnostic-visibility` in `sgemm.h` of ggml and stops 3 wrong findings of `modernize-deprecated-headers` in x64dbg, which ask for `<cstdint>` in a header for C.
- **`tiled.h` of ggml** uses `bool` without `<stdbool.h>`, so it does not compile as C on its own, and rasp keeps the result for C++. 5 true warnings `clang-diagnostic-visibility` stay lost in each of llama.cpp and whisper.cpp.
- **A repo where 0.1.6 gives no report** fails the sweep unless it has an entry. ghidra, metasploit-framework and swift have one, since `lint` of 0.1.6 can need more than the 600 seconds there.
