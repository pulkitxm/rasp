class A {
  void f() {
    if (a != null && a instanceof B) { }
    if (a instanceof B && a != null) { }
    if (null != a && a instanceof B) { }
    if (a != null && a instanceof B b) { }
    if (a != null && b instanceof B) { }
    if (a.b != null && a.b instanceof B) { }
    if (a() != null && a() instanceof B) { }
    if (this.a != null && a instanceof B) { }
    if (this.a != null && this.a instanceof B) { }
    if (a != null && (a instanceof B)) { }
    if ((a != null) && a instanceof B) { }
    if ((a) != null && a instanceof B) { }
    if (a != null && x && a instanceof B) { }
    if (x && a != null && a instanceof B) { }
    if (a != null && a instanceof B && x) { }
    if (a != null && a instanceof B && a instanceof C) { }
    if (a != null && a != null && a instanceof B) { }
    if (a == null || a instanceof B) { }
    if (a == null || !(a instanceof B)) { }
    if (a != null && !(a instanceof B)) { }
    if (!(a != null && a instanceof B)) { }
    if (a != null || a instanceof B) { }
    if (a != null & a instanceof B) { }
    if (a != null && (x || a instanceof B)) { }
    if (a != null && (x && a instanceof B)) { }
    if ((x && a != null) && a instanceof B) { }
    if (x || a != null && a instanceof B) { }
    if (a != null && a instanceof B || x) { }
    if (a != null && b != null && a instanceof B && b instanceof C) { }
    if (a[0] != null && a[0] instanceof B) { }
    if (a.b() != null && a.b() instanceof B) { }
    boolean c = a != null && a instanceof B;
    return a != null && a instanceof B;
    f(a != null && a instanceof B);
    d = a != null ? a instanceof B : false;
    while (a != null && a instanceof B) { }
    e = y -> y != null && y instanceof B;
    if (a != null) { if (a instanceof B) { } }
    if (a != null && a instanceof B(int c)) { }
    if (a != null && a instanceof final B b) { }
    if (a instanceof B && x && a != null) { }
    if (a instanceof B && (x && a != null)) { }
    if (a instanceof B b && b != null) { }
    if (a != null && ((B) a) instanceof B) { }
    if (a != null && f(a instanceof B)) { }
    if (a != null && f(y -> a instanceof B)) { }
    if (x && (a != null && y) && a instanceof B) { }
    if (x || (a != null && y) && a instanceof B) { }
    if (a == null && a instanceof B) { }
    if (a != b && a instanceof B) { }
    if (a != null && (a) instanceof B) { }
    if ((a = b) != null && (a = b) instanceof B) { }
    if (a.b != null && a . b instanceof B) { }
    if (a != null && x && y && a instanceof B) { }
    if (x && a != null && y && a instanceof B && z) { }
    if (null == a || a instanceof B) { }
    if (a.<T>b() != null && a.<T>b() instanceof B) { }
    if ("a" != null && "a" instanceof B) { }
    if (null != null && null instanceof B) { }
    if (this != null && this instanceof B) { }
    if (a != null == a instanceof B) { }
    if (a != null && a instanceof B == true) { }
    if (new A() != null && new A() instanceof B) { }
    if (((a != null)) && ((a instanceof B))) { }
    if ((a != null && x) && (y && a instanceof B)) { }
    if (a != null && !(!(a instanceof B))) { }
    switch (a) { case B b when a != null && a instanceof B -> x(); }
    if (a != null && a instanceof B && b != null && b instanceof C) { }
    if (a != null && a.b != null && a.b instanceof B) { }
    if (a != null && (x ? a instanceof B : y)) { }
  }
}
