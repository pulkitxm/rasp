record A1(int a, int b) { A1(int a) { int b = 1; b = b + 1; } A1 { b = b + 1; } }
record A2(int a, int b) { A2(int a) { int b = 1; b = b + 1; } int f() { return a + b; } }
record A3(int a, int b) { A3(int a) { int b = 1; b = b + 1; } static int g() { return a; } }
record A4(int a, int b) { A4(int a) { a = a + 1; int b = 1; b = b + 1; } }
record A5(int a, int b) { A5(int a) { a = 1; int b = 1; b = b + 1; } }
class A6 { int a; int b; A6(int a) { a = a + 1; int b = 1; b = b + 1; } }
class A7 { int a; int b; void f(int a) { a = a + 1; int b = 1; b = b + 1; } }
class A8 { int a; int b; void f(int a) { b = b + 1; int b = 1; b = b + 1; a = a + 1; } }
class A9 { int a; int b; void f() { int a = 1; a = a + 1; int b = 1; b = b + 1; } }
class A10 { final int a; A10(int a) { new B() { void g() { a = a + 1; a = 1; } }; } }
class A11 { final int a; void f(int a) { new B() { B(int c) { a = a + 1; a = 1; } }; } }
class A12 { int a; void f(int a) { class B { B(int c) { a = a + 1; a = 1; } } } }
class A13 { int a; class B extends C { void f(int a) { a = a + 1; } } int f(int b) { return a; } }
class A14 { int a; void f(int a) { x(a -> { a = a + 1; }); x(b -> c -> { a = a + 1; a = 1; }); x(a -> c -> { a = a + 1; a = 1; }); } }
class A15 { int a; void f(int a) { x(a -> new B() { void g() { a = a + 1; a = 1; } }); } }
class A16 { int a; void f(int a) { int c = a = a + 1; b[a = a + 1] = 1; } }
class A17 { int a; void f() { int a = a + 1; int b = a = 1; } }
class A18 { int a; void f() { int a = 1; a = b; a = b.a; a = a(); a = "a"; a = x -> a; a = a[1]; } }
class A19 { int a; void f() { int a = 1; a = new B() { int c = a; }; a = new a(); a = (a) b; } }
class A20 { int a; void f() { int a = 1; for (a = a + 1; ; a = a + 2) { a = a + 3; } } }
class A21 { int a; void f() { int a = 1; for (int b = 1; ; ) { a = a + 3; } while ((a = a.b()) > 0) { } } }
class A22 { int a; void f() { int a = 1; for (int a = 2; ; ) { a = a + 3; } } }
class A23 { int a; void f() { for (int b : c) { int a = 1; a = a + 3; } return a; } }
class A24 { int a; void f() { for (int b : c) { int a = 1; a = a + 3; } this.a = 1; } }
class A25 { int a; int f() { try { int a = 1; a = a + 3; } finally { } return a; } }
class A26 { int a; int f() { try { int a = 1; a = a + 3; } finally { return a; } } }
class A27 { int a; int f() { try { } finally { int a = 1; a = a + 3; } return a; } }
class A28 { int a; int f() { try { return a; } finally { int a = 1; a = a + 3; } } }
class A29 { int a; int f() { switch (b) { case 1: int a = 1; a = a + 3; break; case 2: return a; } } }
class A30 { int a; int f() { switch (b) { case 1 -> { int a = 1; a = a + 3; } case 2 -> { return a; } } } }
class A31 { int a; int f() { if (b) { int a = 1; a = a + 3; } else if (c) { return a; } } }
class A32 { int a; int f() { if (b) { } else { int a = 1; a = a + 3; } return a; } }
class A33 { int a; int f() { if (b) { return a; } else { int a = 1; a = a + 3; } } }
class A34 { int a; int f() { do { int a = 1; a = a + 3; } while (this.a > 0); } }
class A35 { int a; int f() { while (this.a > 0) { int a = 1; a = a + 3; } } }
class A36 { int a; int f() { synchronized (this.a) { int a = 1; a = a + 3; } } }
class A37 { int a; int f() { l: { int a = 1; a = a + 3; } return a; } }
class A38 { int a; int f() { try { } catch (E e) { int a = 1; a = a + 3; } finally { return a; } } }
class A39 { int a; Object f() { int a = 1; a = a + 1; return new B() { int a; }; } }
class A40 { int a; Object f() { int a = 1; a = a + 1; return b.a; } }
class A41 { int a; Object f(int a) { a = a + 1; return new B() { void g(int a) { } }; } }
class A42 { int a; Object f(int a) { a = a + 1; return x(a -> 1); } }
class A43 { int a; void f() { x = a; class B { int a; void g() { x(a); int a = 1; a = a + 1; } } } }
class A44 { int a; void a() { int a = 1; a = a(1); } void f(int a) { a = a(1); } int a(int b) { } }
class A45 { boolean a() { } boolean b; void f() { b = a(); boolean b = b && a(); } }
enum A46 { B(1) { int f() { int a = 1; a = a + 1; } }; int a; A46(int a) { a = a + 1; } }
enum A47 { B; final int a; A47(int a) { a = 1; a = a + 1; } void f(int a) { a = a + 1; } }
interface A48 { int a = 1; class B { int a; void f(int a) { a = a + 1; a = 1; } } default void f() { a(); } void a(); }
interface A49 { class B { void f() { a(); } } void a(); }
class A50 { static int a; int b = a; static class B { int c; static void f() { c = 1; g(); } void g() { } } }
class A51 { int a; int f(int b, int... a) { return a; } int g(int b[], int a[]) { a = a + 1; a[0] = 1; } }
class A52 { void f() { g(); } class B { void g() { f(); } } static void g() { f(); } }
class A53 { void f() { g(); h(); } class B extends A53 { void g() { f(); h(); } } }
class A54 { int a; { a(); } static { a(); a = 1; } void a() { } static int b = a, c = a(); }
class A55 { int a; void f(int a) { a = a + 1; } int g() { return b; } int h() { return a; } }
class A56 { int a; void f(int a) { a = a + 1; } int g() { return b; } int h() { this.a = 1; } }
class A57 { int a; void f(int a) { a = a + 1; } int c; int h() { this.a = 1; } }
class A58 { int a; void f(int a) { a = a + 1; } ; int h() { this.a = 1; } }
class A59 { int a; void f() { int a = 1; a = a + 1; } int c; int h() { this.a = 1; } }
class A60 { int a; A60(int a) { a = a + 1; } int h() { this.a = 1; } }
class A61 { int a; A61(int a) { a = a + 1; } int h() { return a; } }
class A62 { int a; A62(int b) { int a = 1; a = a + 1; } int h() { return a; } }
class A63 { int a; void f() { { int a = 1; a = a + 1; } x(); this.a = 1; } }
class A64 { int a; void f() { { { int a = 1; a = a + 1; } } x(); this.a = 1; } }
class A65 { int a; void f() { for (;;) { int a = 1; a = a + 1; } x(); this.a = 1; } }
class A66 { int a; void f() { for (;;) { int a = 1; a = a + 1; } this.a = 1; } }
class A67 { int a; void f() { if (b) { int a = 1; a = a + 1; } this.a = 1; } }
class A68 { int a; void f() { if (b) { int a = 1; a = a + 1; } x(this.a); } }
class A69 { int a; void f() { if (b) { int a = 1; a = a + 1; } ; this.a = 1; } }
class A70 { int a; void f() { if (b) { int a = 1; a = a + 1; } int c = this.a; } }
class A71 { int a; void f() { if (b) { int a = 1; a = a + 1; } int c = 1, d = this.a; } }
class A72 { int a; void f() { if (b) { int a = 1; a = a + 1; } { int c = 1; int d = this.a; } } }
class A73 { int a; void f() { if (b) { int a = 1; a = a + 1; } class C { int d = this.a; int e() { this.a = 1; } } } }
class A74 { int a; void f() { if (b) { int a = 1; a = a + 1; } new B() { int d = this.a; }; } }
class A75 { int a; void f() { switch (b) { case 1 -> { int a = 1; a = a + 1; } case 2 -> { } case 3 -> { return a; } } } }
class A76 { int a; void f() { x(1, b -> { int a = 1; a = a + 1; }, 2, this.a); } }
class A77 { int a; void f() { x(1, b -> { int a = 1; a = a + 1; }, b -> this.a); } }
class A78 { int a; void f() { x(1, b -> { int a = 1; a = a + 1; }).c(this.a); } }
class A79 { int a; void f() { x(this.a, b -> { int a = 1; a = a + 1; }); } }
class A80 { int a; void f() { B c = b -> { int a = 1; a = a + 1; }, d = this.a; } }
class A81 { int a; void f() { try { int a = 1; a = a + 1; } catch (E e) { this.a = 1; } } }
class A82 { int a; void f() { try { } catch (E e) { int a = 1; a = a + 1; } catch (F e) { this.a = 1; } } }
class A83 { int a; void f() { try { } catch (E e) { int a = 1; a = a + 1; } catch (F e) { } catch (F e) { this.a = 1; } } }
class A84 { int a; void f() { try { } catch (E e) { int a = 1; a = a + 1; } finally { this.a = 1; } } }
class A85 { int a; void f() { try { } catch (E e) { int a = 1; a = a + 1; } this.a = 1; } }
class A86 { int a; void f() { do { int a = 1; a = a + 1; } while (b); this.a = 1; } }
class A87 { int a; void f() { while (b) { int a = 1; a = a + 1; } this.a = 1; } }
class A88 { int a; void f() { synchronized (b) { int a = 1; a = a + 1; } this.a = 1; } }
class A89 { int a; { int a = 1; a = a + 1; } { this.a = 1; } }
class A90 { int a; { int a = 1; a = a + 1; } int c; { this.a = 1; } }
class A91 { int a; B c = x(b -> { int a = 1; a = a + 1; }); int d = this.a; }
class A92 { int a; B c = b -> { int a = 1; a = a + 1; }; int d = this.a; }
class A93 { int a; void f(int a) { a = a + 1; } class B { int c; void g() { this.a = 1; } } }
class A94 { int a; void f() { switch (b) { case 1: int a = 1; a = a + 1; break; case 2: x(); case 3: return a; } } }
class A95 { int a; void f() { switch (b) { case 1: { int a = 1; a = a + 1; } x(); this.a = 1; } } }
class A96 { int a; void f() { switch (b) { case 1: { int a = 1; a = a + 1; } case 2: this.a = 1; } } }
class A97 { int a; void f() { switch (b) { case 1: { { int a = 1; a = a + 1; } } case 2: this.a = 1; } } }
class A98 { int a; void f() { switch (b) { case 1: x(); { { int a = 1; a = a + 1; } } this.a = 1; } } }
class A99 { int a; void f() { if (b) { } else { int a = 1; a = a + 1; } this.a = 1; } }
class A100 { int a; void f() { if (b) { } else { int a = 1; a = a + 1; } } int g() { this.a = 1; } }
class A101 { int a; void f(int a) { if (b) { a = a + 1; } } int g() { this.a = 1; } }
class A102 { int a; void f(int a) { x(a::b, b::a, this::a); } }
class A103 { int a; void f() { x(a::b, b::a, this::a, a::<T>b); } }
class A104 { int a; void f() { x(new B(a) { static int a; }); x(new B(a) { int a; }, new B<a>(a)); } }
class A105 { int a; void f() { x(b -> { int a; x(c -> a); x(c -> { x(a); x(d -> a); }); new B() { int e = a; int g() { return a; } }; }); } }
class A106 { int a; void f() { x(a -> { class B { int e = a; } }); x(a -> { new B() { { x(a); } }; for (;;) { x(a); } }); } }
class A107 { int a; void f(int a) { x(b -> c -> a); x(b -> c -> { a = 1; }); x(b -> new B() { int c = a; }); } }
class A108 { int a; void f() { for (int a = 1; ; ) { x(b -> a); new B() { int c = a; int g() { return a; } }; } } }
class A109 { int a; void f() { for (int a : b) { x(b -> a); new B() { int c = a; int g() { return a; } }; } } }
class A110 { int a; void f() { for (int a : a) { } for (B b : x(c -> a)) { } for (int a : x(c -> a)) { } } }
class A111 { int a; void f() { try (B a = a) { } try (B a = a; B b = a) { x(b -> a); } try (B b = a; B a = b) { } } }
class A112 { int a; void f() { try (B a = c) { a = 1; try { x(a); } catch (E e) { x(a); } } finally { x(a); } } }
class A113 { int a; void f() { int c = a, a = c, d = a; int a[] = {a}; } }
class A114 { int a; void f() { for (int i = a, a = i; ; ) { } for (int a = a; ; ) { } } }
class A115 { final int a; A115() { x(b -> { int a = 1; a = a + 1; }); } }
class A116 { final int a; A116() { if (b) { int a = 1; a = a + 1; } } }
class A117 { int a; A117(int a) { a = a + 1; } int g() { return b; } void h(int a) { a = 1; a = a + 1; } void i() { this.b = 1; } }
class A118 { int a; void f(int a) { a = 1; } int g() { return this.a; } }
class A119 { int a; abstract void f(int a); void g(int a) { a = 1; } B this_; }
class A120 { int a; void f(int a) { a = 1; } } class C { int g() { return this.a; } }
class A121 { int a; void f(int a) { a = 1; } /** x */ int g() { return this.a; } }
class A122 { int a; void f() { if (b) { int a = 1; a = a + 1; } /* x */ this.a = 1; } }
