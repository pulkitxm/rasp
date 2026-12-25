package a;

class NestedSplit {
  void x() {
    a = f(e -> { b(); })
        - g();
    a = f(new B() { int a; })
        - g();
    a = f(e -> { b(); })
        - g(); b();
    a = f(new B() { int a; })
        - g(); b();
    a = g() - f(e -> { b(); })
        ;
    a = g() - f(new B() { int a; })
        ;
    a = f(e -> { b(); })
        - (g());
    a = f(new B() { int a; })
        - (g());
    a = f(e -> { b(); })
        - g().h;
    a = f(new B() { int a; })
        - g().h;
    a = f(e -> { b(); })
        - g()[0];
    a = f(new B() { int a; })
        - g()[0];
    a = f(e -> { b(); })
        - -g();
    a = f(new B() { int a; })
        - -g();
    a = f(e -> { b(); })
        - g() * 2;
    a = f(new B() { int a; })
        - g() * 2;
    a = f(e -> { b(); })
        * 2 - g();
    a = f(new B() { int a; })
        * 2 - g();
    a = f(e -> { b(); })
        * g() - 2;
    a = f(new B() { int a; })
        * g() - 2;
    a = f(e -> { b(); })
        - 2 - g();
    a = f(new B() { int a; })
        - 2 - g();
    a = f(e -> { b(); })
        - g() - 2;
    a = f(new B() { int a; })
        - g() - 2;
    a = f(e -> { b(); })
        - 2 * g();
    a = f(new B() { int a; })
        - 2 * g();
    a = (f(e -> { b(); }))
        - g();
    a = (f(new B() { int a; }))
        - g();
    a = q ? f(e -> { b(); })
        : g();
    a = q ? f(new B() { int a; })
        : g();
    a = q ? f(e -> { b(); })
        - g() : 1;
    a = q ? f(new B() { int a; })
        - g() : 1;
    a = g() ? f(e -> { b(); })
        : 1;
    a = g() ? f(new B() { int a; })
        : 1;
    a = f(e -> { b(); })
        == g();
    a = f(new B() { int a; })
        == g();
    a = f(e -> { b(); })
        && g();
    a = f(new B() { int a; })
        && g();
    a = f(e -> { b(); })
        .h() - g();
    a = f(new B() { int a; })
        .h() - g();
    a = f(e -> { b(); })
        .h - g();
    a = f(new B() { int a; })
        .h - g();
    a = f(e -> { b(); })
        [1] - g();
    a = f(new B() { int a; })
        [1] - g();
    a = k(f(e -> { b(); })
        - g());
    a = k(f(new B() { int a; })
        - g());
    a = k(f(e -> { b(); }))
        - g();
    a = k(f(new B() { int a; }))
        - g();
    a = k(f(e -> { b(); })
        , g());
    a = k(f(new B() { int a; })
        , g());
    a = f(e -> { b(); })
        - new C();
    a = f(new B() { int a; })
        - new C();
    a = f(e -> { b(); })
        - new C[] {1};
    a = f(new B() { int a; })
        - new C[] {1};
    a = f(e -> { b(); })
        - (long) g();
    a = f(new B() { int a; })
        - (long) g();
    a = f(e -> { b(); })
        - this;
    a = f(new B() { int a; })
        - this;
    a = f(e -> { b(); })
        - 'c';
    a = f(new B() { int a; })
        - 'c';
    a = f(e -> { b(); })
        - g()::x;
    a = f(new B() { int a; })
        - g()::x;
    a = !f(e -> { b(); })
        ;
    a = !f(new B() { int a; })
        ;
    a = f(e -> { b(); })
        - h(c -> d);
    a = f(new B() { int a; })
        - h(c -> d);
    a = f(e -> { b(); })
        - h(c -> { d(); });
    a = f(new B() { int a; })
        - h(c -> { d(); });
    a = f(e -> { b(); })
        instanceof C;
    a = f(new B() { int a; })
        instanceof C;
    a = f(e -> { b(); })
        - x.g();
    a = f(new B() { int a; })
        - x.g();
    a = f(e -> { b(); })
        - x[0];
    a = f(new B() { int a; })
        - x[0];
    a = f(e -> { b(); })
        - x++;
    a = f(new B() { int a; })
        - x++;
    a = f(e -> { b(); })
        - (g);
    a = f(new B() { int a; })
        - (g);
    a = f(e -> { b(); })
        - (c, d) -> g();
    a = f(new B() { int a; })
        - (c, d) -> g();
    a = (C) f(e -> { b(); })
        - g();
    a = (C) f(new B() { int a; })
        - g();
    f(e -> { b(); })
        .k(g());
    f(new B() { int a; })
        .k(g());
    f(e -> { b(); })
        .k(g() - 1);
    f(new B() { int a; })
        .k(g() - 1);
    f(f(e -> { b(); })
        - g());
    f(f(new B() { int a; })
        - g());
    f(f(e -> { b(); })
        - g(), 1);
    f(f(new B() { int a; })
        - g(), 1);
    f(1, f(e -> { b(); })
        - g());
    f(1, f(new B() { int a; })
        - g());
    a = f(1, e -> { b(); })
        - g();
    a = f(1, new B() { int a; })
        - g();
    a = f(e -> { b(); }
        , 1) - g();
    a = f(new B() { int a; }
        , 1) - g();
    a = f(e -> { b(); }
        , g());
    a = f(new B() { int a; }
        , g());
    a = f(e -> { b(); }
        , g()) - g();
    a = f(new B() { int a; }
        , g()) - g();
    a = (e -> { b(); })
        - g();
    a = (new B() { int a; })
        - g();
    a = e -> { b(); }
        ;
    a = new B() { int a; }
        ;
    a[f(e -> { b(); })]
        = g();
    a[f(new B() { int a; })]
        = g();
    a[f(e -> { b(); })]
        = 1;
    a[f(new B() { int a; })]
        = 1;
    f(e -> { b(); })
        .b = g();
    f(new B() { int a; })
        .b = g();
    f(e -> { b(); })
        .b = 1;
    f(new B() { int a; })
        .b = 1;
    a = b = f(e -> { b(); })
        - g();
    a = b = f(new B() { int a; })
        - g();
    a += f(e -> { b(); })
        - g();
    a += f(new B() { int a; })
        - g();
    return f(e -> { b(); })
        - g();
    return f(new B() { int a; })
        - g();
    throw f(e -> { b(); })
        - g();
    throw f(new B() { int a; })
        - g();
    assert f(e -> { b(); })
        - g();
    assert f(new B() { int a; })
        - g();
    assert f(e -> { b(); })
        : g();
    assert f(new B() { int a; })
        : g();
    assert f(e -> { b(); })
        && g() : 1;
    assert f(new B() { int a; })
        && g() : 1;
    yield f(e -> { b(); })
        - g();
    yield f(new B() { int a; })
        - g();
    long a = f(e -> { b(); })
        - g();
    long a = f(new B() { int a; })
        - g();
    long a = f(e -> { b(); })
        , b = g();
    long a = f(new B() { int a; })
        , b = g();
    long a = f(e -> { b(); })
        - g(), b = 1;
    long a = f(new B() { int a; })
        - g(), b = 1;
    final @A long a = f(e -> { b(); })
        - g();
    final @A long a = f(new B() { int a; })
        - g();
  }
}
