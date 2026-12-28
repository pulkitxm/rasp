# Parity with clang-format

Reference tool: clang-format 23.1.8. Formatting has to be byte-identical, with the style files the projects really use.

## Status on 2026-12-22

| Measure                                                                                                      | Value                                                          |
| ------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------- |
| Real files compared                                                                                          | 7,278 from 62 repositories                                     |
| Identical                                                                                                    | 7,278                                                          |
| Different                                                                                                    | 0                                                              |
| Snippets from the unit tests of clang-format, in 7 predefined styles and 100 random option sets              | 48,182 identical, 0 different                                  |
| Files below 200 KB where the result of `rasp fmt` equals clang-format run until its output no longer changes | 7,202                                                          |
| Speed                                                                                                        | 0.96 times the CPU time of one run of clang-format, see below  |
| Size added to the binary                                                                                     | 1.0 MB for the formatter on 88.8 MB, Linux x86-64, without LTO |

4,195 of the 7,202 files below 200 KB needed changes and 2,895 were already formatted. On the other 112 both tools stop with the same message, because the style file does not cover Objective-C or has a key twice. Another 76 files are between 200 KB and 5.6 MB.

`rasp fmt` uses the crate. clang-format is no longer downloaded or started, and `tests/cfamily_parity.rs` compares 9 files in 20 styles with the official binary.

The numbers of the files and snippets in this table come from the state before rasp began to keep code as listed under "Where rasp differs on purpose". The second set of files below was measured after it.

## Speed

The files of the second set below on 4 cores, three runs each, with an empty rasp cache. clang-format got the 18,545 C, C++, CUDA and Objective-C++ files, and rasp also looked at the other files of the folder:

| Command                                           | Wall time    | CPU time     |
| ------------------------------------------------- | ------------ | ------------ |
| `rasp fmt --check`                                | 155 to 189 s | 402 to 435 s |
| `clang-format`, 4 processes, 32 files per process | 61 to 66 s   | 240 to 259 s |

rasp does more passes than clang-format: it formats a changed file again until nothing changes and compares the code before and after. The table comes from the state before files with many `#if` branches became faster.

Since then, `scripts/cfamily-parity.py` measures the CPU time of the formatter alone on 8,681 of these files, on 2026-12-24: 91.0 s for rasp, until nothing changes and with its check, and 94.9 s for one run of clang-format. One run of rasp without the check takes 49.5 s. On 2026-12-28, built with LTO, it is 48.3 s for rasp, until nothing changes and with its check, and 108.1 s for one run of clang-format. `doctest.h` alone took 35 s of the first number on a busier machine, because its macros need two long searches. `src/sysdep.c` of emacs, with 288 combinations of branches, took more than a minute and now takes 1.6 s. One run of clang-format takes 3.4 s.

On 2026-12-27 the whole command `rasp fmt --check` on the 2,217 files of `fs` in the Linux kernel, with the `.clang-format` of the kernel, an empty rasp cache and five runs each in turn on 4 cores: 17.9 to 19.6 s of CPU time for rasp, 33.4 to 35.9 s for rasp before that day, and 16.2 to 21.1 s for one run of clang-format, with 4 processes and 32 files per process. On one core it is 14.9 to 16.5 s for rasp and 15.4 to 16.2 s for clang-format.

On 2026-12-28 the whole command `rasp fmt --check`, built with the release profile, against one run of clang-format with 4 processes and 32 files per process. Medians of 20 runs each in turn on 4 cores, with an empty rasp cache:

| Files                | rasp, wall and CPU time | clang-format, wall and CPU time |
| -------------------- | ----------------------- | ------------------------------- |
| Linux fs, 700        | 1.58 s, 5.01 s          | 1.87 s, 5.48 s                  |
| Linux include, 1,200 | 0.90 s, 3.16 s          | 1.19 s, 3.88 s                  |
| Linux net, 500       | 1.18 s, 3.62 s          | 1.41 s, 4.18 s                  |
| git, 992             | 1.73 s, 6.59 s          | 1.94 s, 7.35 s                  |
| rocksdb, 400         | 0.50 s, 1.62 s          | 1.29 s, 4.86 s                  |
| godot, 900           | 1.67 s, 6.30 s          | 3.99 s, 14.15 s                 |
| llvm and clang, 500  | 1.62 s, 4.56 s          | 3.65 s, 8.68 s                  |

Without LTO the formatter needs a third more time, and is slower than clang-format on `fs`.

clang-format reads a file once for every combination of its `#if` branches, and so does rasp. `lib/common/xxhash.h` of zstd has 3,360 combinations: one run of clang-format 23.1.8 takes 68 s. Many combinations show the same code, because a nested `#if` is only there in one branch of the outer one. When all runs together would read more than 2,000,000 tokens, rasp does the first run of those that show the same code and leaves out the others. That file takes 1.7 s then, until nothing changes and with its check. In rare cases a run that was left out would have moved a line that goes on in another branch by a column, or laid out a call of a macro from the `Macros` option that starts in one branch and ends in another.

## Files left out

- `rasp fmt` does not format `.m` files. The extension is shared with MATLAB, and rasp never sent them to clang-format. The comparison above includes 317 of them, through the crate.
- One file is not UTF-8 (`deps/tre/tests/retest.c` in redis). rasp reads only UTF-8 text.
- Four files are not in the count, because both tools run out of memory on them at 11 GB: the two copies of the single header `json.hpp`, `simdjson.h` and one generated CUDA kernel in flashinfer. rasp stops at the limits of `[limits]` in `rasp.toml` and leaves the file as it is.
- On one snippet clang-format crashes.

