package d;
import java.io.*;
interface Base { void b(); }
@Deprecated class R implements Base, Serializable {
  int a, b; /** x */ int c, d; public int e;
  private static final long serialVersionUID = 1L; static final long q = 1, serialVersionUID = 2; /** j */ static final Long serialVersionUID2 = 1L;
  private static final ObjectStreamField[] serialPersistentFields = {}; private static final ObjectStreamField serialPersistentFields[] = {}; static final ObjectStreamField[] serialPersistentFields = {};
  public R() {} protected R(int a) {} R(byte a) {} private R(long a) {} /** x */ public R(char c) { super(); } public R(short s) { this(); } public R(float f) { super(); f = 1; }
  public void b() {} @Override public String toString() { return ""; } @Override public void nope() {} /** x */ public int hashCode() { return 1; }
  public int getA() { return a; } public void setA(int a) {} /** x */ protected int getB() { return b; } public boolean isC() { return true; }
  protected void p() {} void pk() {} private void pr() {} /** x */ void pk2() {} // comment
  // not doc
  public void nd() {} /* not doc */ public void nd2() {} /**/ public void nd3() {}
  /// markdown
  public void md() {}
  /** dangling */ /** real */ public void two() {}
  /** first */ // then line
  public void three() {}
  @Deprecated /** after annotation */ public void four() {}
  public /** after modifier */ void five() {}
  Object o = new Object() { int inner; public void q() {} /** x */ public void r() {} };
  /** x */ class In { public In() {} private class Pr { public void m() {} public Pr() {} } }
  void loc() { class L { int z; public void m() {} } enum LE { A } interface LI { } record LR(int a) { } }
}
enum E { /** x */ A, B { int f; public void m() {} }; int g; E() {} E(int a) { } public void z() {} }
record Rec(int a) { Rec { } Rec() { this(1); } public int a() { return a; } static int s; public void w() {} }
@interface An { int v(); int K = 1; enum X { } }
interface If { int K = 1; void v(); /** x */ default void w() {} private void z() {} class Q { } }
class Inj { @javax.inject.Inject Inj() {} @org.springframework.beans.factory.annotation.Autowired Inj(int a) {} protected Inj(byte a) { } Inj(char a) { /* c */ } Inj(short a) { ; } Inj(long x) { super(); /* c */ } }
class Outer { class I2 { } class Sub extends I2 { Sub(Outer o) { o.super(); } Sub() { (this).toString(); } } }
