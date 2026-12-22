package a;

class MembersAfterBodies {
  enum X { A { void a() { } int b; } }
  enum X1 { A { void a() { } int b; int c; } }
  enum X2 { A; void a() { } int b; }
  enum X3 { A; X3() { } int b; }
  enum X4 { A; int b; }
  record Y(int a) { Y { } static int b; }
  interface Z { default void a() { } int b = 1; }
  interface Z1 { void a(); int b = 1; }
  interface Z2 { void a(); class C { } }
  class Z3 { Z3() { } void a(); }
  class Z4 { Z3() { } class A { } }
  class Z5 { static { } class A { } int b, c; }
  class Z6 { void a() { } int b, c; }
  class Z7 { void a() { }; int b, c; }
  class Z8 { int a; void a() { } int b, c; }
  class Z9 { int a; void a() { } int b, c; void b() { } }
}