## Where rasp does more than one run of clang-format

clang-format is not stable: its output can change when it runs again. rasp repeats the formatting until nothing changes, so a second run never changes a file.

- 50 of the 7,202 files and 64 snippets need more than one run. In all of them the result is the text that clang-format itself settles on.
- On two of these files (`rb.h` in redis and `dc395x.h` in linux) clang-format switches between two layouts for ever. rasp takes the shorter one, or the one that sorts first when both have the same length.
- On one snippet clang-format never settles. rasp reports it and leaves it as it is.

Before a file is written, rasp compares the tokens, comments and includes before and after. Before the rules under "Macros" were added, this refused none of the 7,202 files. It refused 27 snippets, all of them mistakes of clang-format 23.1.8 that change the code:

| Snippets | Mistake                                                        | Example                                                        |
| -------- | -------------------------------------------------------------- | -------------------------------------------------------------- |
| 10       | `<<<` in C++ is split into three operators                     | `a <<< b` becomes `a < < < b`                                  |
| 6        | without a space before assignments, `&` and `=` are joined     | `f(const A &) & = delete` becomes `f(A const &) &= delete`     |
| 6        | an include on a broken line, or two on one line, is torn apart | `#include \` with `"a.h"` on the next line loses the backslash |
| 5        | a line after a `#` inside braces is pulled into the directive  | `{# comment`, then `key: value}` becomes one line              |

Two more, found by hand:

- With `SpacesInAngles: true`, the CUDA call `kernel<<<n, m>>>(x)` becomes `kernel< < < n, m > > >(x)`.
- With a `Macros` entry, a comment between a macro and its `;` swallows the `;`.

## Where rasp differs on purpose

