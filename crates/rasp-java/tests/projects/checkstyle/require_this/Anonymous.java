class A1 { Object o = new B() { int a; int b = a; }; }
class A2 { Object o = new B() { int a; { x(a); } }; }
class A3 { Object o = new B() { int a; void f() { x(a); } }; }
class A4 { Object o = new B() { int a; void f() { x(b -> a); } }; }
class A5 { Object o = new B() { int a; void f() { new C() { int b = a; { x(a); } void g() { x(a); } }; } }; }
class A6 { Object o = new B() { int a; class D { int b = a; { x(a); } void g() { x(a); } D() { x(a); } } }; }
class A7 { Object o = new B() { int a; void f() { class D { int b = a; { x(a); } void g() { x(a); } D() { x(a); } } } }; }
class A8 { void f() { new B() { int a; int b = a; { x(a); } void g() { x(a); } class D { int b = a; { x(a); } void g() { x(a); } D() { x(a); } } }; } }
class A9 { void f() { x(b -> new B() { int a; int b = a; { x(a); } void g() { x(a); } }); } }
class A10 { int a; void f() { new B() { int a; int b = a; { x(a); } void g() { x(a); } }; } }
class A11 { int a; void f() { new B() { static int a; int b = a; { x(a); } void g() { x(a); } }; } }
class A12 { int a; void f() { new B() { static int a; class D { int b = a; void g() { x(a); } } }; } }
class A13 { static int a; void f() { new B() { int a; class D { int b = a; void g() { x(a); } } }; } }
class A14 { void f(int a) { new B() { int a; int b = a; { a = a + 1; } void g() { a = a + 1; a = 1; } class D { int b = a; void g() { x(a); } } }; } }
class A15 { int a; void f(int a) { new B() { int a; int b = a; { a = a + 1; } void g() { a = a + 1; a = 1; } class D { int b = a; void g() { a = a + 1; } } }; } }
class A16 { int a; void f(int a) { new B() { static int a; int b = a; { a = a + 1; } void g() { a = a + 1; a = 1; } void h(int a) { a = a + 1; a = 1; } }; } }
class A17 { void f() { new B() { int a; { int a; a = a + 1; } void g(int a) { a = a + 1; a = 1; } void h() { int a = 1; a = a + 1; } }; } }
class A18 { Object o = new B() { int a() { } int b = a(); { a(); } void g() { a(); } class D { int b = a(); { a(); } void g() { a(); } } }; }
class A19 { void f() { new B() { int a() { } int b = a(); { a(); } void g() { a(); } class D { int b = a(); { a(); } void g() { a(); } } }; } }
class A20 { void f() { class L { int a() { } int a; int b = a() + a; { a(a); } void g() { a(); x(a); } class D { int b = a() + a; { a(); x(a); } void g() { a(); x(a); } } } } }
class A21 { enum E { X { int a; int a() { } int b = a + a(); { x(a, a()); } void g() { x(a, a()); } class D { int b = a + a(); void g() { x(a, a()); } } }, Y; void h() { x(a, a()); } } }
class A22 { static { new B() { int a; int b = a; { x(a); } void g() { x(a); } }; } }
class A23 { static Object o = new B() { int a; int b = a; { x(a); } void g() { x(a); } }; }
class A24 { A24() { new B() { int a; int b = a; { x(a); } void g() { x(a); } }; } }
class A25 { Object o = new B() { int a; Object p = new C() { int b = a; void g() { x(a); } int c; int d = c; }; void h() { new D() { int e = a; void i() { x(a); } }; } }; }
class A26 { Object o = new B() { int a; Object p = x(b -> a); Object q = x(b -> { x(a); }); }; }
class A27 { Object o = new B() { int a; class D { class E { void g() { x(a); } int b = a; } } }; int a; }
class A28 { Object o = new B() { static int a; class D { class E { void g() { x(a); } int b = a; } } }; int a; }
class A29 { Object o = new B() { int a; class D extends a { @B(a) int c; void g(@B(a) int d) { } @B(a) void h() { } } @B(a) int e; @B(a) void h() { } }; }
class A30 { void m() { new B() { int c; enum D { X; int a; D() { c = a; } void g() { c = a; } } }; } }
class A31 { Object o = new B() { int a; class D { void g(int a) { a = a + 1; a = 1; } void h() { int a = 1; a = a + 1; } } }; }
class A32 { int a; Object o = new B() { int a; class D { void g(int a) { a = a + 1; a = 1; } void h() { int a = 1; a = a + 1; } } }; }
class A33 { int a; Object o = new B() { int a; Object p = new C() { int b = a; void g() { x(a); } void h(int a) { a = a + 1; } { x(a); } }; }; }
class A34 { int a; Object o = new B() { static int a; Object p = new C() { int b = a; void g() { x(a); } void h(int a) { a = a + 1; } { x(a); } }; }; }
class A35 { int a; Object o = new B() { int a; void f() { new C() { int b = a; void g() { x(a); } void h(int a) { a = a + 1; } { x(a); } }; } }; }
class A36 { int a; Object o = new B() { class D { int b = a; void g() { x(a); } void h(int a) { a = a + 1; } { x(a); } }; }; }
class A37 { int a; Object o = new B() { int a; class D { class E { int b = a; void g() { x(a); } void h(int a) { a = a + 1; } { x(a); } } } }; }
class A38 { int a() { } Object o = new B() { int a() { } int b = a(); class D { int b = a(); void g() { a(); } } Object p = new C() { int b = a(); { a(); } }; }; }
class A39 { int a() { } Object o = new B() { static int a() { } int b = a(); class D { int b = a(); void g() { a(); } } Object p = new C() { int b = a(); { a(); } }; }; }
class A40 { int a() { } Object o = new B() { int a(int b) { } int b = a(); class D { int b = a(); void g() { a(1); a(); } } { a(); a(1); } }; }
class A41 { void f(int a) { new B() { int a; int b = a = a + 1; int c = a = 1; Object d = x(e -> { a = a + 1; a = 1; }); }; } }
class A42 { int a; void f(int a) { new B() { int a; int b = a = a + 1; int c = a = 1; Object d = x(e -> { a = a + 1; a = 1; }); }; } }
class A43 { int a; void f(int a) { new B() { int b = a = a + 1; int c = a = 1; Object d = x(e -> { a = a + 1; a = 1; }); }; } }
class A44 { int a; void f() { x(a -> new B() { int b = a; int c = x(d -> a); int e = x(d -> { x(a); }); { x(a); } class D { int e = a; } }); } }
class A45 { int a; void f() { x(a -> new B() { int a; int b = a; int c = x(d -> a); int e = x(d -> { x(a); }); { x(a); } class D { int e = a; } }); } }
class A46 { void f() { new B() { int c; void g(int c) { new C() { int c; int d = c; int e = c = c + 1; int h = c = 1; }; } }; } }
class A47 { int a; static void f() { new B() { int a; int b = a; { x(a); } int c = x(d -> { x(a); }); }; } }
class A48 { int a; enum E { X { void f() { new B() { int a; int b = a; { x(a); } class D { int c = a; } }; } }; int b = a; } }
class A49 { interface I { Object o = new B() { int a; int b = a; { x(a); } void f() { x(a); } }; } }
class A50 { void f() { new B() { record R(int a) { int b() { return a; } R { x(a); } } int a; } ; } }
class A51 { void f() { new B() { int a; interface R { default int b() { return a; } } }; } }
class A52 { void f() { new B<a>(a) { int a; } ; new B() { a c; List<a> d; a.b e; int a; void g(a.b c) { } a.b h() { } }; } }
class A53 { Object o = new B() { int a; int[] c = { a }; int d = new int[] { a }; int e = switch (b) { case 1 -> { x(a); yield a; } default -> a; }; }; }
