package p.q;
class F0 { class H { p.q.H a; } }
class F1 { class H { p.q.F1.H a; } }
class F2 { X1<X2>.X3 a; X1.X3 b; }
class F3 { X1<String>.X3 a; X1<Integer>.X3 b; }
class F4 { X1<String>.X3 a; X1<String>.X3 b; }
class F5 { X1<String>.X3<X4> a; X1<Integer>.X3<X5> b; X1.X3<X6> c; }
class F6 { X1.@X2 X3 a; X1.X3 b; X3 c; X1 d; }
class F7 { @X2 X1 a; X1 b; }
class F8 { X1<X2> a; X1 b; X1<X3>[] c; }
class F9 { Object a = new X1<X2>.X3(), b = new X1.X3(); X1.X3 c; X1<X2>.X3 d; }
class G0 { void f() { try { } catch (@X4 X2 | X1 a) { } } }
class G1 { void f() { try { } catch (X1 | @X4 X2 a) { } } }
class G2 { void f() { try { } catch (X1 | @X4 X2 | X3 a) { } } }
class G3 { void f() { try { } catch (p.X1 | X3 a) { } } }
class G4 { void f() { try { } catch (p.X1 | p.X2 | p.X3 a) { } } }
class G5 { void f() { try { } catch (X3 | p.X1 a) { } } }
class G6 { Object a = (X1 & p.X2 & X3) b; }
class G7 { Object a = (@X1 X2) b; Object c = (X4<X5>) b; Object d = (p.X6) c; }
class G8 { Object c = (X1<X2> & X3<X4>) b; }
class H0 extends @X1 X2 implements @X3 X4 { }
class H1 { void f(@X1 X2 this) { } }
class H2 { Object a = b instanceof @X1 X2; }
class H3 { Object a = @X1 X2::new; Object b = p.X3<X4>::new; }
class H5 { Object a = new p.@X1 X2(); }
class H6 { Object a = new @X1 X2[1]; }
class H7 { Object a = new @X1 X2[]{ }; }
class H8 { X1 a[] @X2 [], b; }
class H9 { void f(X1 @X2 ... a) { } }
class I0 { X1 f() @X2 [] { return null; } }
class I1 { Object a = X1.super.f(); Object b = X2.this; Object c = X3.<X4>f(); }
class I2 { void f() { for (final @X1 X2 a : b) { } } }
class I3 { Object a = switch (b) { case X1.A -> 1; case p.X2 c when d -> 2; case X3(var e, @X4 X9 f) -> 3; default -> 0; }; }
class I4 { Object a = new X1() { Object b = new X2(); void f() { class X3 { Object c = new X4(); } } }; }
class I5 { X1(X2 a) { this(new X3()); } }
class I6 { Object a = int.class; Object b = (int) c; Object d = (int[]) c; Object e = b instanceof int[]; void f() { } }
class I7 { short a; byte b; char c; float d; double e; long f; boolean g; int h; void i() { } }
