class B { B() { if (a) { } } { if (a) { } } static { if (a) { } if (b) { } } int x = a ? 1 : 2; Object l = () -> { if (a) { } }; abstract void n(); native void o(); Object p = new Object() { void q() { if (a) { } } { if (a) { } } }; @X(a && b) void r() { } @Y public
 void s() { } void t(@X(a ? 1 : 2) int a) { } int[] u() { } a.b v() { } }
record R(int a) { R { if (a) { } } R(int b) { if (a) { } } void m() { if (a) { } } static { if (a) { } } }
interface I { void a(); default void b() { if (a) { } } static void c() { } int d = a ? 1 : 2; } enum E { X { void m() { if (a) { } } }, Y(a ? 1 : 2); E() { } } @interface N { int a() default b ? 1 : 2; }
