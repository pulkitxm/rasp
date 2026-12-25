# rasp-cfamily

A formatter for C, C++ and Objective-C that aims to print byte for byte what `clang-format` 23.1.8 prints, in Rust, with no external program.

The formatting engine is a port of `clang/lib/Format` from LLVM 23.1.8. That code is part of the LLVM Project and is used under the Apache License 2.0 with LLVM Exceptions, see `LICENSE-LLVM`. Every ported file starts with a notice that names its origin and says it was changed. The POSIX regular expressions follow the `regcomp.c` that LLVM took from Henry Spencer and the University of California, see `LICENSE-REGEX`. The rest of the crate is under the MIT license, see `LICENSE-MIT`.

`PARITY.md` records how the output compares with the official binary.
