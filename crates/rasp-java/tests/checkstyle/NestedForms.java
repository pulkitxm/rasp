package a;

class NestedForms {
  void x() {
    a = f(e -> { b(); }) - g() - h();
    a = f(new B() { int a; }) - g() - h();
    a = f((() -> { b(); int c; })) - g() - h();
    a = f(e -> { b(); }) - g() - h(e -> { b(); });
    a = f(new B() { int a; }) - g() - h(new B() { int a; });
    a = f((() -> { b(); int c; })) - g() - h((() -> { b(); int c; }));
    a = f(e -> { b(); }) - g(e -> { b(); }) - h();
    a = f(new B() { int a; }) - g(new B() { int a; }) - h();
    a = f((() -> { b(); int c; })) - g((() -> { b(); int c; })) - h();
    a = f(e -> { b(); }) - g(e -> { b(); }) - h;
    a = f(new B() { int a; }) - g(new B() { int a; }) - h;
    a = f((() -> { b(); int c; })) - g((() -> { b(); int c; })) - h;
    a = f(e -> { b(); }) - ((c, d) -> e);
    a = f(new B() { int a; }) - ((c, d) -> e);
    a = f((() -> { b(); int c; })) - ((c, d) -> e);
    x(() -> { a = f(e -> { b(); }) - g(); });
    x(() -> { a = f(new B() { int a; }) - g(); });
    x(() -> { a = f((() -> { b(); int c; })) - g(); });
    x(() -> { c(); a = f(e -> { b(); }) - g(); });
    x(() -> { c(); a = f(new B() { int a; }) - g(); });
    x(() -> { c(); a = f((() -> { b(); int c; })) - g(); });
    x(() -> { a = f(e -> { b(); }) - g(); c(); });
    x(() -> { a = f(new B() { int a; }) - g(); c(); });
    x(() -> { a = f((() -> { b(); int c; })) - g(); c(); });
    q = x(() -> { a = f(e -> { b(); }) - g(); }) - y();
    q = x(() -> { a = f(new B() { int a; }) - g(); }) - y();
    q = x(() -> { a = f((() -> { b(); int c; })) - g(); }) - y();
    new X() { int a = f(e -> { b(); }) - g(); int b; }.z();
    new X() { int a = f(new B() { int a; }) - g(); int b; }.z();
    new X() { int a = f((() -> { b(); int c; })) - g(); int b; }.z();
    a = new X(f(e -> { b(); }) - g()) { };
    a = new X(f(new B() { int a; }) - g()) { };
    a = new X(f((() -> { b(); int c; })) - g()) { };
    a = new X(f(e -> { b(); })) { };
    a = new X(f(new B() { int a; })) { };
    a = new X(f((() -> { b(); int c; }))) { };
    a = new X() { } - new Y() { int b; };
    a = new X() { } - new Y() { int b; };
    a = new X() { } - new Y() { int b; };
    a = new X(e -> { b(); }) { }.x();
    a = new X(new B() { int a; }) { }.x();
    a = new X((() -> { b(); int c; })) { }.x();
    a = new X(e -> { b(); }) { void y() { int z; } };
    a = new X(new B() { int a; }) { void y() { int z; } };
    a = new X((() -> { b(); int c; })) { void y() { int z; } };
    if (f(e -> { b(); })) { int q; }
    if (f(new B() { int a; })) { int q; }
    if (f((() -> { b(); int c; }))) { int q; }
    if (f(e -> { b(); })) { int q; int r; }
    if (f(new B() { int a; })) { int q; int r; }
    if (f((() -> { b(); int c; }))) { int q; int r; }
    if (f(e -> { b(); })) { q = 1; }
    if (f(new B() { int a; })) { q = 1; }
    if (f((() -> { b(); int c; }))) { q = 1; }
    if (f(e -> { b(); })) { q(); }
    if (f(new B() { int a; })) { q(); }
    if (f((() -> { b(); int c; }))) { q(); }
    if (f(e -> { b(); })) { q = new Q() { }; }
    if (f(new B() { int a; })) { q = new Q() { }; }
    if (f((() -> { b(); int c; }))) { q = new Q() { }; }
    if (f(e -> { b(); })) { return; }
    if (f(new B() { int a; })) { return; }
    if (f((() -> { b(); int c; }))) { return; }
    if (f(e -> { b(); })) { return a; }
    if (f(new B() { int a; })) { return a; }
    if (f((() -> { b(); int c; }))) { return a; }
    if (f(e -> { b(); })) { return a(); }
    if (f(new B() { int a; })) { return a(); }
    if (f((() -> { b(); int c; }))) { return a(); }
    if (f(e -> { b(); })) q = 1; else r();
    if (f(new B() { int a; })) q = 1; else r();
    if (f((() -> { b(); int c; }))) q = 1; else r();
    while (f(e -> { b(); })) { ++q; }
    while (f(new B() { int a; })) { ++q; }
    while (f((() -> { b(); int c; }))) { ++q; }
    do { q(); } while (f(e -> { b(); }));
    do { q(); } while (f(new B() { int a; }));
    do { q(); } while (f((() -> { b(); int c; })));
    do { q(); } while (f(e -> { b(); }) && r());
    do { q(); } while (f(new B() { int a; }) && r());
    do { q(); } while (f((() -> { b(); int c; })) && r());
    int a, b = f(e -> { b(); }) - g(), c = h();
    int a, b = f(new B() { int a; }) - g(), c = h();
    int a, b = f((() -> { b(); int c; })) - g(), c = h();
    int a = f(e -> { b(); }), b = f(e -> { b(); }), c = 1;
    int a = f(new B() { int a; }), b = f(new B() { int a; }), c = 1;
    int a = f((() -> { b(); int c; })), b = f((() -> { b(); int c; })), c = 1;
    x(e -> { b(); }); y(); z = 1;
    x(new B() { int a; }); y(); z = 1;
    x((() -> { b(); int c; })); y(); z = 1;
    z = 1; x(e -> { b(); }); z = 2;
    z = 1; x(new B() { int a; }); z = 2;
    z = 1; x((() -> { b(); int c; })); z = 2;
    z = 1; q = e -> { b(); };
    z = 1; q = new B() { int a; };
    z = 1; q = (() -> { b(); int c; });
    z = 1; q = e -> { b(); }; z = 2;
    z = 1; q = new B() { int a; }; z = 2;
    z = 1; q = (() -> { b(); int c; }); z = 2;
    q = c ? e -> { b(); } : e -> { b(); };
    q = c ? new B() { int a; } : new B() { int a; };
    q = c ? (() -> { b(); int c; }) : (() -> { b(); int c; });
    q = c ? e -> { b(); } : 1;
    q = c ? new B() { int a; } : 1;
    q = c ? (() -> { b(); int c; }) : 1;
    q = c && x(e -> { b(); }) && y;
    q = c && x(new B() { int a; }) && y;
    q = c && x((() -> { b(); int c; })) && y;
    q = "a" + x(e -> { b(); }) + "b" + y() + "c";
    q = "a" + x(new B() { int a; }) + "b" + y() + "c";
    q = "a" + x((() -> { b(); int c; })) + "b" + y() + "c";
    class L { int m = f(e -> { b(); }) - g(); int n; }
    class L { int m = f(new B() { int a; }) - g(); int n; }
    class L { int m = f((() -> { b(); int c; })) - g(); int n; }
    switch (f(e -> { b(); })) { case 1: q = 1; default: r(); }
    switch (f(new B() { int a; })) { case 1: q = 1; default: r(); }
    switch (f((() -> { b(); int c; }))) { case 1: q = 1; default: r(); }
    switch (f(e -> { b(); })) { case 1 -> q = 1; default -> r(); }
    switch (f(new B() { int a; })) { case 1 -> q = 1; default -> r(); }
    switch (f((() -> { b(); int c; }))) { case 1 -> q = 1; default -> r(); }
    q = switch (f(e -> { b(); })) { case 1 -> 1; default -> r(); };
    q = switch (f(new B() { int a; })) { case 1 -> 1; default -> r(); };
    q = switch (f((() -> { b(); int c; }))) { case 1 -> 1; default -> r(); };
    q = switch (1) { case 1 -> f(e -> { b(); }); default -> { yield f(e -> { b(); }) - g(); } };
    q = switch (1) { case 1 -> f(new B() { int a; }); default -> { yield f(new B() { int a; }) - g(); } };
    q = switch (1) { case 1 -> f((() -> { b(); int c; })); default -> { yield f((() -> { b(); int c; })) - g(); } };
    q = switch (1) { case 1 -> f(e -> { b(); }) - g(); default -> 1; };
    q = switch (1) { case 1 -> f(new B() { int a; }) - g(); default -> 1; };
    q = switch (1) { case 1 -> f((() -> { b(); int c; })) - g(); default -> 1; };
    try (A r = f(e -> { b(); }); B s = g()) { int q; };
    try (A r = f(new B() { int a; }); B s = g()) { int q; };
    try (A r = f((() -> { b(); int c; })); B s = g()) { int q; };
    try { f(e -> { b(); }); } catch (E e) { int q; } finally { g(); }
    try { f(new B() { int a; }); } catch (E e) { int q; } finally { g(); }
    try { f((() -> { b(); int c; })); } catch (E e) { int q; } finally { g(); }
    for (A r : f(e -> { b(); })) { int q; }
    for (A r : f(new B() { int a; })) { int q; }
    for (A r : f((() -> { b(); int c; }))) { int q; }
    for (A r : f(e -> { b(); })) { q(); }
    for (A r : f(new B() { int a; })) { q(); }
    for (A r : f((() -> { b(); int c; }))) { q(); }
    synchronized (f(e -> { b(); })) { int q; }
    synchronized (f(new B() { int a; })) { int q; }
    synchronized (f((() -> { b(); int c; }))) { int q; }
    { f(e -> { b(); }); } int q;
    { f(new B() { int a; }); } int q;
    { f((() -> { b(); int c; })); } int q;
    { int r; } int q;
    { int r; } int q;
    { int r; } int q;
    { int r; } q();
    { int r; } q();
    { int r; } q();
    { q = f(e -> { b(); }) - g(); } q();
    { q = f(new B() { int a; }) - g(); } q();
    { q = f((() -> { b(); int c; })) - g(); } q();
    a: q = f(e -> { b(); }) - g();
    a: q = f(new B() { int a; }) - g();
    a: q = f((() -> { b(); int c; })) - g();
    a = f(e -> { b(); })[g()];
    a = f(new B() { int a; })[g()];
    a = f((() -> { b(); int c; }))[g()];
    a = f(e -> { b(); })[1];
    a = f(new B() { int a; })[1];
    a = f((() -> { b(); int c; }))[1];
    a = f(e -> { b(); }).<A>g();
    a = f(new B() { int a; }).<A>g();
    a = f((() -> { b(); int c; })).<A>g();
    a = f(e -> { b(); }).b.g().c;
    a = f(new B() { int a; }).b.g().c;
    a = f((() -> { b(); int c; })).b.g().c;
    a = (f(e -> { b(); })).g() - 1;
    a = (f(new B() { int a; })).g() - 1;
    a = (f((() -> { b(); int c; }))).g() - 1;
    a = this.f(e -> { b(); }) - super.g();
    a = this.f(new B() { int a; }) - super.g();
    a = this.f((() -> { b(); int c; })) - super.g();
    a = f(g(e -> { b(); })) - 1;
    a = f(g(new B() { int a; })) - 1;
    a = f(g((() -> { b(); int c; }))) - 1;
    a = f(g(e -> { b(); }) - h()) - 1;
    a = f(g(new B() { int a; }) - h()) - 1;
    a = f(g((() -> { b(); int c; })) - h()) - 1;
    a = f(g(e -> { b(); }) - h()) - i();
    a = f(g(new B() { int a; }) - h()) - i();
    a = f(g((() -> { b(); int c; })) - h()) - i();
    a = A.new B() { int c; } - g();
    a = A.new B() { int c; } - g();
    a = A.new B() { int c; } - g();
    a = new int[] {f(e -> { b(); }), g()};
    a = new int[] {f(new B() { int a; }), g()};
    a = new int[] {f((() -> { b(); int c; })), g()};
    a = new int[] {f(e -> { b(); }), g() }.length;
    a = new int[] {f(new B() { int a; }), g() }.length;
    a = new int[] {f((() -> { b(); int c; })), g() }.length;
    a = new int[f(e -> { b(); })][g()];
    a = new int[f(new B() { int a; })][g()];
    a = new int[f((() -> { b(); int c; }))][g()];
    a = f(e -> { b(); }) - B::c;
    a = f(new B() { int a; }) - B::c;
    a = f((() -> { b(); int c; })) - B::c;
  }
}
