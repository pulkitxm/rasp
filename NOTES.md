# Notes on how a `.h` file gets its language

Two designs met here. Where they disagreed, these choices were made:

- The first reading and the retries follow the rules on main. A header that compiles as C++ is clean, even with an `extern "C"` guard or a `.c` file of the same name. Its C errors still show through every C file that includes it.
- A `-std` in `ExtraArgs` that one language refuses settles the language. A refused reading is never kept.
- A clean C reading replaces a C++ one that does not compile. When C++ only has errors such as narrowing, or C fails in a library, the C reading counts only if C sees the whole header: no `__cplusplus` in its text and no C++ file of the same name. For narrowing, no C++ file may include it either.
- `constexpr` and `nullptr` do not make a header C++, because C23 has them too.
- When a further reading, or the source that includes the header, crashes or runs out of time and no other reading is clean, the header is named as not checked, and it is read again on the next run.
