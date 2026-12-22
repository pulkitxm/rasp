class A {
  void f() {
    f(x && (y || (a != null && a instanceof B)));
    f(x && (y || a != null && a instanceof B));
    f((a != null && a instanceof B) && (a != null && a instanceof C));
    f(a instanceof B && x && a != null && a != null);
    f(a != null && x && (a != null && a instanceof B));
    f(a != null && (a != null || y) && a instanceof B);
    f((a != null || y) && a != null && a instanceof B);
    f(a != null && b != null && a instanceof B && a != null && b instanceof C);
    f(!(a != null) && a != null && a instanceof B);
    f(a != null && !(a != null && a instanceof B));
    f(a != null && a.b instanceof B);
    f(a != null && a[0] instanceof B);
    f(a != null && a() instanceof B);
    f(a != null && this.a instanceof B);
    f(a != null && (a instanceof B || (y || (a instanceof C))));
    f((((a != null) && x) && y) && a instanceof B);
    f(a instanceof B && (y || a != null));
    f((a) instanceof B && a != null);
    f(y ? x && a != null && a instanceof B : z);
    f(x || y && a != null && a instanceof B);
    f(x && y || (a != null && a instanceof B));
    f((x && a != null && a instanceof B) || y);
    f(!(x && a != null && a instanceof B) || y);
    f(((x && a != null && a instanceof B)) == y || y);
    f(z -> a != null && a instanceof B);
    f(x || f(a != null && a instanceof B));
    f(x || (y ? a != null && a instanceof B : z));
    f(x || new Z() { boolean b = a != null && a instanceof B; }.b);
  }
}
