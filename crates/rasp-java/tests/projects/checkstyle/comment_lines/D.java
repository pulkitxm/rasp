class D {
  /* c   */ int a;
  /*   */ int b;
  /*  */ int c;
  /* c  
     */ int d;
  /* c
  d   */ int e;
  /* c  */
  /** c  */ int f;
  /** c   */ int g;
  /* c	*/ int g1;
  void m() {
    try { a(); } catch (E e) { /*
      x */
    }
    try { a(); } catch (E e) { /* 
      x */
    }
    try { a(); } catch (E e) { /* a x */ }
    try { a(); } catch (E e) { /* a */ // x
    }
    f(() -> { switch (b) { case 1: a(); } });
    f(() -> { switch (b) { case 1: { a(); } } });
    switch (b) { case 1: a(); }
    x = switch (b) { case 1: { a(); } };
    int y = switch (b) { case 1: { a(); } };
    return;
  }
  D(int i, String s) {}
  int i;
  int[] j;
  List<int[]> k;
  void v(double d) { int q; for (int z : j) {} Object o = (int) 3; }
  double w() { return 1; }
  Object x(int a) { if (a == 1) { return a; } return () -> { stop(); }; }
  void r() { try (a; B b = c()) {} try (B b = c(); a) {} try (B b = c(); B d = c()) {} try (B b = c(); a; B d = c()) {}}
  /// TODO: b
  ///e TODO: x
  ////f
  //
  //g
  int last;
}
