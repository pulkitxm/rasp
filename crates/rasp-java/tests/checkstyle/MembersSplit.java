package a;

class MembersSplit {
  class A
  { class B { } }
  class C {
    int a; } class D
    extends E { class F { } }
  N a = new N(
    ) { class F { } };
  N b = new
    N() { class F { } };
  N b1 =
    new N() { class F { } };
  N b2 = new N()
    { class F { } };
  @A
  class G { class H { } }
  @A class G1
  { class H { } }
  class G2 implements B,
    C { class H { } }
  class G3 { @A
    class H { } }
  class G4 { @A class H
    { } }
  class G5 { public
    class H { } }
  enum I { A; class B { } }
  enum I1 { A, B, C; class B { } }
  enum I2 {
    A; class B { } }
  enum I3 {
    A
    ; class B { } }
  enum I4 {
    A { }; class B { } }
  enum I5 { ; class B { } }
  enum I6 {
    A { int a;
    }; class B { } }
  enum I7 { A, B
    ; class B { } }
  enum I8 { A { class C { } }
    ; class B { } }
  record J(int a) { class K { } }
  record J1(int a) {
    record K() { } record L() { } }
  interface K { interface L { } }
  @interface K1 { @interface L { } }
  N c = new N() { void a() { } int b; };
  N d = new N() { void a() { b(); } int b; };
  N e = new N() { class C { } int b; int c; };
  N f = new N() { { } int b; };
  N g = new N() { { a(); } int b; };
  N h = new N() { class C {
    } int b; };
  class L { void a() { } int b; }
  class M { { } int b; }
  class O { static { } int b; }
  class P { O() { } int b; }
  class Q { class C {
    } int b; }
  class R { void a() {
    } int b; }
  class S { abstract void a(); int b; }
  class T { void a() { } void b(); }
  class U { void a() { } abstract void b(); int c; }
  class V { class W { } void b(); }
  class V1 { int a; class W { } void b(); int c; }
  class X { ; ; int b; }
  class Y { int a; ; int b; }
  class Z { class A { }; int b; }
  void a() { class A { } int b; }
  void b() { int a; class A { } int b; }
  void c() { class A { } b(); }
  void d() { b(); class A { } b(); }
  void e() { class A { } class B { } }
  void f() {
    class A { } class B { } int c; }
  void g() { { class A { } } int c; }
  void h() { new A() { }.b(); int c; }
  void i() { new A() { class B { } }.b(); int c; }
}
class Aa { } class Bb { } class Cc { int a; }