- clang-format replaces every comment on the same line after the `}` of a namespace by `// namespace name`, also a `TODO` or a link. rasp changes only a comment that says nothing but which namespace ends. Any other comment stays as written.
- `clang-format` splits a file path in a macro or an include, such as `#define P <my-x/b.h> // x`, into `<my - x / b.h>`. rasp keeps it.
- With `RemoveParentheses`, the arguments of a macro keep their parentheses. clang-format turns `MOCK_METHOD(int, Foo, (int), (override))` into code that does not compile. A name without lowercase letters, or with a part in capitals as in `Py_GCC_ATTRIBUTE`, counts as a macro.
- With `RemoveParentheses`, the parentheses in `Widget w((Gadget()));` stay. Without them the line declares a function. The parentheses in `A<b, (c > d), e>` stay too, because the `>` would end the template arguments, and so do those of `return (x);` in a lambda with `-> decltype(auto)`.
- With `RemoveSemicolon`, the `;` after `auto f = SOME_MACRO(int i) { ... };` stays, and so does the one after a macro with a body that no result type precedes, as in `TEST(a, b) { ... };`. The macro can stand for a lambda or a type.
- An escape with braces, such as `\N{LATIN SMALL LETTER E}` or `\x{1f}`, is never split over two strings.
- With `InsertBraces` and `RemoveBracesLLVM`, the braces around a call of a macro stay as written, see "Macros" below.
- With `RemoveParentheses`, the parentheses around an argument stay when it has a comma between braces, angles or brackets in it, as in `assert((v == F{1, 2}));`. If the name is a macro, the comma would end the argument.
- With `RemoveParentheses`, a second pair of parentheses stays in a later member initialiser and after a comma of a declaration when the inner part ends in `)` or `]`, as in `A() : a(1), b((f(1))) {}`. The same text can declare a function.
- With `QualifierAlignment`, a qualifier never moves across a comment, or across a macro of the same file that is no plain type. With `#define ptr int *`, `ptr const p` and `const ptr p` are two different types.
- With `QualifierAlignment: Right`, `const vector<int>q;` becomes `vector<int> const q;`. clang-format writes `constq`.
- With `QualifierAlignment: Left`, `enum X const e` stays as it is. clang-format writes `enum const X e`, which is not valid.
- With `EnumTrailingComma: Insert`, no comma is added after a macro that lists the values, as in `enum F { LIST(X) }` or `enum F { LIST(X) LIST2(X) }`, or after a macro of the same file that ends with a comma or is empty.
- With `InsertBraces`, a body gets no braces when a part of it is under `// clang-format off` or matches `OneLineFormatOffRegex`. clang-format adds the opening brace without the closing one. The same goes for a body that ends inside an `#if`, where clang-format closes the brace in only one of the branches. When an `else` follows a body and an `#if` splits an `if` in that body, the body gets no braces either, because the `else` could belong to another `if` in the other branch.
- With `RemoveBracesLLVM`, braces stay when a directive such as `#endif` is on the line before the opening one. The `if` in front of it may be in one branch only.
- With `RemoveBracesLLVM`, a pair of braces stays when one of the two is under `// clang-format off`. clang-format removes only the other one.
- With `RemoveSemicolon`, the `;` after a type behind a macro stays, as in `ALIGNED16(struct) Foo { ... };` and `DECL(Foo) : Base { ... };`. Without it the code does not compile. A name in capitals counts as a macro here, and so does any macro of the same file. A function that starts with a macro of the same file keeps its `;` too. It also stays after a constructor whose name has only capitals.
- With `RemoveParentheses`, a second pair of parentheses stays when an `#if` puts other code beside it, as in `if ((a && b)` with `|| c)` in the branch.
- With `EnumTrailingComma`, no comma changes before an `#include` that ends the list of values, before an `#else` or `#elif`, or when a value in another `#if` follows.
- With `RemoveBracesLLVM`, `else{return 2;}` becomes `else return 2;` over two lines. clang-format writes `elsereturn 2;`.
- A `using` that is the body of an `if` or a loop is never sorted together with the next one, and `using` declarations keep their order when one of them names what another one brings in, as in `using q::E;` and `using E::x;`. clang-format sorts both, and another function can be called.
- `using` declarations also keep their order when a macro of the file has one of their names, and a repeated one stays when its comment or its list of names differs.
- `#include` lines in the middle of code keep their order, such as the values of an array, the body of a function or of a class, the arguments of a call, and a statement that is not finished yet. Order matters there. Includes are sorted at the top level of a file, in a namespace and in `extern "C"`. rasp follows `#if` branches and macros of the same file that open or close a brace. It cannot see the macros of other files, a macro that gets its brace from another one defined further down, or a value that starts in a macro, as in `#define TABLE(x) int x[] =`. After a function whose braces are in different `#if` blocks, includes further down in the file keep their order too.
- Numbers with a suffix of the program, such as `1000000_x`, keep their spelling with `IntegerLiteralSeparator` and `NumericLiteralCase`. The code behind the suffix can read the digits.
- With `EnumTrailingComma`, an enum in the body of a macro stays as it is. Its last value may come from the arguments, as in `enum n { __VA_ARGS__ }`.
- With `QualifierAlignment: Right`, the `const` of `const x = 5;` stays in front, because `x` is not a type there.
- With `BasedOnStyle: Google`, raw strings such as `R"pb(...)pb"` and `R"cc(...)cc"` stay as they are. clang-format changes their text, and so what the program reads or prints. They are formatted when `.clang-format` has its own `RawStringFormats`.
- A comment on the line of the `}` that ends a namespace stays apart, as in `/* end of a */ }`. clang-format writes a second `// namespace a` behind it.
- With `NumericLiteralCase` and `IntegerLiteralSeparator`, numbers in directives without an expression stay, such as `#line 10000` and `#pragma warning(disable : 10000)`.
- With `RemoveBracesLLVM`, the braces around the body of a loop before an `else` stay when an `if` in it could take the `else`, as in `if (a) for (;;) { if (b) c(); } else d();`. clang-format removes them.
- With `RemoveBracesLLVM`, braces that hold only a declaration stay in `.c`, `.h` and `.m` files. C does not allow `if (a) int x = 1;`.
- With `InsertBraces` and `RemoveBracesLLVM`, a body with a stray `;` after it, as in `if (a) { b(); };`, stays as written.
- With `QualifierAlignment`, a qualifier right after `*`, `&` or `&&` never moves. In `char **FAR *const x`, clang-format moves the `const` behind the name.
- With `RemoveParentheses`, every macro that the file defines keeps the parentheses in its arguments, also when it has no parameters, as in `#define dt decltype`, and also inside a lambda or a block in an argument.
- With `RemoveParentheses`, a second pair of parentheses stays around a call that hands a macro of the file on by name, as in `if ((APPLY(QUOTE)))`, when that macro quotes its argument.
- With an older `Standard`, what is newer stays in one piece, such as `u8"a"`, `u8'a'`, `U"a"`, `"a"_s`, `1'000'000` and `<=>`. clang-format puts blanks into them.
- A comment is never joined with one from before an `#if` or another directive. clang-format can move its first words behind the `#ifdef`.
- With `InsertBraces`, a statement with an attribute other than `[[likely]]` and `[[unlikely]]` gets no braces, as in `if (a) [[gnu::cold]] b();` or `if (a) __attribute__((cold)) b();`, and neither does one with several groups of attributes or one behind `do`. The attribute would belong to the braces, or stop belonging to them. An attribute alone, as in `if (a) [[fallthrough]];`, does get braces, unless it is `[[likely]]` or `[[unlikely]]`.
- With `RemoveBracesLLVM`, braces behind such an attribute stay, and so do braces around a declaration or an `asm` behind `[[likely]]` and around a statement that starts with an attribute in square brackets, unless the attribute is all there is.
- With `RemoveSemicolon`, a semicolon stays when a directive stands between it and the function, or in front of the opening brace.
- With `RemoveBracesLLVM`, braces around a block with a comment behind it stay, as in `while (a) { { b(); } // c`.
- With `EnumTrailingComma: Insert` and braces on their own line, the comma goes behind the last value and not behind an `#endif`.
- A comment that starts without a space, as in `//(a`, is never broken before a word that starts with `!`, `/` or `:`, and with `SpacesInLineCommentPrefix` the space in `// ! a` stays. `//!` would start a documentation comment.
- With `IntegerLiteralSeparator`, a number at the start of a line that a backslash continues gets its separators. clang-format tears the line apart.
- A comment is never broken right after a backslash, since the backslash would join the next line to it.
- With `NumericLiteralCase`, numbers in the file names of includes and of `__has_include` stay as they are, and so do the suffixes `I8` to `I64` when digit separators are added.
- The text of `_Pragma("...")` is never split into two strings.
- Two equal includes in a row become one only when they name a header. Files such as `x.def` can be included twice for a reason.
- With `KeepFormFeed`, which the GNU style sets, clang-format copies a form feed before a comment into every line of that comment. Each copy makes the next run move the comment by one more column. rasp writes the form feed once, where it was.
- In a few files clang-format moves the text inside comments by some spaces on every run, for ever. When 16 runs in a row change nothing else, rasp writes the text from before them.
- An unclosed call or one with too many arguments, around a call of the same macro of the `Macros` option, as in `T(T(a);`, makes clang-format run for ever. rasp formats it.
- Code that is nested so deep that it needs more than 64 MB of stack is reported and left as it is. clang-format crashes on it.
- An Objective-C interface with a `MacroBlockEnd` macro and no `MacroBlockBegin` macro makes clang-format run for ever. rasp formats it.

