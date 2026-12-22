package a;
import java.util.*;
class U {
  int f; static int sf; final int ff; int g = 1; static int sg = 2; { g = 3; } static { sg = 3; sg = 4; } { sf = 9; } int k = 1; { k = 2; }
  U() { ff = 1; f = 1; f = 2; } U(int a) { ff = 2; sf = 3; sf = 4; k = 7; }
  void m(int p, final int q, String... v) { p = 1; int a = 1; a = 2; int b = 3; b = b + a; int c; c = 1; c = 2; use(c); p = 4; v = null; }
  void n(int p) { int i = 0; i++; ++i; i += 1; int j = 0; use(++j); use(j++); int k; k = 1; use(k = 2); int l = 0; int ll = l++; for (int z = 0; z < 1; ++z) { } int y = 0; for (;; ++y) { } }
  void lo(List<String> li, boolean b) { for (String s : li) { } for (String s : li) { s = "x"; } for (String ignored : li) { } for (String unused : li) { } int x = 0; while (b) { x = 1; } int y = 0; while (b) { y = 1; use(2); y = 2; } int z = 0; for (int i = 0; i < 9; i++) { z = i; } int w = 0; do { w = w + 1; } while (b); }
  void tr() { try { use(1); } catch (Exception e) { } try { use(1); } catch (Exception ignored) { } try { use(1); } catch (Exception e) { e = null; } int x = 0; try { x = 1; use(1); x = 2; } finally { x = 3; } int y = 0; try { y = 1; use(1); y = 2; } catch (Exception e) { use(y); } try (java.io.InputStream s = null) { } catch (Exception e) { } try (java.io.InputStream ignored1 = null) { } catch (Exception e) { } }
  void co(boolean a, boolean b) { int x = 0; if (a) x = 1; else if (b) x = 2; else x = 3; int y = 0; if (a) { y = 1; } y = 2; use(y); int z = 0;
    if (a) { z = 1;
    } else if (b) {
      z = 2;
    } else { z = 3; z = 4;
    }
    z = 5; use(z);
    int q = 1; q =
      2; q = (3); use(q); int r = (1); int s = r = 5; int t = s++; int u = (t = 2); boolean n = a && (u = 1) > 2; u = 7;
    int sw = 0; switch (u) { case 1: sw = 1; break; case 2: sw = 2; default: sw = 3; } sw = 4;
    int sx = switch (u) { case 1 -> sw = 1; default -> { sw = 2; yield 3; } }; }
  void fi() { f = 1; f = 2; this.f = 3; this.f = 4; use(1); f = 5; sf = 1; sf = 2; U.sf = 3; g = 1; g++; ++g; g = 2; U o = null; o.f = 1; o.f = 2; U.this.f = 8; f = 9; }
  static void st() { sf = 1; sf = 2; sg++; sg = 1; }
  void use(int a) { } int get() { return f + g + sf + sg; }
  Runnable r = () -> { int x = 1; x = 2; use(x); }; void lam(boolean b) { int x = 1; Runnable q = () -> use(x); java.util.function.IntUnaryOperator o = i -> { i = 2; int j = 1; j = 2; return i; }; new Object() { int h = 1; void z() { h = 1; h = 2; int e = 1; } }; int late; Runnable w = () -> { int d; d = 1; }; late = 3; }
  record Re(int a, int b) { Re { a = 1; a = 2; b++; } Re(int c) { this(c, 1); c = 3; } void m() { int x = a; } } record Re2(int a) { Re2 { int z = 1; if (a > 1) a = 3; a = 2; } }
  enum En { A(1), B { int x = 1; void m() { x = 2; x = 3; } }; int v; En() { } En(int q) { v = 1; v = 2; } }
  abstract static class Ab { abstract void a(int x); native void b(int y); void c(int z) { throw new RuntimeException(); } int d(int z) { return 1; } } interface I { void a(int x); default void b(int x) { x = 1; } }
  static class Fo { int a = 1; int b = a; int c; Fo() { c = 1; this.c = 2; a = 3; } Fo(int z) { this(); c = 5; c = 6; } int s() { return a + b + c; } } static class Fp { private int a = 1; Fp() { a = 2; } } static class Fq { int a = 1; { a = 2; } Fq() { m(); a = 3; } void m() { } } static class Fr { static int x = 1; static { x = 2; } { x = 3; } Fr() { x = 4; } }
  int labels(boolean b) { int x = 0; a: for (;;) { x = 1; for (;;) { x = 2; if (b) continue a; if (!b) break a; x = 3; } } x = 5; return 1; } int ass() { int x = 1; assert (x = 2) > 1 : x = 3; x = 4; return 1; } void pat(Object o) { if (o instanceof String s) { s = ""; } if (o instanceof String s && s.length() > 1) { } int x = 1; synchronized (this) { x = 2; } switch (o) { case String t -> { t = "z"; } default -> { } } }
  int arr(int[] a, int i) { a[0] = 1; a[i = 2] = i = 3; int j = 1; a[j]++; a[j++] = 2; int[] b = {1}; b = new int[] {2}; b[0] = 1; int c = 1, d = c = 2; return i; } void nested(boolean a, boolean b) { int x = 0; for (int i = 0; i < 3; i++) { for (int j = 0; j < 3; j++) { x = 1; if (a) { x = 2; continue; } if (b) { break; } x = 3; } x = 4; } while (a) { int q = 1; q = 2; { int z = 3; z = q; } } }
}
