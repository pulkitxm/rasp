package p;
import a.Foo;
class MyRef { } class SubRef extends MyRef { } enum En { A }
class Cmp { boolean a(MyRef a, MyRef b, SubRef c, SubRef d, Foo e, Foo f, En g, En h, Object i, Object j, FooSub k, FooSub l, a.Bar m, a.Bar n, Class<?> o, Class<?> q) { x(a == b); x(c == d); x(e == f); x(g == h); x(i == j); x(k == l); x(m == n); x(o == q); x(a == c); x(i == a); return true; } }
class FooSub extends Foo { }