## Macros

A formatter sees the call of a macro and not the code it stands for. clang-format changes braces, spaces and lines around it all the same, and each of the three can change the program.

**Braces.** `if (x) BOTH(a, b);` means one thing without braces and another with them when `BOTH` holds two statements. Under `InsertBraces` and `RemoveBracesLLVM`, clang-format adds and removes these braces. rasp keeps them as they are around a statement that

- starts with a macro defined in the same file, or with a name in capitals that the file does not define,
- cannot be the call of a function: it has no semicolon, a block follows it, or an argument has a semicolon in it,
- has a call or a name in capitals in it with neither a semicolon nor an operator after it, as in `return LOG(x)` on a line of its own,
- uses, anywhere in it, a macro of the same file whose body has a semicolon, a statement or a bracket without its partner,
- has a preprocessor line and one of the cases above in it, or
- comes right before a macro that goes on with it: one of the same file whose body starts with `else`, `catch` or, after a `do`, `while`, or an unknown name in capitals with `ELSE`, `ELIF`, `CATCH`, `EXCEPT` or `FINALLY` in it.

The macros that the style names in `ForEachMacros` and `IfMacros` count as loops and conditions. A macro from a header whose name is written like that of a function, such as `list_add(a, b);`, looks like a function. rasp treats it as one, so its braces can change.

**Quoted text.** `#define S(x) #x` turns its argument into a string, so `S(a+b)` and `S(a + b)` are two different strings. rasp keeps the spaces in the arguments of every macro of the same file that quotes them, and no option that rewrites code, such as `NumericLiteralCase`, touches them. A line may still end where there was a space, since that gives the same string. This holds for `#__VA_ARGS__`, for a macro that hands its argument to one that quotes it, for one that is passed on by name, as in `LIST(NAME)`, for a name such as `#define M CAT(F, _n)` that stands for a quoting macro, and for the body of a macro that is quoted that way. The words after an `#include` that a macro completes are kept in the same way. `SPECSPEC(Normal, non-virtual)` in doxygen is one of these: clang-format makes `non - virtual` of it. Spaces around a `##` in the body of a macro are free, because the parts are joined before the text is made; only after a comma, as in `, ##__VA_ARGS__`, they stay. In `LIST(NAME)` the body of `NAME` gets its own layout, unless a macro of the file calls `NAME` inside of an argument that is quoted. The calls around a name that is passed on keep their arguments too, from the inside outwards, up to the first call that cannot hand a name on, such as one of a plain function. A macro from a header that quotes its argument, such as `assert`, cannot be told from a function. The text it prints can change, as it does with clang-format.

**Joined names.** With `#define REG(n) reg_##n`, the argument of `REG(10000)` becomes a part of a name. No option that rewrites code touches such an argument, also when it reaches the `##` through other macros of the file, and no number in a macro that is handed on to one of them. The same goes for a number beside `##` in the body of a macro, as in `#define V(x) x##10000`.

**Line numbers.** When formatting would move a `__LINE__`, or a call of a macro of the same file that uses it, to another line, the file is reported and left as it is. A directive that only asks for the name of such a macro, as `#ifndef assert`, `#undef assert` and `defined(assert)` do, reads no line number. A macro from a header can use `__LINE__` as well, and most ways to log or to assert something do. rasp does not refuse a file for those, because that would refuse nearly every C++ project. It does not look for `__builtin_LINE()`, `std::source_location::current()` or a `__LINE__` that `##` puts together either. To format such a file all the same, put `// clang-format off` before the first line above the `__LINE__` that formatting would add or remove, and `// clang-format on` after it. Or list the file in `.clang-format-ignore` to have it skipped.

`scripts/cfamily-quoted-text.py` writes random programs of macros that quote, paste and call each other, formats them, and compares the strings that `gcc -E` makes of them. It runs every night.

Before rasp writes a file, it compares the result with the original under the same rules. The rules find macros with one piece of code in both places, so a macro that they do not see is missed by both. A quoting macro named like a directive (`#define ifdef S`), or written once as `\u00e9` and once as `é`, is one of these.

## Projects with their own style files

A second set of 19,983 files comes from the source packages of 145 projects in Ubuntu 26.04 that ship a `.clang-format`, up to 150 files per project, each formatted with the style files of its project.

