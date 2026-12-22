package p.q;
import java.math.BigDecimal;
import java.util.*;
import static java.lang.Math.abs;
import a.b.C.D;
class A0 { X1 a; }
class A1 { X1 a; X1 b; X2 c; }
class A2 extends X1 { }
class A3 implements X1, X2 { }
class A4<T extends X1> { }
class A5 { <T extends X1 & X2> void m() { } }
class A6 { List<X1> a; }
class A7 { Map<X1, X2[]> a; }
class A8 { void m(X1 a) throws X2 { } }
class A9 { X1 m() { return null; } }
class B0 { Object a = new X1(); }
class B1 { Object a = X1.m(); }
class B2 { Object a = (X1) b; }
class B3 { boolean a = b instanceof X1; }
class B4 { boolean a = b instanceof X1 c; }
class B5 { Object a = X1.class; }
class B6 { Object a = X1::new; }
class B7 { Object a = new X1[2]; }
class B8 { Object a = new X1() { X2 b; }; }
class B9 { @X1 int a; }
@X1 class C0 { }
class C1 { void m() { try { } catch (X1 | X2 e) { } } }
class C2 { void m() { throw new X1(); } }
class C3 { X1.X2 a; }
class C4 { p.r.X1 a; }
class C5 { java.math.BigDecimal a; }
class C6 { BigDecimal a; }
class C7 { D a; }
class C8 { T a; class E { X1 b; X2 c; } }
class C9 { class E { X1 b; X2 c; } X3 d; }
class D0 { D0 a; }
class D1 { class E { } E a; }
class D2 { X1 a; String b; int c; List d; Object e; Integer f; }
class D3 { void m() { X1 a; for (X2 b : c) { } } }
class D4 { void m() { f((X1 a) -> b); } }
class D5 { void m() { try (X1 a = b) { } } }
class D6 { void m() { switch (a) { case X1 b -> c(); case X2(X3 d) -> c(); } } }
class D7 { void m(X1... a) { } }
class D8 { X1[] a; X2[][] b; }
class D9 { @X1(X2.class) int a; }
interface E0 extends X1 { }
interface E1 { X1 m(); }
enum E2 implements X1 { A; X2 a; }
enum E3 { A(new X1()) { X2 a; } }
@interface E4 { X1 a(); X2 b() default @X3; }
record E5(X1 a, X2 b) { }
record E6(@X1 int a) implements X2 { X3 c() { return null; } }
class E7 { X1 a() { class F { X2 b; } return null; } }
class E8 { List<? extends X1> a; List<? super X2> b; }
class E9 { void m() { X1.<X2>f(); new <X1>X3(); } }
class F0 { @X1.X2 int a; @p.q.X3 int b; }
class F1 { void m(X1 this) { } }
class F2 { void m(@X1 int a) { @X2 int b; } }
class F3 { X1<X2<X3>> a; }
class F4 { p.r.X1<X2> a; }
class F5 { x1 a; }
class F6 { Object a = new p.r.X1(); }
class F7 { Object a = new X1<X2>(); }
class F8 { Object a = new X1<>() { }; }
class F9 { X1 a; X1.B b; a.X1 c; }
class G0<T> { T a; T b() { return null; } }
class G1 { X1 a; } class G2 { }
class G5 { static { X1 a; } { X2 b; } }
class G6 { int a() throws p.X1, X2 { } }
class G7 { X1 @X2 [] a; }
class G8 { X1.@X2 X3 a; }
class G9 { Object a = b.new X1(); }
