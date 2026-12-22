package a;
import java.util.*;
class Loops {
  boolean b() { return true; }
  void a(boolean b, boolean c, int[] xs, List<String> l) {
    for (int i = 0, j = 0, k = 0; i < 1; i++) { }
    for (int i = 0, j = 0; i < 1; i++) { }
    for (int i = 0; i < 1; i++, b = false) { }
    int i1, i2, i3; for (i1 = 0, i2 = 1, i3 = 2; i1 < 1; ) { }
    for (final Object o = null, q[] = {}; ; ) { break; }
    a: { break a; }
    b: { }
    c: for (;;) { break c; }
    d: for (;;) { for (;;) { continue d; } }
    e: while (true) { break e; }
    f: do { break f; } while (true);
    g: if (b) { break g; }
    h: i: for (;;) { break h; }
    j: k: for (;;) { break k; }
    a: { Runnable r = () -> { a: for (;;) { break a; } }; }
    l: for (;;) { new Object() { void m() { l: { break l; } } }; }
    m: for (int x : xs) { continue m; }
    n: switch (1) { case 1: break n; }
    o: synchronized (this) { break o; }
    p: try { break p; } finally { }
    while (false) { }
    while (true) { }
    while ((false)) { }
    do { } while (true);
    do { } while (false);
    do { } while ((false));
    while (b || true) { } while (b || false) { } while (b && true) { } while (b && false) { } while (true || b) { } while (false && b) { }
    while (b() || true) { } while (b() || false) { } while (b() && true) { } while (b() && false) { } while (true | b()) { } while (false & b()) { } while (false | b()) { }
    while (!true) { } while (!false) { } while (true ^ false) { } while (true && true) { } while (true || false) { } while (b || c || false) { } while (b && c && false) { } while ((b && false) || c) { }
    do { } while (b || true); do { } while (b || false); do { } while (b && true); do { } while (b && false);
    do { } while (b() || true); do { } while (b() || false); do { } while (b() && true); do { } while (b() && false); do { } while (b() | false); do { } while (b() & true); do { } while (true && true); do { } while (true == true); do { } while (!true);
    while (this.fb || false) { } while ((b) || (false)) { } while (Boolean.TRUE || false) { }
    for (; false; ) { } for (; true; ) { }
  }
  boolean fb;
}
class Reassign {
  int fi;
  void m(int p, final int q, String s, int... v) {
    p = 1; p = 2; p++; this.fi = p;
    s += "x"; v = null; v[0] = 1;
    Runnable r = () -> { int z = p; };
    java.util.function.IntUnaryOperator o = x -> { x = 2; x++; return x; };
    try { } catch (RuntimeException e) { e = null; e = new RuntimeException(e); (e) = null; } catch (Error | Exception e) { }
    try { } catch (Exception e) { try { } catch (Exception f) { e = f; } Object l = (Runnable) () -> { }; }
  }
  Reassign(int a, int b) { a++; --b; }
  abstract static class Q { abstract void m(int a); native void n(int b); }
  record R(int a, int b) { R { a = 1; b++; } R(int c) { this(c, c); c = 2; } void m(int z) { z -= 1; } }
  void each(List<String> l, int[] xs, boolean b) {
    for (String s : l) { s = ""; s = s.trim(); }
    for (String s : l) { l.size(); s = ""; }
    for (String s : l) { s.length(); s = ""; }
    for (int x : xs) { x++; x = x + 1; if (b) x = 2; }
    for (var x : xs) { Runnable r = () -> { int y = 2; y++; }; }
  }
  void loops(int[] xs, boolean b, int n) {
    for (int i = 0; i < 10; i++) { i++; }
    for (int i = 0; i < 10; i += 2) { i = 3; if (b) { i++; } if (b) i += 1; if (b) i += 2; if (b) i = i + 1; if (b) i = 1 + i; if (b) i = i - 1; if (b) i = 1 - i; if (b) i = 7; }
    for (int i = 0; i < 10; i++) { if (b) { continue; } i++; i = 4; }
    for (int i = 0; i < 10; i++) { if (b) { break; } i++; i = 4; }
    for (int i = 0; i < 10; i++) { if (b) { return; } i++; i = 4; }
    for (int i = 0; i < 10; i++) { while (b) { break; } i++; i = 4; }
    for (int i = 0; i < 10; i++) { while (b) { i++; i = 4; } }
    a: for (int i = 0; i < 10; i++) { while (b) { break a; } i++; i = 4; }
    a: for (int i = 0; i < 10; i++) { while (b) { continue a; } i++; i = 4; }
    for (int i = 0; i < 10; i++) { switch (n) { case 1: i++; break; case 2: i = 2; continue; default: i--; } i++; }
    for (int i = 0; i < 10; i++) { switch (n) { case 1 -> i++; case 2 -> i = 2; default -> { i--; i += 1; } } i++; }
    for (int i = 0; i < 10; i++) { try { i++; if (b) throw new Error(); i = 2; } catch (Error e) { i++; } finally { i++; } i = 3; }
    for (int i = 0; i < 10; i++) { synchronized (this) { i++; } { i++; i = 2; } l: i++; }
    for (int i = 0; i < 10; i++) { for (int j = 0; j < i; j++) { i++; j++; } for (i = 0; i < 2; i++) { } do { i++; } while (i++ < 3); while (i++ < 3) { } }
    for (int i = 0; i++ < 10; i++) { if (i++ < 2) { } else { i++; i = 1; } if (b) { } else if (b) { i++; } else i += 1; }
    for (int i = 0; i < 10; i++) { int k = i++; int z = (i = 2); n(i++, i = 4); return; }
    for (int i = 0; i < 10; i++) { Runnable r = () -> { int w = 0; w++; }; new Object() { int i; void m() { i++; i = 3; } }; }
    for (int i = 0; i < 10; ++i) for (int j = 0; j < 3; ++j) i++;
    for (int i = 0, j = 1; i < 10; i++, j = 2) i++;
    for (int i = 0; i < 10; ) { i++; } for (int i = 0; i < 10; ) { i += 1L; if (b) i += 1.5; if (b) i += '\1'; if (b) i += (int) 1; if (b) i += 2 - 1; if (b) i += (1); if (b) (i) += 1; if (b) (i)++; if (b) i = (i + 1); if (b) i = (i) + 1;}
    for (int i = 0; i < 10; i++) { if (b) { i -= 1; if (b) return; i -= 2; } i -= 1; i -= 5; }
    int z = 0; for (z = 1; z < 3; z++) { z++; }
    for (int i = 0; i < 10; i++) { int zz = switch (n) { case 1 -> i++; default -> { i = 2; yield i++; } }; assert i++ < 3; throw new RuntimeException("" + i++); }
    for (int i = 0; i < 10; i++) { b = b ? i++ > 1 : (i = 2) > 1; boolean c = b && i++ > 2; }
  }
  void n(int a, int b) { }
}