| Result                                                                     | Files  |
| -------------------------------------------------------------------------- | ------ |
| Identical to clang-format run until its output no longer changes           | 19,480 |
| Both tools stop with the same message about the style file                 | 425    |
| A comment after a namespace is kept, see above                             | 58     |
| The arguments of a macro or the path in an include are kept, see above     | 3      |
| clang-format needs more than 16 runs, and its next run keeps the rasp text | 9      |
| clang-format never settles, and only spaces in comments differ             | 3      |
| Refused, because clang-format changes the code                             | 1      |
| MATLAB files named `.m`, which `rasp fmt` does not format                  | 4      |

The refused file is `src/init.c` of mimalloc. It has a comment inside a broken `#if` line, and clang-format pulls words of the comment into the condition.

100,000 broken files, made from the files of this set with random edits, gave no crash and no file that changes on a second run. One in six kept the style of its project, the others ran under five option sets that rewrite code. Every night `tests/broken_code.rs` breaks the C, C++ and Objective-C files of its fixtures 2,000,000 times with new seeds, in four parts.

The table comes from the state before the rules under "Macros" were complete. Of these files, 8,681 from 64 projects were measured again with them. The workflow `C family parity` repeats this comparison, and [parity/known.txt](parity/known.txt) lists every file that differs, with the hash of its text, or is refused:

| Result                                                                                                                            | Files |
| --------------------------------------------------------------------------------------------------------------------------------- | ----- |
| Identical to clang-format run until its output no longer changes                                                                  | 8,422 |
| Both tools stop with the same message about the style file                                                                        | 150   |
| Refused, because a `__LINE__` would move                                                                                          | 50    |
| Emacs files with a form feed before a comment: 21 equal the first run of clang-format without the copied form feeds, 3 the second | 24    |
| Text or braces of a macro, or a comment after a namespace, kept as written                                                        | 23    |
| Includes keep their order after an unfinished statement, in a template with `@NAME@` placeholders and in an excerpt               | 2     |
| Only the layout of comments differs, in files where clang-format does not settle within a few runs                                | 10    |

## Correct code that is refused

The check stops these files, because clang-format changes their code. These are the cases known so far, besides the `__LINE__` rule above. They are named, left as they are, and the run exits with 2:

