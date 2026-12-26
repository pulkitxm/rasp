interface A {
  default void f() { enum B { X } interface C { } record D() { } }
  int a = f(() -> { enum E { X } });
  Object b = new Object() { enum F { X } void m() { enum G { X } } };
  class H { enum I { X } void m() { enum J { X } } }
  static void g() { new Z() { enum K { X } }; if (x) { enum L { X } } switch (y) { case 1: enum M { X } } }
}
@interface N { int a = f(() -> { enum E { X } }); class H { enum I { X } } }
class O { { enum P { X } } static { enum Q { X } } O() { enum R { X } } enum S { T { enum U { X } } } }
