package a;

class NestedClasses {
  N n1 = new N() { int a; };
  N n2 = x(new N() { int a; });
  N n3 = x(new N() { int a; }, new N() { int b; });
  N n4 = x(new N() { int a; }, new N() { });
  N n5 = x(new N() { }, new N() { int a; });
  N n6 = x(new N(), new N() { int a; });
  N n7 = x(new N() { int a; }, new N());
  N n8 = x(new N() { int a; }, new N[] {});
  N n9 = new N(new N() { int a; });
  N n10 = new N(new N() { int a; }) { };
  N n11 = new N(new N() { int a; }) { int b; };
  N n12 = new N(new N()) { int b; };
  N n13 = new N() { N m = new N() { int b; }; };
  N n14 = new N() { N m = new N() { int b; }; int c; };
  N n15 = new N() { int c; N m = new N() { int b; }; };
  N n16 = new N() { N m = new N(); };
  N n17 = new N() { N m = new N(); int d; };
  N n18 = new N() { int a; N m = new N(); int d; };
  N n19 = new N() { int a; }.x(new N());
  N n20 = new N() { int a; }.x(new N() { int a; });
  N n21 = new N[] {new N() { int a; }};
  N n22 = x(() -> { a(); });
  N n23 = x(() -> { a(); }, () -> { b(); });
  N n24 = x(() -> { a(); }, new N() { int a; });
  N n25 = x(new N() { int a; }, () -> { b(); });
  N n26 = () -> { x(() -> { b(); }); };
  N n27 = () -> { x(() -> { b(); }); c(); };
  N n28 = () -> { c(); x(() -> { b(); }); };
  N n29 = () -> { x(() -> { b(); }); x(() -> { b(); }); };
  N n30 = () -> { N m = new N() { int a; }; };
  N n31 = () -> { N m = new N() { int a; }; b(); };
  N n32 = new N() { N m = () -> { a(); }; };
  N n33 = new N() { N m = () -> { a(); }; int b; };
  N n34 = new N() { N m() { return () -> { a(); }; } };
  N n35 = new N() { N m() { return () -> { a(); }; } N o() { a(); } };
  N n36 = new N() { N m() { x(new N() { int a; }); } };
  N n37 = new N() { N m() { x(new N() { int a; }); x(new N() { int a; }); } };
  N n38 = new N() { int a; }; N n39 = new N() { int a; };
  int z1; N n40 = new N() { int a; };
  int z2; N n41 = new N() { }; int z3;
  N n42 = new N() { }; int z4;
  N n43 = new N() { N m = new N() { N o = new N() { int a; }; }; };
  N n44 = new N() { N m = new N() { N o = new N() { int a; int b; }; }; };
  N n45 = new N() { N m = new N() { N o = new N() { int a; }; int c; }; };
  N n46 = new N() { N m = new N() { N o = new N() { int a; }; }; int d; };

  void x() {
    x(new N() { int a; });
    x(new N() { int a; }, new N() { int a; });
    x(new N() { void y() { a(); } });
    x(new N() { void y() { a(); } }, new N() { void y() { a(); } });
    x(new N() { void y() { a(); } }); x();
    x(); x(new N() { void y() { a(); } });
    x(); x(new N() { void y() { a(); } }); y();
    x(new N() { int a; }, () -> a());
    x(new N() { int a; }, () -> { a(); });
    x(() -> { a(); }, () -> { a(); }); b();
    a(); x(() -> { a(); }, () -> { a(); }); b();
    x(() -> a(), () -> { a(); }); b();
    x(() -> { a(); }); x(() -> { a(); });
    if (x(new N() { int a; })) { a(); }
    if (x(() -> { a(); })) { a(); }
    if (x(() -> { a(); })) a();
    while (x(() -> { a(); })) { a(); } b();
    for (int i = x(() -> { a(); }); x(() -> { a(); }); x(() -> { a(); })) { b(); }
    for (int i = x(new N() { int a; }); x(new N() { int a; }); x(new N() { int a; })) { b(); }
    try (N n = x(() -> { a(); }); N m = x(new N() { int a; })) { b(); }
    switch (x(new N() { int a; })) { case 1: a(); }
    switch (x(() -> { a(); })) { case 1: a(); }
    return x(new N() { int a; }, new N() { int a; });
    throw x(new N() { int a; }, new N() { int a; });
    int q = x(new N() { int a; }, new N() { int a; });
    class C { N n = new N() { int a; }; N m; }
    x(new N() { class C { int a; } });
    x(new N() { class C { N m = new N() { int a; }; } });
    x(new N() { enum C { A { int a; }, B { int b; }; int c; } });
  }

  enum E1 { A(new N() { int a; }), B; }
  enum E2 { A, B(new N() { int a; }); }
  enum E3 { A(new N() { int a; }); }
  enum E4 { A(new N() { int a; }), B(new N() { int a; }); }
  enum E5 { A(new N() { int a; }), B(new N() { int a; }); int c; }
  enum E6 { A(new N() { int a; }) { int b; }; }
  enum E7 { A(() -> { b(); }) { int b; }; }
  enum E8 { A(() -> { b(); }), B(() -> { b(); }) { int b; }; }

  @A int f1 = x(new N() { int a; });
  N a1 = new N() { int a; int b; };
  N a2 = new N() { int a; N c = new N() { int d; int e; }; int f; };
}
