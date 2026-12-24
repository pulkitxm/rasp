package a;

class One {
  void a() {} int b;
  int c; void d() {}
  void e() {} void f() {}
  class A {} int g;
  int h; class B {}
  void i() {} class C {}
  class D {} void j() {}
  static {} int k;
  {} int l;
  static {} class E {}
  { } void m() {}
  void n() {
  } void o() {
  } int p;
  class F {
  } class G {
  } int q;
  enum H {} int r;
  enum I {} enum J {}
  interface K {} @interface L {}
  record M() {} int s;
  int t; record N() {}
  int t2; enum N2 {}
  int t3; @interface N3 {}
  int t4; interface N4 {}
  void u();
  void v() {
    if (x) {
    } int a;
    if (x) {} a();
    {} a();
    { a(); } b();
    for (;;) {} a();
    a(); for (;;) {}
    a(); if (x) return;
    a(); { b(); }
    a(); while (x) {}
    a(); try { b(); } finally {}
    a(); class Z {}
    class Y {} a();
    class Y1 {} class Y2 {}
    ; a();
    a(); ; b();
    a(); return;
    a(); throw x;
    a(); x: b();
    a(); assert x;
    a(); do { } while (x);
    do { } while (x); a();
    int i; int j;
    int i, j; int k;
    int i,
        j; int k;
    a(); int i,
        j;
    x = () -> { a(); }; b(); c();
    x = () -> { a();
    }; b();
    x(() -> { a();
    }); b();
    x(() -> { a(); }, () -> { a(); b(); });
    a(); x = () -> { a(); };
    x = new X() { int a; void b() { a(); } int c; };
    x = new X() { void b() {} void c() {} };
    a(); switch (x) { }
    a(); switch (x) { default: }
    switch (x) { } a();
    x = switch (x) { case 1 -> 2; }; a();
    x = switch (x) { case 1 -> 2; default -> { a(); } };
    x = switch (x) {
      case 1 -> 2; }; a();
    x = switch (x) {
      case 1 -> { a(); } }; a();
    synchronized (x) { a(); } a();
    a(); yield 1;
    for (int i = 0; i < 1; i++) { } a();
    a(); for (int i = 0; i < 1; i++) { }
    a(); for (int i : x) { }
    for (int i : x) a(); b();
    for (int i = 0; i < 1; i++) a(); b();
    for (a(); b(); c()) ; d();
    for (a(), b(); b(); c()) { }
    try (A a = b()) { } a();
    try (a; B b = c()) { }
    try (B b = c(); a) { }
    try (a) { b(); }
    try (A a = b(); B b = c(); C c = d()) { }
  }
} class P {}
