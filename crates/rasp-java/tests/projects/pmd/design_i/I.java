package i;
class I {
  private int a; private int b = 1; private int c = 1, d; private final int e = 1; private volatile int f = 1; private static int g = 1; int h = 1; private int unused; private int[] arr = {};
  private int x1, x2, x3, x4, x5, x6, x7 = 1, x8, x9, y1, y2, y3, y4, y5, y6 = 2, y7, y8, y9, z1, z2, z3, z4, z5;
  I() { a = 1; x1 = 1; x1 = 2; if (a > 1) x2 = 1; x3 = 1; foo(); x3++; x4 = x4 + 1; for (int i = 0; i < 1; i++) x5 = i; x6 = 1; x7 = 2; this.x8 = 1; I.this.x9 = 1; y1 = 1; if (a > 2) return; y2 = 1; y3 = 1; }
  I(int q) { this(); d = 1; y4 = 1; }
  I(String q) { a = 1; x1 = 1; y1 = 1; y2 = 1; if (q == null) y5 = 1; else y5 = 2; try { y7 = 1; } catch (Exception e) { y7 = 2; } try { y8 = foo(); } finally { y9 = 1; } if (q == "") throw new Error(); z1 = 1; synchronized (this) { z2 = 1; } z3 = 1; Runnable r = () -> { z4 = 1; }; new Object() { { z5 = 1; } }; }
  { y3 = 1; } int foo() { return arr[0] + a; } void bar() { arr[0] = 1; new I().x6 = 1; }
  class In { int p = 1; private int q; In() { q = 1; q = 2; } public int r = 1; class Dp { public int s = 1; } }
  private class Pr { int p = 1; public int q = 2; int r; Pr() { r = 1; } class Dq { int z = 1; } } int use() { return new Pr().p; }
  @lombok.Data static class LD { private int v = 1; } @lombok.Setter static class LS { private int v = 1; } static class LF { @lombok.Setter private int v = 1; @picocli.CommandLine.Option(names = "") private int w = 1; private @Deprecated int z = 1; }
  Object an = new Object() { private int k = 1; int kk = 1; { kk = 2; } };
  void loc() { class Lo { private int w; int pub = 1; Lo() { w = 1; } Lo(int a) { this.w = a; } } }
  private int nev; private Object nev2; enum En { A; private int m; private int n = 1; En() { m = 1; } } record Re(int a) { private static int s = 1; } interface Itf { class C { private int m = 1; } }
}
class I2 { private int a, b, c, d, e, f, g, h; I2(boolean z) { while (z) { a = 1; } do { b = 1; } while (z); b = 2; c = 1; c += 1; d = 1; use(d = 2); e = z ? 1 : 2; f = f++; switch (e) { case 1: g = 1; break; default: g = 2; } h = 1; leak(this); h = 2; } void use(int a) {} static void leak(I2 z) {} }
class I3 { private int a = 1, b = 1, c, d; I3() { throw new Error(); } I3(int z) { a = 2; for (;;) { c = 1; } } I3(long z) { d = 1; System.exit(1); } }
class I4 { private int a; private String s; I4() { this(1); } I4(int a) { this.a = a; s = ""; } I4(I4 o) { a = o.a; o.a = 1; o.s = ""; } }
class I5 { private int a; { a = 1; } private int b; I5() { b = 1; } { b = 2; } private int c; I5(int z) { c = 1; Runnable r = new Runnable() { public void run() { c = 2; } }; } private int d; I5(long q) { class L { L() { d = 1; } } } }
