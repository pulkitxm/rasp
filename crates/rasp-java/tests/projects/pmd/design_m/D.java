package m;
import java.util.*;
class D1 { public int a, b, c, d; int e; public int getE() { return e; } void setE(int e) { this.e = e; } }
class D2 { private int a, b, c, d; public int getA() { return a; } public int getB() { return b; } public int getC() { return c; } public int getD() { return d; } private void x() {} }
class D3 { private int mA, _b, m_c; boolean on; public int a() { return mA; } public int getB() { return _b; } public int getC() { return m_c; } public boolean isOn() { return on; } public Boolean isOn2() { return on; } public void setOn(boolean o) { } public void work() {} public void work2() {} }
enum D4 { X; public int a, b, c, d; }
record D5(int a, int b) { public static int q, r, s, t, u; public int a() { return a; } }
interface D6 { int a = 1, b = 2, c = 3, d = 4; int getA(); }
class D7 { public int a, b, c, d; public void a1() {} public void a2() {} public void a3() {} public int getA() { return a; } public int getB() { return b; } }
class D8 { Object o = new Object() { public int a, b, c, d, e, f; }; }
class G {
  int a, b, c; List<String> l; D1 d; static int st;
  void m1() { a = 1; d.a = 2; int x = d.b + d.c + d.d; x = d.e; x = l.size() + d.getE(); d.setE(1); D1 z = new D1(); z.a = 1; int[] ar = {}; x = ar.length; System.out.println(); String s = "" + Integer.MAX_VALUE + Math.PI; }
  void m2() { b = 1; this.c = 2; }
  int m3() { return a + G.st; }
  void m4() { m1(); if (a > 1) if (b > 1) if (c > 1) if (a > 2 && b > 2 && c > 2 || a > 3) { } }
  void w1(int x) { switch (x) { case 1: case 2: case 3: case 4: case 5: case 6: case 7: case 8: case 9: case 10: case 11: case 12: case 13: case 14: case 15: case 16: case 17: case 18: case 19: case 20: case 21: case 22: case 23: case 24: case 25: case 26: case 27: case 28: case 29: case 30: case 31: case 32: case 33: case 34: case 35: case 36: case 37: case 38: case 39: case 40: case 41: case 42: } }
}
class Cp<T extends Number> extends ArrayList<String> implements Comparable<Cp<T>> {
  T t; List<String> a; List<Integer> b; List<String> a2; Map<String, List<String>>[] c; int[] d; D1 e, f; Cp<T> g; Cp<String> g2; Unknown u; Unknown[] uu; String s; java.math.BigDecimal h; Integer i; Object o; Runnable r; Cp<T>[] cc;
  Cp(java.util.regex.Pattern p, D2... q) throws java.io.IOException { for (D3 d : List.of()) { } for (D4 x = null; ; ) { } }
  public int compareTo(Cp<T> x) { try (java.io.Reader r = null) { java.util.Date w = null; var y = new java.sql.Date(1); } catch (java.net.SocketException e) { } java.util.function.Function<D5, D6> z = (D7 k) -> null; return 1; }
  void vv(int a) {} @Deprecated D8 dd() { return null; } D8 ee()[] { return null; }
  class In { G z; void q(Cp<T> z, In y, D8 k) { } interface Q { D1 a = null; D1 x(D2 z); class QQ { D1 a; } } enum Z { ; D1 a; } record RR(D1 a) { D2 b() { return null; } } }
  Object an = new Object() { D1 zz; HashSet<String> kk; };
}
