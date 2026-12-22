package a;

class Curly {
  enum A { B {}, C { int a; }, D() {
  }, E { },
    F {
      int a; }, G }
  enum H { I; int a; }
  enum J {
    K, L }
  enum M {
    K, L;
    int a; }
  enum N
  { K }
  enum O
  {}
  enum P
  {
    K
  }
  enum Q { K; }
  enum R { K, }
  enum S { K; void a() {} }
  enum T {} int x;
  enum U { K } int y;
  enum V {
    K
  } int z;
  class W {
  } int z2;
  Object a = new Object() {}; int w;
  Object b = new Object() { };
  Object c = new Object() { int a; };
  Object d = new Object() {
    int a;
  }; int e;
  Object f = new Object()
  {};
  void g(int a) {
    int r = switch (a) { default -> 1; };
    int s = switch (a) {
      default -> 1; };
    int t = switch (a) {
      default -> 1;
    }; int u;
    int v = switch (a)
    {
      default -> 1;
    };
    switch (a) {
      case 1: {}
      case 2: { }
      case 3:
      {}
      case 4: {
      }
      case 5: { a++;
      }
      case 6: {
        a++; }
      case 7: { a++; } a++;
      case 8: a++; { a++; }
      case 9: {
        a++;
      } a++;
      case 10:
      {
        a++; }
      default: {
        a++;
      }
    }
    switch (a) {
      case 1 -> {}
      case 2 -> { }
      case 3 -> {
      }
      case 4 -> { a++;
      }
      case 5 -> {
        a++; }
      case 6 ->
      {
        a++;
      }
      case 7 -> {
        a++;
      } case 8 -> {
        a++;
      } default -> {
        a++;
      }
    }
    do {
      a++;
    }
    while (a > 1);
    do {} while (a > 1);
    do { } while (a > 1);
    do {
      a++; } while (a > 1);
    while (a > 1) {
      a++;
    } while (a > 2) {
      a++;
    }
    if (a > 1) {
      a++;
    } while (a > 2) {
      a++;
    }
    if (a > 1) {
      a++;
    }
    while (a > 2) {
      a++;
    }
    try {
      a++;
    } catch (E e) {
      a++;
    } while (a > 1) {}
    if (a > 1) {
      a++;
    } else a++;
    if (a > 1) a++; else {
      a++; }
    if (a > 1) {
      a++;
    } else if (a > 2) {
      a++;
    } else if (a > 3) {} else { }
    if (a > 1) {} else if (a > 2) {}
    if (a > 1) { } else if (a > 2) { }
    if (a > 1) {
    } else if (a > 2) {}
    if (a > 1) {} a++;
    if (a > 1) {
    } a++;
    if (a > 1)
    {} else
    {}
    x: {
      a++; }
    x: while (a > 1) { a++;
    }
    try {} finally {}
    try {
    } finally {
    } a++;
    try (A q = a) {} catch (E e) {
    }
    try (A q = a) {}
    synchronized (a) { }
    synchronized (a) {
    } a++;
    f(new Object() {
      int a; }, 1);
    f(() -> {
      a++; }, 1);
    if (a > 1) { /* c */ }
    if (a > 1) { // c
    }
    if (a > 1) {
      // c
    } // d
    if (a > 1) {
      // c
      /* d */ }
    if (a > 1) {
      a++; /* e */ } /* f */ a++;
    /* g */ { a++; }
    if (a > 1)
    /* h */ { a++;
    }
    if (a > 1)
    /* h */ {
      a++;
    /* k */ }
  }
  void h()
      throws E {
  }
  void i() throws E
  {
    a++;
  }
  void j() { if (a) {} }
  record K(int a) {}
  record L(int a) { static int b; }
  record M2(int a)
  {
    M2
    {
      a = 1;
    }
  }
  static {
  } void n() {}
  static {} void o() {} int p;
  {} void q() {}
  {
  } void r() {}
  @interface Z { }
  interface Z2 { void a(); } interface Z3 {}
  ;
  class Z4 {};
  class Z5 {
  };
}
