class A { void f() {
    try { } catch (E a) { b = (a); }
    try { } catch (E a) { ((a)) = 1; }
    try { } catch (E a) { f((a, b) -> 1); }
    try { } catch (E a) { f((A a) -> 1); }
    try { } catch (E a) { f((A c) -> a); }
    try { } catch (E a) { new Z() { Z(int a) { } }; }
    try { } catch (E a) { for (int a = 1; ; ) { } }
    try { } catch (E a) { if (b instanceof C a) { } }
    try { } catch (E a) { record R(int a) { } }
    try { } catch (E a) { new Z() { int a = 1; }; }
    try { } catch (E a) { (b) = a; }
    try { } catch (E a) { (b).a = 1; }
    try { } catch (E a) { b.a.c = 1; }
    try { } catch (E a) { a &= 1; }
    try { } catch (E _a) { }
    try { } catch (E __) { }
    try { } catch (E a) { a: x(); }
    f(a -> { new Z() { int a = 1; }; });
    f(a -> { new Z() { Z(int b) { a = 1; } }; });
    f(a -> { for (int i = a = 1; ; ) { } });
    f(a -> { record R(int a) { } });
    f(a -> { new Z() { int a() { } }; });
    f(a -> { class a { } });
    f(a -> { b = (a); });
    f(a -> { a: x(); });
    f(a -> { List<a> x; });
    f(a -> { @a int x; });
    f(a -> { @B(a = 1) int x; });
    f(a -> { if (b instanceof C a) { } });
    f(a -> { if (b instanceof C(var a)) { } });
    f(a -> { new Z() { <a> void m() { } }; });
    f(__ -> { });
    f(_a -> { });
    f((a) -> (b) -> 1);
    f((A a) -> { a = 1; }, (A b) -> { });
    f(a -> { a++; });
    f(a -> { a += 1; });
    f(a -> { a[0] = 1; });
    f(a -> { new Z() { void m(int b) { f(b, a); } }; });
} }
