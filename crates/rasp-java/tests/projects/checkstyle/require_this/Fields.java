class A1 { int a; int f() { int a = 1; a = a + 1; return a; } }
class A2 { int a; int f() { int a = 1; a = this.a + a; a = b(this); } }
class A3 { int a; int f() { int a = 1; a = 1; a = b + 1; { a = a + 2; } } }
class A4 { int a; void f() { int a = 1; x(b -> { a = a + 2; }); new B() { void g() { a = a + 2; } }; } }
class A5 { static int a; void f() { int a = 1; a = a + 2; } }
class A6 { final int a; void f() { int a = 1; a = a + 2; } }
class A7 { int a; static void f() { int a = 1; a = a + 2; } }
class A8 { int a; static { int a = 1; a = a + 2; } }
class A9 { int a; static void f(int a) { new B() { void g() { a = 1; a = a + 1; x(a); } }; } }
class A10 { int a; static void f() { new B() { void g() { a = 1; a = a + 1; x(a); } }; } }
class A11 { int a; static void f() { new B() { void g(int a) { a = 1; a = a + 1; x(a); } }; } }
class A12 { int a; static void f() { class B { void g() { x(a); } } } }
class A13 { int a; static void f() { x(b -> a); x(b -> { x(a); }); } }
class A14 { int a; static void f() { new B() { int c = a; static void g() { x(a); } }; } }
class A15 { int a; static { new B() { void g() { x(a); } }; } }
class A16 { int a; static class B { static void g() { x(a); } } }
class A17 { static class B { int a; static void g() { x(a); } void h() { x(a); } } }
class A18 { int a; static Object b = new B() { void g() { x(a); } }; }
class A19 { int a() { } static void f() { a(); } static int b = a(); static { a(); } int c = a(); { a(); } }
class A20 { static int a() { } int a(int b) { } void f() { a(); a(1); a(1, 2); } }
class A21 { int a(int b) { } static int a() { } void f() { a(); a(1); a(1, 2); } }
class A22 { int a(int b) { } void f() { a(); a(1); a(1, 2); } }
class A23 { int a() { } class B { void f() { a(); } } static class C { void f() { a(); } } }
class A24 { int a() { } class B { int a() { } void f() { a(); } } }
class A25 { int a() { } class B { static int a() { } void f() { a(); } } }
class A26 { static int a() { } class B { int a() { } void f() { a(); } } }
class A27 { int a() { } void f() { new B() { void g() { a(); } }; } }
class A28 { int a() { } void f() { new B() { int a() { } void g() { a(); } }; a(); } }
class A29 { int a() { } static void f() { new B() { void g() { a(); } }; } }
class A30 { void f() { new B() { int a() { } void g() { a(); } }; a(); } }
class A31 { int a() { } void f() { x(b -> a()); x(b -> { a(); }); } }
class A33 { int a() { } void f() { this.a(); super.a(); A33.this.a(); b.a(); A33.a(); this.<T>a(); a.a(); } }
class A34 { int a() { } void f() { x(this::a); x(A34::a); new a(); } }
class A35 { int a() { } A35() { this(a()); a(); } }
class A36 extends C { void f() { b(); } void b() { } }
enum A37 { B { void f() { a(); } int c() { } }, C(a()); int a() { } void g() { a(); c(); } }
interface A38 { default void f() { a(); b(); c(); } int a(); static int b() { } private int c() { } }
interface A39 { default void f() { a(); } default int a() { } class B { void g() { a(); } } }
record A40(int a) { void f() { a(); g(); b(); } void g() { } static void b() { } A40 { g(); } static void h() { g(); } }
record A41(int a) { A41 { x(a); a = 1; } A41(int b, int c) { x(a); g(); } void g() { } }
@interface A42 { int a(); class B { void f() { a(); } } }
class A43 { int a; class B extends a implements a { } }
class A44 { int a; void f() { assert a : a; throw a; } int g() { return a; } }
class A45 { int a; void f() { for (a = 1; a < 2; a++) { } for (x(a); ; x(a), a++) { } } }
class A46 { int a; void f() { for (B b : a) { } while (a) { } do { } while (a); if (a) { } switch (a) { } synchronized (a) { } } }
class A47 { int a; void f() { int b[] = a, c = a; B d = (B) a; E.b(a); a.b().c(a); } }
class A48 { int a; void f() { x("a" + a + "b"); a: b(); } }
class A49 { int a; void f() { try { } catch (a b) { } catch (a | c b) { } try (a b = c) { } try (a.b) { } try (a; b) { } } }
class A50 { int a; @B({a, a}) int c; @B(b = {a}) int d; @a.b int e; @B(a.b) int g; }
class A51<a> { int a; <a extends a> void f() { } List<? extends a> b; a[] c; a.b<a> d; int f(a.b c) throws a.b { } }
class A52 { int a; class a { } enum b { a, c } record d(int a) { } interface e { int a(); int a = 1; } }
class A53 { int a; void f() { a = x -> a; a = (a, b) -> a; x((B b, a c) -> { }); } }
class A54 { int a; void f() { b = c.new a(); b = a.new c(); x(a[]::new, a.b[]::new, a.b::new, c); } }
class A55 { int a; void f() { b = a.b; b.a = a; b.a.c = a; a.a.a = 1; a.a(a); (a).a = 1; (a.a).a = 1; } }
class A56 { int a; void f() { class a { } record b(int a) { } enum c { a } interface d { } a e; new a() { }; } }
class A57 { int a; int b = a + this.a; Object c = new B(a) { int d = a; }; { a = 1; } }
class A58 { int a; void f() { int b; { int a; } { x(a); } for (int a; ; ) x(a); x(a); } }
class A59 { int a; void f() { if (b) x(a); else { int a; x(a); } if (b) for (int a : c) x(a); else x(a); } }
class A60 { int a; void f() { x(b -> { int a; x(a); }, a); x((b, c) -> c -> a, a); x(a -> b -> a); x(a -> { x(a -> a); x(a); }); } }
class A61 { int a; void f() { l: { int a; } switch (b) { case 1: { int a; } x(a); break; case 2: x(a); int a; x(a); default: x(a); } } }
class A62 { int a; void f() { switch (b) { case 1 -> { int a; } case 2 -> { x(a); } default -> x(a); } } }
class A63 { int a; void f() { int c = switch (b) { case 1 -> { int a; yield a; } case 2 -> { yield a; } default -> a; }; } }
class A64 { int a; void f() { try { } catch (E b) { x(a); int a; x(a); } finally { int a; x(a); } } }
class A65 { int a; void f() { try { } catch (E a) { int b = a; new B() { int g() { return a; } }; x(c -> a); } } }
class A66 { int a; void f() { try (B b = c; B a = b) { } catch (E c) { x(a); } } }
class A67 { int a; void f() { try (B b = c; B a = b) { new B() { int g() { return a; } }; } } }
class A68 { int a; void f() { for (int i = 0, a = 1; i < a; i++) { } for (int i = a, a = 2; ; ) { } } }
class A69 { int a; void f(int b, int a) { x(a); } void g(final int... a) { x(a); } abstract void h(int a); void i() { x(a); } }
class A70 { int a; int f(int a) { a = a + 1; } int g() { return a; } }
class A71 { int a; int f(int a) { a = a + 1; a = 1; } int g() { this.a = 1; } }
class A72 { int a; int g() { return a; } int f(int a) { a = a + 1; } }
class A73 { int a; int f() { int a = 1; a = a + 1; } int g() { this.a = 1; } }
class A74 { int a; int f() { int a = 1; a = a + 1; } int g() { return a; } }
class A75 { int a; int f() { int a = 1; a = a + 1; } class B { int a; int g() { return a; } } }
class A76 { int a; int f() { int a = 1; a = a + 1; } int b = x(this.a); }
class A77 { int a; int g() { return a; } int f() { int a = 1; a = a + 1; } }
class A78 { int a; { int a = 1; a = a + 1; } int g() { return a; } }
class A79 { int a; int f() { if (b) { int a = 1; a = a + 1; } } int g() { return a; } }
class A80 { int a; class B { int f() { int a = 1; a = a + 1; } } int g() { return a; } }
class A81 { int a; int f() { int a = 1; a += a; a -= b; a = a; } }
class A82 { int a; @B(a) void f(int a) { } <a> void g(int a) { } void h(@B(a) int b, int a) { } }
class A83 { int a; static void f() { new B() { { x(a); a = 1; int a = 1; a = a + 1; } }; } }
class A84 { int a; static { new B() { { x(a); } int c = a; }; } }
class A85 { int a; void f() { new B() { static { x(a); } int c = a; }; } }
@B(a) class A86 { int a; class C<a> { } @B(a) class D { int a; } }
class A87 { int a; class B { class C extends a { int a; } } static class D extends a { } }
class A88 { int a; void f() { try (a.b; B c = a; this.a) { } } }
class A89 { int a; List<? super a> b; int c = (a & b) d; List<a.b> e; Map<a, a.b[]> f; }
class A90 { int a; sealed class B permits a { } class C<b extends a & c> { } }
class A91 { int a; void f() { continue_: for (;;) { break a; } } }
class A92 { int a; void f(int a) { x(b -> { int a = 1; a = a + 1; }); } }
class A93 { int a; void f(int a) { new B() { static void g() { a = a + 1; a = 1; } }; } }
class A94 { int a; void f(int a) { new B() { static void g() { new C() { void h() { a = a + 1; a = 1; } }; } }; } }
class A95 { int a; A95(int a) { new B() { B(int a) { a = a + 1; a = 1; } }; } }
class A96 { static int a; class B { int a; } void f(int a) { a = a + 1; } }
class A97 { int a; class B { int f() { a(); int a = a(1); return a; } } void a() { } void a(int b) { } }
class A98 { int a; int f(int a) { a++; a = a + 1; return x(b.a); } }
class A99 { int a; int f(int a) { a = a + 1; return b.a; } int g(int a) { a = a + 1; return B::a; } int h(int a) { a = a + 1; return (a) b; } }
class A100 { int a; void f(int a) { a = (b = this.a); } void g(int a) { a = b = 1; a = b = a; } }
class A101 { int a; int f() { int a = 1; while (b) { a = a + 1; if (c) { a = a + 1; return a; } } } }
class A102 { int a; void f() { for (int i = 0; ; ) { int a = 1; for (;;) { a = a + 1; } } } int g() { return a; } }
class A103 { int a; void f() { switch (b) { case 1: return a; case 2: int a = 1; a = a + 1; } } }
class A104 { int a; void f() { switch (b) { case 1: return a; case 2: { int a = 1; a = a + 1; } case 3: this.a = 1; } } }
class A105 { int a; void f() { this.a = 1; switch (b) { case 2: { int a = 1; a = a + 1; } } return a; } }
class A106 { int a; void f() { switch (b) { case 1 -> { return a; } case 2 -> { int a = 1; a = a + 1; } } this.a = 1; } }
class A107 { int a; void f() { l: { this.a = 1; { int a = 1; a = a + 1; } } } }
class A108 { int a; void f() { { { int a = 1; a = a + 1; } } this.a = 1; } }
class A109 { int a; void f() { { this.a = 1; { { int a = 1; a = a + 1; } } } } }
class A110 { int a; void f() { do { { int a = 1; a = a + 1; } } while (this.a); } }
class A111 { int a; void f() { x(1, b -> { int a = 1; a = a + 1; }, this.a); } }
class A112 { int a; void f() { x(1, new B() { void g() { int a = 1; a = a + 1; } }, this.a); } }
class A113 { int a; void f() { x(1, switch (b) { default -> { int a = 1; a = a + 1; } }, this.a); } }
enum A114 { B { void f() { int a = 1; a = a + 1; } }, C { int g() { return a; } }; int a; }
enum A115 { B { int a; }; static int a; void f() { x(a); } }
enum A116 { B { static int a() { } }; int a() { } void f() { a(); } }
enum A117 { B { void f() { a(); } static void a() { } }, C { void f() { a(); } void a() { } } }
class A118 { int a; void f(int a) { try { a = a + 1; } catch (a.b c) { } finally { a = 1; } } }
class A119 { int a = 1; int b = this.a = a; int c = a = a; }
class A120 { void a(int a) { a(a); a = a(1); } int a; }
record A121(int a) { int b() { a(); return a() + a; } int a() { return a; } static A121 c() { return new A121(a); } }
record A122(int a) { record B(int b) { B { x(a); } B(int c, int d) { this(a); } } }
class A123 { int a; class B { record C(int c) { C { a = 1; a(); } } } void a() { } }
class A124 { int a; void f() { int a[] = {1}; a[0] = a[1]; a = a; } }
class A125 { int a; void f() { for (int a = 1, b = a; ; ) { int c = a; } } void g() { for (B a : x(a)) { } } }
class A126 { final int a; A126() { int a = 1; new B() { void g() { a = a + 1; } }; } }
class A127 { final int a; void f() { int a = 1; new B() { B(int c) { a = a + 1; } }; } }
class A128 { final int a; A128() { new B() { { int a = 1; a = a + 1; } }; } }
class A129 { int a; static void f() { int a = 1; new B() { void g() { a = a + 1; } }; } }
class A130 { int a; void f() { int a = 1; new B() { static void g() { a = a + 1; } }; } }
class A131 { int a; static { new B() { void g() { int a = 1; a = a + 1; } }; } }
class A132 { int a; record B(int b) { B { new C() { int c; int d() { return a + c; } int e = a; }; x(b -> a); } } }
class A133 { int a; record B(int b) { B { a: b(); switch (b) { case a: } } } }
record A134(int a) { A134 { class D { int e; void g(int e) { x(e); e = e + 1; a = 1; } void h() { x(e); e = 1; } } } }
class A135 { int a; record B(int b) { B { new C() { void g(int a) { a = a + 1; a = 1; } void h() { int a = 1; a = a + 1; } }; int a = 1; a = a + 1; } } }
class A136 { int a() { } record B(int b) { B { x(a()); x(b -> a()); new C() { int d() { return a(); } }; } int a(int c) { } } }
class A137 { int a; @interface B { int a = 1; class C { void f() { x(a); } } } @interface D { int b(); class C { void f() { x(a); } } } }
class A138 { int a() { } interface B { static void f() { a(); } default void g() { a(); } int c = a(); } }
class A139 { int a() { } @interface B { int a(); class C { void g() { a(); } } } }
class A140 { int a; void f() { { int a; } class B { int a; } int b = a; } void a() { a = 1; } int a(int c) { return c; } }
class A141 { int a; { int a; } int b = a; static int a() { a(); a(1); } }
class A142 { int a; void f(int a) { class C extends a { void g() { a = a + 1; } } record D(int d) { void g() { a = a + 1; } } interface E { default void g() { a = 1; a = a + 1; } } enum F { G; void g() { a = a + 1; } } } }
class A143 { int a; void f(int b) { l: a = 1; if (b) a = 1; else a = 2; for (;;) a = 3; do a = 1; while (b); while (b) a = 4; } }
class A144 { int a; void f(Object b) { if (b instanceof final C a && a) { } if (!(b instanceof C a)) { return; } x(a); } }
class A145 { int a; void f() { x(new int[a], new a[1], new a.b[1], new int[] {a}); int[] c = {a, a}; int[][] d = {{a}}; } }
class A146 { int a; void f() { x(a ? a : a, a + a - a, -a, !a, ~a, a++, --a, a[a], (int) a, (a) a, a instanceof B, a.b, a.b.c, (a).b, a[1].a); } }
class A147 { int a; void f() { x(a.class, a[].class, a.b.class, a.this, a.super.b(), int.class); } }
class A148 { int a; void f() { b.<a>c(); b.<a.d>c(); new <a>b(); x(b::<a>c, b::<a.e>new); this.<a>b(); } }
class A149 { int a; void f(int a) { x(b -> { a = 1; }); x(() -> { a = 1; return a; }); } }
class A150 { int a; int f(int a) { x(b -> { this.a = 1; }); a = 1; } }
class A151 { int a; void f(int a) { assert (a = 1) > 1 : a = a + 1; } }
class A152 { int a; void f(int a) { a >>>= 1; a %= 1; a |= 1; a <<= a; a ^= 1; a &= 1; a /= 1; a *= 1; a >>= 1; } }
class A153 { int a, b, c; A153(int a, int b, int c) { a = b; this.b = b; c = c.d(); b = b(b); } }
class A154 { int a, b, c; int f(int a, int b, int c) { a = b; this.b = b; c = c.d(); b = b(b); return c; } }
class A155 extends B { int a; void f(int a) { a = (B) a; a = a == null ? 1 : a; a = 1 + (2 * (a)); a = b[a]; a = x(y(a)); a = b.c(d -> a); } }
class A156 { int a; void f(int a) { a = b.a; a = b.a(); a = a.a; a = b.c(b::a); a = b instanceof C a; a = new a(); a = b.<a>c(); } }
class A157 { int a; void f(int a) { a = 1; class L { int g() { return a; } } a = a + 1; } }
class A158 { int a; void f(int a) { a = 1; a = a + 1; class L { void g() { return; } } } class M { int h() { return this.a; } } }
class A159 { int a; void f() { for (int i = 0; i < 1; i++) { int a = 1; a = a + 1; } int a = 1; a = a + 1; } }
class A160 { void f(int b) { new B() { int b; void g() { b = b + 1; } }; b = b + 1; } int c; }
class A161 { int a; void f(boolean c) { boolean a = false; if (c) { a = a || c; } if (c) { a |= c; } } boolean isA() { return a; } }
class A162 { int a; A162(int a) { a = a + 1; } A162(int b, int a) { this.a = 1; } }
class A163 { int a; void f(int a) { a = a + 1; } A163(int b) { this.a = 1; } }
class A164 { int a; void f(int a) { a = a + 1; } A164(int b) { return a; } }
enum A165 { B(1) { void g(int a) { a = a + 1; } }, C(2) { int h() { return a; } }; int a; }
enum A166 { B(1) { void g(int a) { a = a + 1; } }; int a; int h() { return a; } }
class A167 { int a; Object b = new Object() { void f(int a) { a = a + 1; } }; int h() { return a; } }
class A168 { int a; void f() { yield_(a); int b = switch (a) { case 1: yield a; default: yield (a); }; } }
