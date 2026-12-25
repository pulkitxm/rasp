# Notes on how a `.h` file gets its language

Two designs met here. Where they disagreed, these choices were made:

- The first reading and the retries follow the rules on main. A header that compiles as C++ is clean, even with an `extern "C"` guard or a `.c` file of the same name. Its C errors still show through every C file that includes it.
- A `-std` in `ExtraArgs` that one language refuses settles the language. A refused reading is never kept.
- A C reading replaces a C++ one that has errors only if C sees the whole header: no `__cplusplus` in its text and no C++ file of the same name.
- `constexpr` and `nullptr` do not make a header C++, because C23 has them too.
- When a further reading crashes or runs out of time, the header is named as not checked, and it is read again on the next run.
