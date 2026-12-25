class A1 { int a; void f() { new G() { int a; void g() { x(a); } }; } class G { int a; } }
class A2 { int a() { } void f() { new G() { int a() { } void g() { a(); } }; } class G { int a() { } } }
class A3 { int a() { } void f() { new G() { int a(int b) { } void g() { a(); a(1); } }; } class G { int a() { } } }
class A4 { int a; int a() { } void f() { new G() { void g() { x(a); a(); } }; } interface G { int a = 1; int a(); } }
class A5 { int a; int a() { } void f() { new G() { void g() { x(a); a(); } }; } interface G extends H { } interface H { int a = 1; int a(); } }
class A6 { int a; int a() { } void f() { new G() { void g() { x(a); a(); } }; } interface G extends I, H { } interface H { int a = 1; int a(); } }
class A7 { int a; int a() { } void f() { new G() { void g() { x(a); a(); } }; } class G implements H { } interface H { int a = 1; int a(); } }
class A8 { int a; int a() { } void f() { new G() { void g() { x(a); a(); } }; } class G extends I implements J, H { } interface H { int a = 1; int a(); } }
class A9 { int a; int a() { } void f() { new G() { void g() { x(a); a(); } }; } class G extends b.H { } class H { int a; int a() { } } }
class A10 { int a; int a() { } void f() { new G() { void g() { x(a); a(); } }; } class G extends H.b { } class H { int a; int a() { } } }
class A11 { int a; int a() { } void f() { new G() { void g() { x(a); a(); } }; } class G extends H<b> { } class H<c> { int a; int a() { } } }
class A12 { int a; int a() { } void f() { new c.G() { void g() { x(a); a(); } }; } class G { int a; int a() { } } }
class A13 { int a; int a() { } void f() { new G.c() { void g() { x(a); a(); } }; } class G { int a; int a() { } } }
class A14 { int a; int a() { } void f() { b.new G() { void g() { x(a); a(); } }; } class G { int a; int a() { } } }
class A15 { int a; int a() { } void f() { new G() { void g() { x(a); a(); } }; } class G extends H { } class H extends I { } class I { int a; int a() { } } }
class A16 { int a; int a() { } void f() { new G() { void g() { x(a); a(); } }; } class G extends H { } class H extends G { } }
class A17 { int a; int a() { } void f() { new G() { void g() { x(a); a(); } }; } enum G { a; int a() { } } }
class A18 { int a; int a() { } void f() { new G() { void g() { x(a); a(); } }; } @interface G { int a(); } }
class A19 { int a; int a() { } void f() { new G() { void g() { x(a); a(); } }; } record G(int a) { } }
class A20 { int a; int a() { } void f() { new G() { void g() { x(a); a(); } }; } record G(int b) { static int a; int a() { } } }
class A21 { int a; int b() { } void f() { new G() { void g() { x(a); b(); } }; } class G extends H { int a; } class H { int b() { } } }
class A22 { int a; int b() { } void f() { new G() { void g() { x(a); b(); } }; } class B { class G { int a; } } class C { class G { int b() { } } } }
class A23 { int a; int b() { } void f() { new G() { void g() { x(a); b(); } }; } class B { class G { int b() { } } } class C { class G { int a; } } }
class A24 { int a; void f() { new G() { void g() { x(a); } }; } class G extends H { } class B { class H { int a; } } class H { } }
class A25 { int a; void f() { new G() { void g() { x(a); } }; } class G extends H { } class B { class H { } } class H { int a; } }
class A26 { int a; void f() { new G() { void g() { x(a); } }; } class G extends G { int a; } }
class A27 { int a; void f() { new @C G() { void g() { x(a); } }; } class G { int a; } }
class A28 { int a; enum E { X { void g() { x(a); } } } class X { int a; } }
class A29 extends G { int a; int a() { } class B extends G { void g() { x(a); a(); } } class G { int a; int a() { } } }
class A30 { int a; void f() { new G() { void g() { x(a); } }; } class G { class H { int a; } void h() { int a; } } }
class A31 { static int a; void f() { new G() { void g() { x(a); } }; } class G { int a; } }
class A32 { void f() { new G() { int a; void g() { x(a); new G() { void h() { x(a); } }; } }; } class G { int a; } }
class A33 { Object o = new G() { void g() { x(a); a(); } }; class G { int c; } int a; int a() { } }
class A34 { class T { int a; void f() { new T() { void g() { x(a); } }; } } }
class A35 { class T { int a; void f() { new T() { T g() { return new T() { void h() { x(a); } int i = a; }; } int j = a; }; } } }