- Trigraphs such as `??=` and `??/` next to code that has to move.
- With `RemoveParentheses`, parentheses after a macro from a header that stands for `else`.
- With `InsertBraces`, a label in front of a block or of `;` as the body of an `if` or a loop, as in `if (a) b: { c(); }`, and bodies nested more than about 110 levels deep.
- With `CompactNamespaces`, a line comment behind two namespaces on one line when a third one starts on the next line, as in `namespace a { namespace b { // c`.
- With `InsertBraces`, a condition that comes from a macro with its parentheses, as in `if COND f();`.
- `#define A\` with `(x)` at the very start of the next line.
- A namespace that gets its `{` from a macro, when includes and a function with parameters come first in it.
- A path in angle brackets with `//` in it, as in `#include <a//b.h>`.
- `__asm` instructions without braces and without a semicolon, as in `__asm mov eax, 1`, with a statement on the next line.
- `<<<` and `>>>` as shifts in CUDA files, as in `a<<<b>>1`.
- With `RemoveBracesLLVM`, a body in a lambda that starts in two branches of an `#if` and ends after it.
- More than about 125 macro calls in a row without semicolons and with several on a line, as in `X(0) X(1) X(2)`. Each run of clang-format moves only one of them to its own line, and rasp stops after 128 runs.
- Includes in a comment that starts behind code, when their order changes.
- Files whose lines end in a bare carriage return and that define macros.

## Causes of differences

None known.

The checks of clang-tidy are a separate study: [CLANG_TIDY.md](CLANG_TIDY.md).

## Next

- Check the clang warnings and `bugprone` checks of [CLANG_TIDY.md](CLANG_TIDY.md) against the official tool before any of them is ported. None is started.

## Repositories

The files of each repository are picked by the hash of their path, up to 120 per repository.

| Repository               | Stars  | Commit         | Style file    | Files | Identical |
| ------------------------ | ------ | -------------- | ------------- | ----- | --------- |
| torvalds/linux           | 257532 | `c912c0c963de` | yes           | 120   | 120       |
| tensorflow/tensorflow    | 200291 | `56ff9075c6a4` | yes           | 120   | 120       |
| Genymobile/scrcpy        | 158797 | `3d624f8bab12` | none, so LLVM | 120   | 120       |
| ggml-org/llama.cpp       | 140151 | `cbaade73f347` | yes           | 120   | 120       |
| react/react-native       | 127195 | `6699960b46e3` | yes           | 120   | 120       |
| electron/electron        | 124460 | `54b8578b4db6` | yes           | 120   | 120       |
| godotengine/godot        | 122642 | `bcce1d90c2db` | yes           | 120   | 120       |
| microsoft/terminal       | 105717 | `0d7bbd04b477` | yes           | 120   | 120       |
| bitcoin/bitcoin          | 92514  | `b391b5ce5bf1` | in subfolders | 120   | 120       |
| opencv/opencv            | 92130  | `ca4c606f96a7` | none, so LLVM | 120   | 120       |
| obsproject/obs-studio    | 81413  | `8057a2e642bd` | yes           | 120   | 120       |
| redis/redis              | 78101  | `2ed6dc78a332` | in subfolders | 119   | 119       |
| tesseract-ocr/tesseract  | 78032  | `86c6c547f937` | yes           | 120   | 120       |
| ocornut/imgui            | 77579  | `0774d9816289` | none, so LLVM | 107   | 107       |
| protocolbuffers/protobuf | 72258  | `662e8c190ec6` | yes           | 120   | 120       |
| FFmpeg/FFmpeg            | 70096  | `e33b59575e3d` | none, so LLVM | 120   | 120       |
| git/git                  | 64896  | `dec13ab65fd1` | yes           | 120   | 120       |
| WerWolv/ImHex            | 56411  | `d07e36650676` | none, so LLVM | 119   | 119       |
| ClickHouse/ClickHouse    | 51666  | `0943b262e763` | yes           | 120   | 120       |
| nlohmann/json            | 51155  | `8b44d8c2e39f` | none, so LLVM | 119   | 119       |
| grpc/grpc                | 45522  | `c71593104a1f` | yes           | 120   | 120       |
| duckdb/duckdb            | 44243  | `1855fd574e9a` | yes           | 120   | 120       |
| curl/curl                | 43883  | `9fd1c2a1a646` | none, so LLVM | 120   | 120       |
| php/php-src              | 42028  | `1619b80bcad7` | in subfolders | 120   | 120       |
| aseprite/aseprite        | 41723  | `d961cbb156bd` | yes           | 120   | 120       |
| hyprwm/Hyprland          | 41032  | `f8f942563774` | yes           | 120   | 120       |
| google/googletest        | 39909  | `784e0bed0964` | yes           | 120   | 120       |
| google/leveldb           | 39639  | `29465588d3df` | yes           | 120   | 120       |
| google-ai-edge/mediapipe | 38271  | `67251e976f74` | none, so LLVM | 120   | 120       |
| FreeCAD/FreeCAD          | 36784  | `f8df2d86f668` | yes           | 120   | 120       |
| raysan5/raylib           | 36072  | `bb2c3a0dae54` | none, so LLVM | 120   | 120       |
| nginx/nginx              | 34573  | `85d351d17423` | none, so LLVM | 120   | 120       |
| SerenityOS/serenity      | 34101  | `8a1b92ca2186` | yes           | 120   | 120       |
| telegramdesktop/tdesktop | 33977  | `84e9aba253d7` | none, so LLVM | 120   | 120       |
| meta/rocksdb             | 32438  | `679fae075c43` | yes           | 120   | 120       |
| openssl/openssl          | 31764  | `6bff038d4c7b` | yes           | 120   | 120       |
| karpathy/llm.c           | 31757  | `f1e2ace65149` | none, so LLVM | 59    | 59        |
| meta/folly               | 30589  | `ab42fe727a92` | in subfolders | 120   | 120       |
| gabime/spdlog            | 29942  | `c8143c8df9ba` | yes           | 120   | 120       |
| ml-explore/mlx           | 29579  | `ea48aa88718d` | yes           | 120   | 120       |
| envoyproxy/envoy         | 29429  | `41dddb2e5244` | yes           | 120   | 120       |
| mongodb/mongo            | 28761  | `f7dd60b54d18` | yes           | 120   | 120       |
| libuv/libuv              | 27393  | `40cb258b5cdb` | none, so LLVM | 120   | 120       |
| fmtlib/fmt               | 26026  | `3c181ab82609` | yes           | 76    | 76        |
| SDWebImage/SDWebImage    | 25608  | `c3ad5e1a9bf5` | none, so LLVM | 120   | 120       |
| lvgl/lvgl                | 25438  | `3c5c764b6cef` | none, so LLVM | 120   | 120       |
| v8/v8                    | 25383  | `824aaa98c3c5` | yes           | 120   | 120       |
| simdjson/simdjson        | 24913  | `23287e0e839a` | yes           | 119   | 119       |
| blender/blender          | 24100  | `69822c6ed19f` | yes           | 120   | 120       |
| timescale/timescaledb    | 23995  | `dc8715d7935b` | yes           | 120   | 120       |
| postgres/postgres        | 23278  | `dee477fc3c25` | none, so LLVM | 120   | 120       |
| xbmc/xbmc                | 21656  | `09900b8f953f` | yes           | 120   | 120       |
| RPCS3/rpcs3              | 20669  | `717274790b95` | yes           | 120   | 120       |
| realm/realm-swift        | 16610  | `0c068fefaf25` | none, so LLVM | 120   | 120       |
| FLEXTool/FLEX            | 14664  | `dac6130e0c7a` | yes           | 120   | 120       |
| Instagram/IGListKit      | 13092  | `dc22d6399fc1` | none, so LLVM | 120   | 120       |
| deepseek-ai/DeepEP       | 10542  | `009ee50ae7f0` | none, so LLVM | 81    | 81        |
| sparkle-project/Sparkle  | 10092  | `ffb97ede285c` | yes           | 120   | 120       |
| TextureGroup/Texture     | 8184   | `d8aa8c796dd7` | yes           | 120   | 120       |
| flashinfer-ai/flashinfer | 7155   | `521ab0f3b76a` | yes           | 119   | 119       |
| KhronosGroup/MoltenVK    | 5964   | `5189f8de86ec` | none, so LLVM | 120   | 120       |
| meta/componentkit        | 5735   | `7344753038fb` | none, so LLVM | 120   | 120       |

## Ubuntu source packages

| Package                 | Version                                      | Files |
| ----------------------- | -------------------------------------------- | ----- |
| abseil                  | `20260107.0-4`                               | 150   |
| aom                     | `3.13.1-2`                                   | 150   |
| apache-arrow            | `23.0.1-9`                                   | 150   |
| assimp                  | `6.0.4+ds-1build1`                           | 150   |
| audacity                | `3.7.7+dfsg-1`                               | 97    |
| bear                    | `3.1.6-2build1`                              | 132   |
| benchmark               | `1.9.1-1build1`                              | 96    |
| binaryen                | `120-4build1`                                | 150   |
| blender                 | `5.0.1+dfsg-1ubuntu1`                        | 150   |
| boost1.88               | `1.88.0-1.4ubuntu4`                          | 150   |
| bpfcc                   | `0.35.0+ds-1ubuntu2`                         | 150   |
| bpftrace                | `0.25.0-1ubuntu1`                            | 150   |
| bullet                  | `3.24+dfsg-5`                                | 150   |
| catch2                  | `3.7.1-0.6`                                  | 150   |
| ccache                  | `4.12.3-1`                                   | 150   |
| ceph                    | `20.2.0-0ubuntu2`                            | 150   |
| clazy                   | `1.17-2`                                     | 150   |
| cli11                   | `2.6.1+ds-1`                                 | 103   |
| conmon                  | `2.1.13+ds1-2`                               | 33    |
| cpp-httplib             | `0.26.0+ds-2ubuntu3`                         | 17    |
| cpprest                 | `2.10.19-6`                                  | 150   |
| criu                    | `4.2-1ubuntu2`                               | 150   |
| cura-engine             | `1:5.0.0-5ubuntu2`                           | 150   |
| cxxopts                 | `3.3.1-1`                                    | 7     |
| dnf5                    | `5.4.0.0-1`                                  | 150   |
| doctest                 | `2.4.12-1`                                   | 66    |
| dolphin-emu             | `2512+dfsg-3`                                | 150   |
| doxygen                 | `1.15.0+ds1-1ubuntu3`                        | 150   |
| drogon                  | `1.9.11+ds-1`                                | 150   |
| emacs                   | `1:30.2+1-2ubuntu1`                          | 150   |
| flatbuffers             | `23.5.26+dfsg-4build1`                       | 150   |
| fmtlib                  | `10.1.1+ds1-4build1`                         | 64    |
| freerdp3                | `3.24.2+dfsg-1ubuntu1`                       | 150   |
| frr                     | `10.5.1-1ubuntu4`                            | 150   |
| fwupd                   | `2.1.1-1ubuntu3`                             | 150   |
| gdal                    | `3.12.2+dfsg-1build2`                        | 150   |
| gimp                    | `3.2.2-1`                                    | 150   |
| git                     | `1:2.53.0-1ubuntu1`                          | 150   |
| glib2.0                 | `2.88.0-1`                                   | 150   |
| glslang                 | `16.2.0-2`                                   | 150   |
| glusterfs               | `11.2-2`                                     | 150   |
| gmsh                    | `4.14.0+ds1-1build4`                         | 150   |
| gnustep-base            | `1.31.1-4ubuntu2`                            | 150   |
| google-glog             | `0.6.0-3`                                    | 44    |
| googletest              | `1.17.0-1build1`                             | 150   |
| gromacs                 | `2025.4-1`                                   | 150   |
| grpc                    | `1.51.1-8ubuntu1`                            | 150   |
| gtk4                    | `4.22.2+ds-1ubuntu1`                         | 150   |
| hdf5                    | `1.14.6+repack-2`                            | 150   |
| highway                 | `1.3.0-2`                                    | 150   |
| icu                     | `78.2-2ubuntu1`                              | 150   |
| inkscape                | `1.4.3-0ubuntu2`                             | 150   |
| intel-graphics-compiler | `1.0.17791.18+1-3`                           | 17    |
| ispc                    | `1.28.2-1`                                   | 150   |
| iwyu                    | `8.23-1build1`                               | 150   |
| jemalloc                | `5.3.0-4`                                    | 150   |
| jpeg-xl                 | `0.11.1-6ubuntu4`                            | 150   |
| keepassxc               | `2.7.10+dfsg1-2ubuntu1`                      | 150   |
| kicad                   | `9.0.8+dfsg-1`                               | 150   |
| kodi                    | `2:21.3+dfsg-1ubuntu1`                       | 150   |
| krita                   | `1:6.0.1~ufsg-0ubuntu2`                      | 150   |
| kwin                    | `4:6.6.4-0ubuntu1`                           | 150   |
| lammps                  | `20251210+dfsg-1build1`                      | 150   |
| leveldb                 | `1.23-6`                                     | 132   |
| libavif                 | `1.3.0-1ubuntu4`                             | 147   |
| libdnf                  | `0.75.0-1build1`                             | 150   |
| libfabric               | `2.1.0-1.1build1`                            | 150   |
| libgit2                 | `1.9.1+ds-1ubuntu1`                          | 150   |
| libinput                | `1.31.1-1`                                   | 150   |
| libpqxx                 | `7.10.0-2build1`                             | 150   |
| librdkafka              | `2.13.0-1`                                   | 150   |
| libsdl2                 | `2.32.10+dfsg-6`                             | 150   |
| libsdl3                 | `3.4.2+ds-1ubuntu1`                          | 150   |
| libvpx                  | `1.16.0-3`                                   | 150   |
| libzip                  | `1.11.4-2`                                   | 150   |
| linux                   | `7.0.0-14.14`                                | 150   |
| lldpd                   | `1.0.19-1`                                   | 24    |
| llvm-toolchain-20       | `1:20.1.8-2ubuntu8`                          | 150   |
| llvm-toolchain-21       | `1:21.1.8-6ubuntu1`                          | 150   |
| lz4                     | `1.10.0-8`                                   | 69    |
| mariadb                 | `1:11.8.6-5`                                 | 150   |
| mesa                    | `26.0.3-1ubuntu1`                            | 150   |
| meshlab                 | `2025.07~dfsg-2`                             | 150   |
| mixxx                   | `2.5.4+dfsg-1build1`                         | 150   |
| mold                    | `2.40.4+dfsg-2.1ubuntu1`                     | 150   |
| mongo-c-driver          | `2.2.2-1`                                    | 150   |
| mpich                   | `4.3.2-2`                                    | 150   |
| neovim                  | `0.11.6-1`                                   | 150   |
| nfs-ganesha             | `6.5-8`                                      | 150   |
| nheko                   | `0.12.1+~0.10.1+~1.0.0+~0.3.1-4ubuntu3`      | 150   |
| ninja-build             | `1.13.2-1`                                   | 121   |
| nlohmann-json3          | `3.12.0.really.3.12.0.really.3.11.3-3build1` | 150   |
| nodejs                  | `22.22.1+dfsg+~cs22.19.15-1ubuntu1`          | 150   |
| ns3                     | `3.46-2`                                     | 150   |
| numpy                   | `1:2.3.5+ds-3ubuntu1`                        | 150   |
| obs-studio              | `32.1.0-0ubuntu3`                            | 150   |
| onetbb                  | `2022.3.0-2`                                 | 150   |
| onnx                    | `1.20.0-1`                                   | 150   |
| openexr                 | `3.1.13-2build1`                             | 150   |
| openimageio             | `2.5.19.1+dfsg-2`                            | 150   |
| openmw                  | `0.49.0-1build3`                             | 150   |
| opensc                  | `0.27.0~rc1-1`                               | 150   |
| openscad                | `2021.01-11`                                 | 150   |
| paraview                | `6.0.1+dfsg1-7`                              | 150   |
| pcsx2                   | `2.6.3+dfsg-1build1`                         | 150   |
| pmix                    | `6.0.0+really5.0.9-3build1`                  | 150   |
| poppler                 | `26.01.0-2build2`                            | 150   |
| postgis                 | `3.6.2+dfsg-1`                               | 50    |
| protobuf                | `3.21.12-15ubuntu1`                          | 127   |
| pybind11                | `3.0.1-3`                                    | 150   |
| pytorch                 | `2.9.1+dfsg-1~exp1ubuntu2`                   | 150   |
| qpdf                    | `12.3.2-1`                                   | 150   |
| qt6-base                | `6.10.2+dfsg-7`                              | 150   |
| qtbase-opensource-src   | `5.15.18+dfsg-1ubuntu1`                      | 150   |
| quassel                 | `1:0.14.0-4ubuntu2`                          | 150   |
| range-v3                | `0.12.0-2`                                   | 150   |
| rdma-core               | `61.0-2ubuntu3`                              | 150   |
| redis                   | `5:8.0.5-1`                                  | 150   |
| rocksdb                 | `9.11.2-1`                                   | 150   |
| runc                    | `1.3.3+ds1-2ubuntu1`                         | 11    |
| scummvm                 | `2026.1.0+dfsg-1build1`                      | 150   |
| shaderc                 | `2026.1-1`                                   | 64    |
| simdjson                | `4.2.4-1`                                    | 150   |
| solvespace              | `3.1+ds1-4`                                  | 150   |
| spdlog                  | `1:1.15.3+ds-1build1`                        | 131   |
| spirv-tools             | `2026.1-1`                                   | 150   |
| svt-av1                 | `2.3.0+dfsg-1build1`                         | 150   |
| systemd                 | `259.5-0ubuntu3`                             | 150   |
| tesseract               | `5.5.0-1build1`                              | 150   |
| thrift                  | `0.22.0-3ubuntu1`                            | 150   |
| timescaledb             | `2.25.1+dfsg-1`                              | 150   |
| transmission            | `4.1.1+dfsg-1ubuntu1`                        | 150   |
| ucx                     | `1.20.0+ds-4ubuntu2`                         | 150   |
| upx-ucl                 | `4.2.4-1.1build1`                            | 150   |
| valkey                  | `9.0.3-0ubuntu2`                             | 150   |
| vim                     | `2:9.1.2141-1ubuntu4`                        | 150   |
| vtk9                    | `9.5.2+dfsg4-3ubuntu1`                       | 150   |
| vulkan-loader           | `1.4.341.0-1`                                | 141   |
| vulkan-tools            | `1.4.341.0+dfsg1-1`                          | 30    |
| vulkan-validationlayers | `1.4.341.0-1`                                | 150   |
| wabt                    | `1.0.36+dfsg+~cs1.0.36-2ubuntu1`             | 150   |
| webkit2gtk              | `2.52.0-1`                                   | 150   |
| xnnpack                 | `0.0~git20241108.4ea82e5-2build1`            | 150   |
| yaml-cpp                | `0.8.0+dfsg-9`                               | 110   |
| zeromq3                 | `4.3.5-1build3`                              | 150   |
