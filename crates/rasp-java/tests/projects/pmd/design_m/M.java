package m;
import java.util.*;
import java.util.function.*;
public class M {
  int f1, f2 = 1 > 2 && f1 > 3 ? 1 : 2; { if (f1 > 1 || f2 > 1) f1 = 2; } static { int q = 0; while (q < 1) q++; }
  M() { if (f1 > 1) f2 = 1; else if (f2 > 1) f1 = 2; else f1 = 3; }
  M(int a) { this(); for (;;) { if (a > 1) break; if (a > 2) continue; } }
  int a(int x, String s, Object o, boolean b, int[] arr) {
    lab: for (int i = 0; i < x && b || x > 3; i++) { for (int j : arr) { if (j > 1) continue lab; else if (j > 2) break lab; } }
    do { x++; } while (x < 10 && (b || !b) && x > 2);
    switch (x) { case 1: case 2: x++; break; case 3: { if (b) return 1; } default: x--; }
    switch (x) { case 1, 2 -> x++; case 3 -> { if (b) return 1; } default -> throw new RuntimeException(); }
    int y = switch (s) { case "a" -> 1; case "b", "c" -> { if (b) yield 2; yield 3; } default -> x > 1 ? 1 : b ? 2 : 3; };
    try { a(1, s, o, b, arr); } catch (IllegalStateException | IllegalArgumentException e) { x++; } catch (RuntimeException e) { if (x > 1) throw e; } finally { if (b && x > 1) x = 1; }
    try (java.io.Reader r = null; var q = new java.io.StringReader("")) { x++; } catch (Exception e) { }
    synchronized (this) { if (x > 1) x--; }
    assert x > 1 : "a" + (x > 2 ? 1 : 2);
    assert b;
    Runnable r = () -> { if (b) { while (true) { } } };
    Function<Integer, Integer> g = z -> z > 1 && z < 2 ? 1 : 2;
    Object an = new Object() { int k = 1; { if (k > 1) k = 2; } public int hashCode() { if (k > 1) { return k; } return super.hashCode(); } };
    class L { int v; void w() { if (v > 1) v = 2; } }
    if (o instanceof String t && t.length() > 1) { x++; } else { if (b) x++; }
    if (b) { x++; } else if (x > 1) { x++; } else { x++; }
    if ((b)) ; 
    if (!b & x > 1 | x < 2 ^ b) { x += 1; }
    return b && x > 1 || x < 2 && !b ? a(1, s, o, b, arr) : x;
  }
  int sw2(Object o, E e) {
    int r = 0;
    switch (o) { case null -> r = 1; case String s when s.length() > 1 -> r = 2; case Integer i -> r = 3; default -> r = 4; }
    switch (e) { case A: r = 1; break; case B: r = 2; break; }
    switch (e) { case A -> r = 1; case B -> r = 2; }
    switch (e) { case A: r = 1; case null, default: r = 3; }
    r = switch (e) { case A -> { try { yield 1; } finally { r = 1; } } case B -> 2; };
    switch (r) { } 
    while (r > 1) if (r > 2) r--; else r -= 2;
    for (int i = 0, j = 1; i < 1; i++, j++) { continue; }
    for (r = 0, e = null; ; ) { return 1; }
  }
  boolean bool(boolean a, boolean b) { return a && b || !a; }
  void rec(int n) { if (n > 1) rec(n - 1); this.rec(1); new M().rec(2); }
  void empty() {} abstract static class Ab { abstract void x(); int y; } native void nat();
  int l1 = 1, l2, l3 = 2; static final int[] Z = { 1, 2 }; @Deprecated int an = 1;;
  void locals() { int a = 1, b = 2; int c; ; ; { } { a = 1; } return; }
  void ret() { try { return; } finally { try { ret(); } catch (Exception e) { return; } } }
  boolean ret2(boolean a) { if (a) { return a && true; } else return !a || ret2(a) && a; }
  void lam() { Supplier<Supplier<Integer>> s = () -> () -> { return f1 > 1 ? 1 : 2; }; BiFunction<Integer,Integer,Integer> h = Math::max; }
}
enum E { A, B { int q; void m() { if (q > 1) q = 1; } }; int z; E() { if (z > 1) z = 2; } void m() {} }
interface I { int X = 1; void a(); default int b() { return X > 1 ? 1 : 2; } static void c() {} private void d() { } }
record R(int a, String b) { R { if (a > 1) throw new IllegalArgumentException(); } static int q; int m() { return a > 1 ? 1 : 2; } R(int z) { this(z, ""); } }
@interface An { int x() default 1; int[] y() default { 1, 2 }; int Z = 1; class C { int k; } }
