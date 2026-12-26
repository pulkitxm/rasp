class A {
  void a() {
    if (a) { b(1)
        .c(); }
    if (a) { b = c
        + d; }
    if (a) { b = c + d; }
    if (a) { int x = c
        + d; }
    if (a) { return c
        + d; }
    if (a) { b
        = c; }
    if (a) { b++; }
    if (a) { b[1
        ] = 2; }
    if (a) { new A()
        .c(); }
    if (a) { final int q = 1; }
    if (a) { a.b.C
        q = 1; }
    x(() -> { b
        .c(); });
    switch (a
        + b) { }
    switch (a)
    {}
    switch (a) { }
    int c = switch (a
        + b) { };
  }
}
enum A1 { }
enum A2 { B /* x */ }
enum A3 { /* x */ }
enum A4 {}
enum A5 { B }
@X enum A6 { }
@X enum A7 {}
@X enum A8 { B }
@X enum A9 { B /* x */ }
enum A10 { /* x */ B }
enum A11 { B, }
enum A12 { ; }
enum A13 { // x
}
enum A14 {
  B }
