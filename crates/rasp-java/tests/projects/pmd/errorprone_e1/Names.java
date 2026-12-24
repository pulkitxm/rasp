package p;
import java.util.*;
class Names {
  int foo, Bar[], names; String NAMES = "x";
  void foo() {} int bar() { return 1; } void Names() {}
  class Inner { int inner; int names; void Names() {} void Inner() {} int q; void Q(int a) {} }
  interface I { int i = 1; void I(); int J = 2; int j(); void Names(); }
  enum E { A, B; int e; int a; void a() {} void E() {} void Names() {} int names; }
  record R(int r, int s) { static int R; static int t; void t() {} void R() {} void Names() {} }
  @interface An { int an = 1; int v = 2; int V(); int names = 3; }
  Object o = new Object() { int names; int k; void k() {} void Names() {} void Object() {} };
  void loc() { int loc; class Loc { int loc; int m; void m() {} void loc() {} void Loc() {} } }
  Names() {}
}
interface İx { int ix = 1; }
