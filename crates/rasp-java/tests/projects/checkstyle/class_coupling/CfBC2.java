package p.q;
import java.math.BigDecimal;
import java.util.*;
import static java.lang.Math.abs;
import a.b.C.D;
class F0 { @X1.X2 int a; }
class F1 { @p.q.X3 int b; }
class F2 { @X1 int b; X1 a; }
class F3 { @X1.X2 int b; X1.X2 a; }
class F4 { @X1.X2 int b; X1 a; }
class F5 { @X1.X2 int b; X2 a; }
class F6 { X1.X2 b; X2 a; }
class F7 { X1.X2 b; p.X1.X2 a; X1 d; }
class F8 { p.q.X1 b; X1 a; }
class F9 { java.math.BigDecimal b; BigDecimal a; }
class G0 { a.b.C.D b; D a; }
class G1 { java.util.List b; List a; }
class G2 { java.lang.String b; String a; }
class G3 { p.q.G3 b; G3 a; }
class G4 { class H { G4 a; } }
class G5 { class H { H a; } }
class G6 { class H { } p.q.G6.H b; H a; G6.H c; }
class G7 { X1 . X2 a; X1.X2 b; }
class G8 { X1<String>.X2 a; X1.X2 b; }
class G9 { X1<String>.X2<X3> a; }
class H0 { Object a = X1::new; Object b = X2::f; Object c = X3[]::new; Object d = X4<X5>::new; Object e = p.X6::new; Object f = int[]::new; }
class H1 { Object a = X1[]::new; }
class H2 { Object a = X1<X2>::new; }
class H3 { Object a = p.X6::new; }
class H4 { Object a = X1[]::clone; }
class H5 { Object a = (X1 & X2) b; }
class H6 { Object a = (X1[]) b; }
class H7 { boolean a = b instanceof X1[]; }
class H8 { boolean a = b instanceof X1(X2 c, X3(X4 d)); }
class H9 { Object a = X1[].class; }
class I0 { Object a = new X1[] { }; }
class I1 { Object a = new @X1 X2(); }
class I2 { Object a = new @X1 int[2]; }
class I3 { Object a = new X1() { class I31 { X2 a; } X3 b; }; }
class I4 extends p.X1<X2> implements X3<X4>, q.X5 { }
class I5<T extends @X1 Object> { }
class I6 { List<@X1 X2> a; }
class I7 { <T> X1 a(T b) { return null; } }
class I8 { void a() { class X1 { X2 a; } new X1(); } }
class I9 { void a() { enum X1 { A; X2 a; } record X3(X4 b) { } interface X5 { X6 c(); } X7 d; } }
class J0 { enum K { A; X2 a; } record L(X4 b) { } interface M { X6 c(); } @interface N { X8 a(); } X7 d; }
class J1 { @X1(a = @X2) int a; }
class J2 { @X1({@X2, @X3}) int a; }
class J3 { int a = f(X1.a, X1.f(), X1.X2.f()); }
class J4 { void f() { X1: for (;;) { } } }
class J5 { void f() throws X1, p.X2 { } }
class J6 { void f() { try { } catch (final p.X1 | @X4 X2 a) { } } }
class J7 { X1 a, b; X1[] c; X1 d[]; }
class J8 { void f() { var a = 1; for (var b : c) { }  } }
class J9 { x.y.z a; x.y b; }
class K0 { Object a; java.lang.Object b; java.lang.Foo c; java.util.Foo d; }
class K1 { _x a; $y b; }
class K2 { Object a = new BigDecimal(1); Object b = new a.b.C.D(); }
class K3 { sealed interface X1 permits X2 { } }
class K4 { Object a = b instanceof final X1 c; }
class K5 { void m() { throw new X1(new X2()); } }
class K6 { Object a = new int[2]; Object b = new String[2]; Object c = new Object(); Object d = new K6(); }
class K7 { Object a = new X1().new X2(); Object b = c.new X3(); Object d = new X4<>().new X5<X6>(); }
class K8 { @Override int a; @Deprecated int b; @java.lang.Override int c; }
