package a.b;
import java.util.*;
import java.io.*;
public class A {
  static int counter; public static int open; protected static List<String> list = null; static final int K = 1; private static int priv;
  int a, b[], c; public int p1, p2;
  void ex(Object o) throws Exception, RuntimeException, IOException, IllegalStateException {
    try { o.hashCode(); } catch (RuntimeException e) { throw e; }
    try { o.hashCode(); } catch (RuntimeException e) { throw new RuntimeException(e); }
    try { o.hashCode(); } catch (RuntimeException e) { throw new RuntimeException("x"); }
    try { o.hashCode(); } catch (RuntimeException e) { throw new java.lang.RuntimeException(e.getMessage()); }
    try { o.hashCode(); } catch (RuntimeException e) { throw new RuntimeException(e.getMessage(), e); }
    try { o.hashCode(); } catch (IllegalStateException | NullPointerException e) { throw e; }
    try { o.hashCode(); } catch (final IllegalStateException e) { throw e; } catch (RuntimeException e) { throw e; }
    try { o.hashCode(); } catch (IllegalStateException e) { throw e; } catch (RuntimeException e) { throw new Error(e); }
    try { o.hashCode(); } catch (IllegalStateException e) { throw e; } catch (RuntimeException e) { }
    try { o.hashCode(); } catch (RuntimeException e) { throw (e); }
    try { o.hashCode(); } catch (RuntimeException e) { throw e; } finally { o.notify(); }
    try (Reader r = null) { o.hashCode(); } catch (RuntimeException e) { throw e; }
    if (o == null) throw new NullPointerException(); 
    if (o == null) throw new java.lang.NullPointerException("x"); 
    NullPointerException n = new NullPointerException(); if (a > 1) throw n;
    throw new Exception("x");
  }
  void flow() {
    try { try { throw new IllegalStateException(); } catch (IllegalArgumentException e) { } } catch (IllegalStateException e) { }
    try { throw new IllegalStateException(); } catch (RuntimeException e) { }
    try { Runnable r = () -> { throw new IllegalStateException(); }; } catch (RuntimeException e) { }
    try { new Object() { { throw new IllegalStateException(); } }; } catch (IllegalStateException e) { }
    try { try { foo(); } catch (Exception e) { throw new RuntimeException(e); } } catch (RuntimeException e) { throw new IllegalArgumentException(e); }
    try { foo(); } catch (Exception e) { throw new RuntimeException(e); } finally { }
    try { switch (a) { case 1 -> throw new IllegalStateException(); default -> { throw new Error(); } } } catch (Throwable t) { }
  }
  void foo() throws Throwable { throw new Throwable(); }
  void foo1() throws java.lang.Exception { throw new Error("a"); }
  void foo2() { throw new RuntimeException("a"); }
  Runnable l = () -> { throw new RuntimeException("a"); };
  void nest(boolean x, boolean y) {
    if (x) { if (y) { if (x == true) { if (y) { foo2(); } } } }
    if (x) { } else if (y) { } else if (x) { } else if (y) { if (x) { if (y) {} } }
    if (x) { if (y) foo2(); }
    if (x) if (y) foo2();
    if (x) { if (y) foo2(); else foo2(); }
    if (x) { if (y) foo2(); } else { }
    if (x) { if (y) foo2(); ; }
    if (x) { int i = 0; if (y) foo2(); }
    if (x) while (y) if (x) if (y) { Runnable r = () -> { if (x) if (y) foo2(); }; }
    if (x == true || (false) != y && !(x == false)) foo2();
    if (true == x) foo2(); boolean b = Boolean.TRUE == x; Boolean z = x == Boolean.FALSE;
    if (x ? true : y) foo2();
    b = !(a == 1); b = !(a < 1); b = !(x instanceof Object); b = !!x; b = !(x ^ y); b = !(x && y); b = !(!x && y); b = !(!x || !y); b = x ? false : y; b = x ? y : true; b = x ? y : (false); b = x ? true : false;
    b = !(a != 1 && x); b = !(a >= 1 || a == 2);
    if (x) { return; }
  }
  boolean r(boolean x) { if (x) return true; else return false; }
  boolean r2(boolean x) { if (x) { return true; } return false; }
  boolean r3(boolean x) { if (x) { return true; } else { return counter > 1; } }
  boolean r4(boolean x) { if (x) { return a > 1; } return false; }
  boolean r5(boolean x) { if (x) { return a > 1; } foo2(); return false; }
  boolean r6(boolean x) { if (x) { return a > 1; } else if (a > 2) return true; else return false; }
  boolean r7(boolean x) { if (x) { return false; } else { return a > 1; } }
  boolean r8(boolean x) { if (x) { b[0] = 1; return false; } else { return a > 1; } }
  public void s1(String a, String b, String c, String... d) { }
  public void s2(String a, String b, String c, String d) { }
  void s3(String a, String b, String c, String d) { }
  public A(String a, String b, String c, String d) { }
  public static void s4(String a, java.lang.String b, final String c, String d) { }
  public A() {}
  public <T extends String> void s5(T a, T b, T c, T d) { }
  @Override public void finalize() throws Throwable { }
  @org.junit.Test public void t() throws Exception { }
  @org.junit.jupiter.api.Test void t2() throws Exception { }
  void close() throws Exception { }
  record R(int a, int b, int c, int d, int e, int f, int g, int h, int i, int j, int k) { public static int q; R { if (a > 1) if (b > 2) foo(); } static void foo() {} public void z() {} public R(int a) { this(a,1,1,1,1,1,1,1,1,1,1); } }
  interface I { int X = 1; void s(String a, String b, String c, String d); public void s0(String a, String b, String c, String d); void t() throws Exception; }
  enum E { P { public int q; public void m() {} }, Q; public int z; public E() {} static int w; public void m() {} public static class In {} }
  @interface An { public int x() default 1; public int Y = 2; public class Q { public int z; } }
  void sw(int a) {
    switch (a) { case 1: foo2(); foo2(); foo2(); foo2(); foo2(); foo2(); foo2(); foo2(); foo2(); foo2(); foo2(); foo2(); case 2: default: }
    switch (a) { case 1 -> { foo2(); foo2(); foo2(); foo2(); foo2(); foo2(); foo2(); foo2(); foo2(); foo2(); } default -> foo2(); }
    int z = switch (a) { case 1, 2, 3 -> { foo2(); foo2(); foo2(); foo2(); foo2(); foo2(); foo2(); foo2(); foo2(); yield 1; } default -> 2; };
    switch (a) { default: foo2(); foo2(); if (a > 1) foo2(); else { foo2(); } for (int i = 0, j = 1; i < 2; i++, j++) { ; } int k = 1; }
    switch (a) { }
    switch (a) { case 1: }
  }
}
class B { public int x; public void m() {} public B() {} public class C { public int y; } public interface D {} protected int z; public String toString() { return ""; } public static void main(String[] a) {} public static final int Q = 1; }
class T1 extends junit.framework.TestCase { public void testX() throws Exception {} public void x() throws Exception { } protected void setUp() throws Exception {} }
class T2 implements AutoCloseable { public void close() throws Exception { } }
abstract class T3 { abstract void z() throws Exception; public abstract void s9(String a, String b, String c, String d); Object o = new Object() { public int v; public void w() {} public static int u; }; }
