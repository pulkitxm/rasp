class A {
  void f() {
    if ((x || a != null) && a instanceof B) { }
    if (f(a != null) && a instanceof B) { }
    if (!(a != null) && a instanceof B) { }
    if (!(a == null) && a instanceof B) { }
    if ((x ? a != null : y) && a instanceof B) { }
    if (f(y -> a != null) && a instanceof B) { }
    if ((a != null == true) && a instanceof B) { }
    if (((a != null && x) || y) && a instanceof B) { }
    if ((a != null || y) && (a instanceof B || z)) { }
    if (a instanceof B && x && (y || a != null)) { }
    if (a != null && x && a != null && a instanceof B && a != null) { }
    if (b != null && a != null && a instanceof B && b instanceof C && a instanceof D) { }
    if ((a != null && a instanceof B) && (b != null && b instanceof C)) { }
    if ((a != null && a instanceof B) || (b != null && b instanceof C)) { }
    if (((a != null && a instanceof B) || x) && y) { }
    if (((a != null && a instanceof B) || x)) { }
    if ((a != null && (a instanceof B || x)) || y) { }
    if (a != null && (a instanceof B || (x && a instanceof C))) { }
    if (a instanceof B || a != null && a instanceof C) { }
    if ((a) instanceof B && a != (null)) { }
    if (a != (null) && a instanceof B) { }
    if (((a)) instanceof B && a != null) { }
    if ((a.b) instanceof B && a != null) { }
    if (a != null && ((a = b)) instanceof B) { }
    if (a != null != x && a instanceof B) { }
    if ((a = b) != null && a instanceof B) { }
    if (a != null && x(a != null && a instanceof B)) { }
    if (x == (a != null && a instanceof B)) { }
    if (x & (a != null && a instanceof B)) { }
    boolean z = x ? a != null && a instanceof B : y;
    boolean z = x || y ? a != null && a instanceof B : a != null && a instanceof B;
    z = a != null && a instanceof B;
    z &= a != null && a instanceof B;
    boolean[] y = { a != null && a instanceof B };
    y[a != null && a instanceof B] = 1;
    assert a != null && a instanceof B : "x";
    x = switch (a) { case 1 -> a != null && a instanceof B; default -> { yield a != null && a instanceof B; } };
    z = (boolean) (a != null && a instanceof B);
    z = "x" + (a != null && a instanceof B);
    f(x || (a != null && a instanceof B));
    f(!(x || (a != null && a instanceof B)));
    f(!(x || !(a != null && a instanceof B)));
    f(a != null && !(b != null && b instanceof B) && a instanceof C);
    f(a != null
        && a instanceof B);
    f(null != a && null != b && b instanceof C && a instanceof B);
    f(a != null && b instanceof B && x || a instanceof C);
    f((a != null) && ((x) && (a instanceof C)));
    f(/* c */ (/* d */ a != null) && a instanceof C);
    f(a != b && b != null && null != c && c instanceof C);
    f(a == null && a instanceof B, a != null && a instanceof B, a != null && a instanceof C);
  }
  @X(a != null && a instanceof B) int a;
  boolean b = a != null && a instanceof B;
}
