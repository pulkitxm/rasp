# `.inc`, `.scd`, `.yy` and `.ice` files are left alone

Prettier 3.10.3 picks a parser from the file extension and reads `.inc` as HTML, `.scd` as Markdown, and `.yy` and `.ice` as JSON. In most projects these extensions belong to other languages: `.inc` is a C, assembly, BitBake or PHP include, `.scd` a scdoc manual page, `.yy` a Bison grammar and `.ice` a Slice interface.

Prettier turns this C include:

```text
// Opcodes.
#ifndef OP
#define OP(name)
#endif
OP(ADD)
```

into this, where the first comment has swallowed `#ifndef OP`:

```text
// Opcodes. #ifndef OP #define OP(name) #endif OP(ADD)
```

rasp formats none of these files.
