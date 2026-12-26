package a; import b.C; import b.D;

class One {
  int a; int b;
  int c, d; int e;
  void f() {
    a(); b();
    a(); ;
    ;;
    for (int i = 0; i < 1; i++) a();
    for (int i = 0; i < 1; i++) { a(); b(); }
    for (int i = 0, j = 1; i < 1; i++, j++) { }
    for (;;) { a(); }
    if (x) a(); else b();
    if (x) { a(); } else { b(); }
    if (x) return;
    int q = 1; if (x) { a(); }
    if (x) { a();
    } b();
    a(
        1); b();
    a(1,
        2);
    b(); a(1,
        2);
    Runnable r = () -> { a(); b(); };
    Runnable s = () -> { a(); }; b();
    Runnable t = () -> a(); b();
    Object o = new Object() { int z; }; b();
    Object p = new Object() { int z; int y; };
    try (A x = a(); B y = b()) { }
    try (A x = a(); B y = b();) { }
    try (A x = a();
        B y = b()) { }
    try (x; y) { }
    try (A x = a()) { a(); }
    while (x) a();
    do a(); while (x);
    do { a(); } while (x); a();
    break; 
    switch (a) { case 1: a(); break; case 2: b(); }
    switch (a) { case 1 -> a(); case 2 -> b(); }
    int z = switch (a) { case 1 -> 1; default -> 2; };
    return; }
  void g() { a(); } void h() { b(); }
  void i(); void j();
  static { a(); } { b(); }
  class X {} class Y {}
  enum E { A, B; int a; }
  @interface F { int a(); int b(); }
  abstract int k(); int l;
}
